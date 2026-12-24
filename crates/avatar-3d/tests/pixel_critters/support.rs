//! The cases every test runs over, built once, and the measures several
//! tests share.

use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use avatar_3d::mesh::Direction;
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::pixel_critters::{self, outward, Shape, Version};
use avatar_pixel_critters::GENOME_LEN;
use avatar_svg::wild::probe_genome;

/// The byte whose bit 0 picks the colours version 2 draws in.
pub const SCHEME_BYTE: usize = 16_002;

/// How many probe genomes, from seed 0, are built beside the corpus.
pub const PROBES: u64 = 32;

/// How many probe genomes, from seed 0, are built at version 4, each as it
/// is and as lopsided as the type allows.
pub const GROWN: u64 = 20;

/// One genome at one version.
pub struct Case {
    pub label: String,
    pub genome: Box<[u8; GENOME_LEN]>,
    pub version: Version,
}

/// The repository's `vectors/` directory.
pub fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

/// The genome stored as `vectors/wild/<id>.hex`.
pub fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = vectors().join(format!("wild/{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(
        hex.len(),
        2 * GENOME_LEN,
        "{} holds one genome",
        path.display()
    );
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome files are hex");
    }
    genome
}

/// The Pixel critters corpus rows (`vectors/pixel-critters/corpus.tsv`),
/// each once: its id, version and genome.
pub fn corpus() -> Vec<(String, Version, Box<[u8; GENOME_LEN]>)> {
    let list = vectors().join("pixel-critters/corpus.tsv");
    let text = fs::read_to_string(&list).unwrap_or_else(|e| panic!("read {}: {e}", list.display()));
    let mut out: Vec<(String, Version, Box<[u8; GENOME_LEN]>)> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let columns: Vec<&str> = line.split('\t').collect();
        let id = columns[0];
        let version = match columns[2].trim() {
            "1" => Version::V1,
            "2" => Version::V2,
            "3" => Version::V3,
            "4" => Version::V4,
            v => panic!("unknown version {v}"),
        };
        if out.iter().any(|(seen, v, _)| seen == id && *v == version) {
            continue;
        }
        out.push((id.to_owned(), version, read_genome(id)));
    }
    out
}

/// `genome` with bit 0 of byte 16,002 set to `tog`.
pub fn with_scheme(genome: &[u8; GENOME_LEN], tog: bool) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    out[SCHEME_BYTE] = (out[SCHEME_BYTE] & !1) | u8::from(tog);
    out
}

/// `genome` as lopsided as version 4 draws a critter.
pub fn lopsided(genome: &[u8; GENOME_LEN]) -> Box<[u8; GENOME_LEN]> {
    let mut out = Box::new(*genome);
    out[2048] = 255;
    out[2051] = 255;
    out
}

/// Every case: each corpus row, then each probe genome at version 1 and at
/// version 2 in both colour schemes, then the first of them at version 4,
/// each as it is and at its most lopsided.
pub fn cases() -> &'static [Case] {
    static CASES: OnceLock<Vec<Case>> = OnceLock::new();
    CASES.get_or_init(|| {
        let mut out: Vec<Case> = corpus()
            .into_iter()
            .map(|(id, version, genome)| Case {
                label: format!("corpus/{id}/{version:?}"),
                genome,
                version,
            })
            .collect();
        for seed in 0..PROBES {
            let genome = probe_genome(seed);
            out.push(Case {
                label: format!("probe/{seed}/V1"),
                genome: Box::new(genome),
                version: Version::V1,
            });
            for tog in [false, true] {
                out.push(Case {
                    label: format!("probe/{seed}/V2/{}", if tog { "tog" } else { "today" }),
                    genome: with_scheme(&genome, tog),
                    version: Version::V2,
                });
            }
        }
        for seed in 0..GROWN {
            let genome = probe_genome(seed);
            for (label, genome) in [
                (format!("probe/{seed}/V4"), Box::new(genome)),
                (format!("probe/{seed}/V4/lopsided"), lopsided(&genome)),
            ] {
                out.push(Case {
                    label,
                    genome,
                    version: Version::V4,
                });
            }
        }
        out
    })
}

/// Runs `make` over `cases` on a few threads, keeping the order.
pub fn each<T: Send>(cases: &[Case], make: impl Fn(&Case) -> T + Sync) -> Vec<T> {
    let mut out: Vec<Option<T>> = (0..cases.len()).map(|_| None).collect();
    let make = &make;
    std::thread::scope(|scope| {
        for (slot, chunk) in out.chunks_mut(8).zip(cases.chunks(8)) {
            scope.spawn(move || {
                for (m, case) in slot.iter_mut().zip(chunk) {
                    *m = Some(make(case));
                }
            });
        }
    });
    out.into_iter()
        .map(|m| m.expect("every case built"))
        .collect()
}

/// Each case's shape, in case order.
pub fn shapes() -> &'static [Shape] {
    static SHAPES: OnceLock<Vec<Shape>> = OnceLock::new();
    SHAPES.get_or_init(|| each(cases(), |c| pixel_critters::shape(&c.genome, c.version)))
}

/// Each case's model at the smallest texture edge, faces drawn, in case
/// order.
pub fn models() -> &'static [Model] {
    static MODELS: OnceLock<Vec<Model>> = OnceLock::new();
    MODELS.get_or_init(|| {
        each(cases(), |c| {
            pixel_critters::build_with(
                &c.genome,
                c.version,
                BuildOptions::default().with_texture_px(64),
            )
        })
    })
}

/// One merged quad of a model, in the voxel space of its [`Shape`]: its
/// part, direction and the unit faces it covers, each as the voxel it
/// bounds.
pub struct Quad {
    pub part: usize,
    pub direction: Direction,
    pub voxels: Vec<[i32; 3]>,
    /// Where its vertices lie, in order round its border, and which of these
    /// points are its four corners.
    pub border: Vec<[i32; 3]>,
    pub corners: [[i32; 3]; 4],
    /// Its vertices and its triangles in its part's mesh.
    pub vertices: Range<usize>,
    pub triangles: Range<usize>,
}

/// Every quad of `model`, read back from its meshes: the pixel finish's
/// data gives its direction and its vertices' positions its extent. Its
/// vertices, the points round its border in order, follow one another in
/// the mesh, as its triangles do, and no other quad has any of them, so a
/// triangle with only vertices past every earlier triangle's starts the
/// next quad.
pub fn quads(model: &Model) -> Vec<Quad> {
    let ext = pixel_critters::extension(model);
    let voxel = pixel_critters::VOXEL;
    let mut out = Vec::new();
    for (p, part) in model.parts.iter().enumerate() {
        let mesh = &part.mesh;
        let directions = mesh
            .pixel_finish
            .as_ref()
            .expect("every part has the pixel finish");
        // Where each quad starts: its first vertex and its first triangle.
        let mut starts: Vec<(usize, usize)> = Vec::new();
        let mut seen = 0;
        for (t, triangle) in mesh.triangles.iter().enumerate() {
            let vertices = triangle.map(|v| v as usize);
            if vertices.iter().all(|&v| v >= seen) {
                starts.push((seen, t));
            }
            seen = vertices.into_iter().fold(seen, |seen, v| seen.max(v + 1));
        }
        assert_eq!(seen, mesh.positions.len(), "every vertex has a triangle");
        let ends = starts.iter().skip(1).copied();
        let ends = ends.chain([(seen, mesh.triangles.len())]);
        for (&start, end) in starts.iter().zip(ends) {
            let (vertices, triangles) = (start.0..end.0, start.1..end.1);
            let direction = directions[start.0];
            assert!(
                directions[vertices.clone()].iter().all(|d| *d == direction),
                "a quad's vertices agree on its direction"
            );
            // The voxel-space point of each vertex: x across, y down, z
            // toward the viewer.
            let at = |k: usize| {
                let q = mesh.positions[k];
                [
                    q[0] / voxel + ext.axis,
                    f64::from(ext.bottom) - q[1] / voxel,
                    q[2] / voxel,
                ]
                .map(|v| {
                    assert_eq!(v, v.round(), "vertices lie on voxel corners");
                    v as i32
                })
            };
            let border: Vec<[i32; 3]> = vertices.clone().map(at).collect();
            let lo = |k: usize| {
                border
                    .iter()
                    .map(|p| p[k])
                    .min()
                    .expect("a quad has points")
            };
            let hi = |k: usize| {
                border
                    .iter()
                    .map(|p| p[k])
                    .max()
                    .expect("a quad has points")
            };
            let corners: Vec<[i32; 3]> = border
                .iter()
                .copied()
                .filter(|p| (0..3).all(|k| p[k] == lo(k) || p[k] == hi(k)))
                .collect();
            let corners = corners.try_into().expect("a quad has four corners");
            let out_step = outward(direction);
            let mut voxels = Vec::new();
            for x in lo(0)..hi(0).max(lo(0) + 1) {
                for y in lo(1)..hi(1).max(lo(1) + 1) {
                    for z in lo(2)..hi(2).max(lo(2) + 1) {
                        // A face's plane is the voxel's far side along a
                        // positive outward step and its near side along a
                        // negative one.
                        let v = [
                            x - i32::from(out_step[0] > 0),
                            y - i32::from(out_step[1] > 0),
                            z - i32::from(out_step[2] > 0),
                        ];
                        voxels.push(v);
                    }
                }
            }
            out.push(Quad {
                part: p,
                direction,
                voxels,
                border,
                corners,
                vertices,
                triangles,
            });
        }
    }
    out
}

/// The voxel one step from `v` along `d`.
pub fn step(v: [i32; 3], d: [i32; 3]) -> [i32; 3] {
    [v[0] + d[0], v[1] + d[1], v[2] + d[2]]
}
