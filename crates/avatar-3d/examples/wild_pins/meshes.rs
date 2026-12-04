//! The pinned Wild meshes: the inflated bodies of the Wild corpus genomes
//! and of probe genomes 0 to 63, all drawn at version 3, and the spine
//! tubes along their layered limbs. Shared by the `wild_pins` example and
//! the mesh module's tests.
//!
//! The corpus genomes are those `vectors/wild/corpus.tsv` names on rows at
//! versions 1 to 3, each once in its order, read from
//! `vectors/wild/<project_id>.hex`. Later rows add genomes that differ only
//! in their colours, which no mesh reads. Each body is its
//! layout's outline inflated on [`CELL`]-unit cells about the canvas axis,
//! cut flat [`BASE_CUT`] of the outline's height above its lowest point,
//! its front [`FRONT`] times the radius of the largest disc inside it deep,
//! as deep as a sphere as wide as its thickest part, held down by
//! [`StandInCap`], and its back
//! [`BACK`] times the front. Each layered limb pair's tube follows the
//! right limb's spine and half-widths, [`THICKNESS`] times as deep as wide
//! with [`SEGMENTS`] points round, and the left limb is its mirror image.

// The example and the tests each use only part of this module.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use avatar_svg::wild::layout::Side;
use avatar_svg::wild::{probe_genome, Generation, Layout, GENOME_LEN};
use sha2::{Digest, Sha256};

use crate::mesh::{
    inflate, mirror_pair, spine_tube, Inflation, Mesh, MeshError, Region, Solid, SpineTube,
};

/// The grid cell the pinned bodies are meshed on, in canvas units.
pub const CELL: f64 = 4.0;
/// The base cut's height above the outline's lowest point, over its height.
pub const BASE_CUT: f64 = 0.05;
/// The front depth over the radius of the largest disc inside the body.
pub const FRONT: f64 = 0.88;
/// The back depth over the front depth.
pub const BACK: f64 = 0.94;
/// A limb tube's depth over its width.
pub const THICKNESS: f64 = 0.8;
/// Points round a limb tube.
pub const SEGMENTS: u32 = 16;
/// How many probe genomes, from seed 0, are pinned beside the corpus.
pub const PROBES: u64 = 64;

/// The pins file, relative to the repository's `vectors/`.
pub const MESH_PINS: &str = "wild-3d/meshes.tsv";
/// The pins file's comment lines.
pub const MESH_HEADER: &str =
    "# Inflated bodies and limb tubes of the Wild corpus genomes and probe \
genomes 0 to 63, drawn at version 3:\n# SHA-256 of each mesh's canonical bytes. Written only by \
`cargo run -p cortexkit-avatar-3d --example wild_pins -- --write`.";

/// The repository's `vectors/` directory.
pub fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

/// The corpus genomes of the rows at versions 1 to 3, each once in
/// `corpus.tsv` order, with their project ids.
pub fn corpus() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let list = vectors().join("wild/corpus.tsv");
    let text = fs::read_to_string(&list).unwrap_or_else(|e| panic!("read {}: {e}", list.display()));
    let mut out: Vec<(String, Box<[u8; GENOME_LEN]>)> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let mut columns = line.split('\t');
        let id = columns.next().expect("a corpus row starts with its id");
        let version: u32 = columns
            .nth(1)
            .and_then(|v| v.trim().parse().ok())
            .expect("a corpus row's third column is its version");
        if version > 3 || out.iter().any(|(seen, _)| seen == id) {
            continue;
        }
        let path = vectors().join(format!("wild/{id}.hex"));
        let hex =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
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
        out.push((id.to_owned(), genome));
    }
    out
}

/// Every pinned genome's label and version 3 layout: the corpus, then the
/// probe genomes.
pub fn layouts() -> Vec<(String, Layout)> {
    let corpus = corpus()
        .into_iter()
        .map(|(id, genome)| (format!("corpus/{id}"), genome));
    let probes = (0..PROBES).map(|seed| (format!("probe/{seed}"), Box::new(probe_genome(seed))));
    corpus
        .chain(probes)
        .map(|(label, genome)| {
            let layout = Layout::from_genome(&genome, Generation::V3)
                .unwrap_or_else(|e| panic!("{label}: {e}"));
            (label, layout)
        })
        .collect()
}

/// A layout's body outline as a region.
pub fn body_region(layout: &Layout) -> Region {
    let ring: Vec<[f64; 2]> = layout.outline().iter().map(|&(x, y)| [x, y]).collect();
    Region::new(&[ring]).expect("a drawn outline is a region")
}

/// How a layout's body is inflated: its region, the inflation without a
/// cap, and the stand-in cap that holds it down.
pub struct Body {
    pub region: Region,
    pub spec: Inflation<'static>,
    pub cap: StandInCap,
}

/// How a layout's body is inflated.
pub fn body_parts(layout: &Layout) -> Body {
    let region = body_region(layout);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(_, y) in layout.outline() {
        (y0, y1) = (y0.min(y), y1.max(y));
    }
    let base = y1 - BASE_CUT * (y1 - y0);
    let cap = StandInCap::new(&region, layout.axis_x(), base);
    let front = FRONT * cap.thickness();
    let spec = Inflation {
        cell: CELL,
        front,
        back: BACK * front,
        base: Some(base),
        axis: Some(layout.axis_x()),
        cap: None,
        scale: None,
        levels: None,
        swell: None,
    };
    Body { region, spec, cap }
}

/// A layout's inflated body, held down by [`StandInCap`].
pub fn body(layout: &Layout) -> Result<Solid, MeshError> {
    let Body { region, spec, cap } = body_parts(layout);
    let at = |p: [f64; 2]| cap.at(p);
    inflate(
        &region,
        &Inflation {
            cap: Some(&at),
            ..spec
        },
    )
}

/// The stand-in cap's grid step, in canvas units.
pub const CAP_STEP: f64 = 3.0;
/// How deep the stand-in cap lets a part be, over the depth of a ball as
/// thick as the part.
pub const CAP_DEPTH: f64 = 2.0;
/// How far past the outline, in canvas units, the stand-in cap's ball
/// reaches: one grid cell, so that the cap leaves the rim to the field,
/// which the grid rounds off at about that scale.
pub const CAP_REACH: f64 = 4.0;
/// The stand-in cap's least value, in canvas units, so that it stays
/// positive far past the outline.
pub const CAP_FLOOR: f64 = 1.0;

/// A stand-in for the height cap the Wild builder makes from the layout,
/// which replaces it: only these pins and the mesh module's tests use it.
///
/// It holds each part of a body to [`CAP_DEPTH`] times the depth of a ball
/// as thick as the part. At a point t from the outline, where the largest
/// disc inside the region covering the point has radius w, the front and
/// back depth are each at most `CAP_DEPTH·√(s·(2(w + r) − s))` with
/// s = t + r and r = [`CAP_REACH`]: the depth of a ball [`CAP_DEPTH`] times
/// as deep as wide whose edge lies r outside the outline, raised smoothly to
/// [`CAP_FLOOR`] far outside. A narrow part
/// the field would make far deeper than wide, such as a leg cut by the
/// base, is held down; a round part is left as the field makes it. The
/// distance and the radius are those of the region above the base and its
/// mirror image below, as the body is inflated, found on a grid of
/// [`CAP_STEP`]-unit squares and smoothed between nodes by a cubic
/// B-spline.
pub struct StandInCap {
    x0: f64,
    y0: f64,
    nx: usize,
    ny: usize,
    /// The signed distance to the outline at each node, positive inside.
    t: Vec<f64>,
    /// The radius of the largest inside disc covering each inside node, and
    /// near the outline outside, the largest of its inside neighbours',
    /// blurred.
    w: Vec<f64>,
    /// The largest distance from any node to the outline.
    thickness: f64,
}

impl StandInCap {
    /// The stand-in cap of `region` cut at `base`, its grid columns
    /// symmetric about `axis`.
    pub fn new(region: &Region, axis: f64, base: f64) -> Self {
        let (mut x1, mut y0) = (axis, f64::INFINITY);
        for p in region.rings().iter().flatten() {
            x1 = x1.max(p[0]).max(2.0 * axis - p[0]);
            y0 = y0.min(p[1]);
        }
        let y1 = base;
        // The outline's edges above the base, cut there, and their mirror
        // images below it.
        let mut edges = Vec::new();
        for ring in region.rings() {
            for (k, &a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
                if a[1] > base || a == b {
                    continue;
                }
                let b = if b[1] > base {
                    let s = (base - a[1]) / (b[1] - a[1]);
                    [a[0] + s * (b[0] - a[0]), base]
                } else {
                    b
                };
                let mirror = |p: [f64; 2]| [p[0], 2.0 * base - p[1]];
                edges.push((a, b));
                edges.push((mirror(a), mirror(b)));
            }
        }
        let distance = |p: [f64; 2]| {
            edges
                .iter()
                .map(|&(a, b)| {
                    let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
                    let l = ab[0] * ab[0] + ab[1] * ab[1];
                    let s = if l > 0.0 {
                        ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d = [ap[0] - s * ab[0], ap[1] - s * ab[1]];
                    (d[0] * d[0] + d[1] * d[1]).sqrt()
                })
                .fold(f64::INFINITY, f64::min)
        };
        let inside = |p: [f64; 2]| region.contains([p[0], p[1].min(2.0 * base - p[1])]);
        let half = ((x1 - axis) / CAP_STEP).ceil() + 3.0;
        let x0 = axis - half * CAP_STEP;
        let nx = 2 * half as usize + 1;
        let y0 = (y0 / CAP_STEP).floor() * CAP_STEP - 3.0 * CAP_STEP;
        let ny = ((y1 - y0) / CAP_STEP).ceil() as usize + 6;
        let node = |i: usize, j: usize| [x0 + i as f64 * CAP_STEP, y0 + j as f64 * CAP_STEP];
        let mut t = vec![0.0; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let p = node(i, j);
                let d = distance(p);
                t[j * nx + i] = if inside(p) { d } else { -d };
            }
        }
        let mut w: Vec<f64> = t.iter().map(|d| d.max(0.0)).collect();
        for j in 0..ny {
            for i in 0..nx {
                let r = t[j * nx + i];
                if r <= 0.0 {
                    continue;
                }
                let reach = (r / CAP_STEP).floor() as isize;
                for dj in -reach..=reach {
                    for di in -reach..=reach {
                        let (pi, pj) = (i as isize + di, j as isize + dj);
                        if pi < 0 || pj < 0 || pi >= nx as isize || pj >= ny as isize {
                            continue;
                        }
                        let (dx, dy) = (di as f64 * CAP_STEP, dj as f64 * CAP_STEP);
                        let p = pj as usize * nx + pi as usize;
                        if dx * dx + dy * dy <= r * r && t[p] > 0.0 && w[p] < r {
                            w[p] = r;
                        }
                    }
                }
            }
        }
        // Outside nodes near the outline take their inside neighbours'
        // radius, so it does not fall away across the outline.
        let inside_w = w.clone();
        for j in 0..ny {
            for i in 0..nx {
                if t[j * nx + i] > 0.0 {
                    continue;
                }
                let mut most: f64 = 0.0;
                for dj in -2..=2_isize {
                    for di in -2..=2_isize {
                        let (pi, pj) = (i as isize + di, j as isize + dj);
                        if pi >= 0 && pj >= 0 && pi < nx as isize && pj < ny as isize {
                            most = most.max(inside_w[pj as usize * nx + pi as usize]);
                        }
                    }
                }
                w[j * nx + i] = most;
            }
        }
        // Two passes of a 1-2-1 blur each way soften the creases the largest
        // disc leaves where one part's discs give way to another's.
        for _ in 0..2 {
            for step in [1, nx] {
                let before = w.clone();
                for n in 0..nx * ny {
                    let (i, j) = (n % nx, n / nx);
                    let (lo, hi) = if step == 1 {
                        (
                            if i > 0 { n - 1 } else { n },
                            if i + 1 < nx { n + 1 } else { n },
                        )
                    } else {
                        (
                            if j > 0 { n - nx } else { n },
                            if j + 1 < ny { n + nx } else { n },
                        )
                    };
                    w[n] = 0.25 * (before[lo] + 2.0 * before[n] + before[hi]);
                }
            }
        }
        let thickness = t.iter().copied().fold(0.0, f64::max);
        Self {
            x0,
            y0,
            nx,
            ny,
            t,
            w,
            thickness,
        }
    }

    /// The largest distance from any of the cap's grid nodes to the
    /// outline: about the radius of the largest disc inside the region.
    pub fn thickness(&self) -> f64 {
        self.thickness
    }

    /// The cap at `p`, the same for front and back.
    pub fn at(&self, p: [f64; 2]) -> [f64; 2] {
        let u = (p[0] - self.x0) / CAP_STEP;
        let v = (p[1] - self.y0) / CAP_STEP;
        let (i, j) = (u.floor(), v.floor());
        let (wu, wv) = (b_spline(u - i), b_spline(v - j));
        let (mut t, mut w) = (0.0, 0.0);
        for (b, wv) in wv.iter().enumerate() {
            for (a, wu) in wu.iter().enumerate() {
                let ni = (i as isize - 1 + a as isize).clamp(0, self.nx as isize - 1) as usize;
                let nj = (j as isize - 1 + b as isize).clamp(0, self.ny as isize - 1) as usize;
                t += wu * wv * self.t[nj * self.nx + ni];
                w += wu * wv * self.w[nj * self.nx + ni];
            }
        }
        let s = (t + CAP_REACH).max(0.0);
        let depth = CAP_DEPTH * (s * (2.0 * (w + CAP_REACH) - s)).max(0.0).sqrt();
        // Raised smoothly to the floor where it would fall below it.
        let depth = (depth * depth + CAP_FLOOR * CAP_FLOOR).sqrt();
        [depth, depth]
    }
}

/// The uniform cubic B-spline's weights of the four nodes round a point a
/// fraction `s` of the way from the second to the third.
fn b_spline(s: f64) -> [f64; 4] {
    let r = 1.0 - s;
    let (s2, s3) = (s * s, s * s * s);
    [
        r * r * r / 6.0,
        (3.0 * s3 - 6.0 * s2 + 4.0) / 6.0,
        (-3.0 * s3 + 3.0 * s2 + 3.0 * s + 1.0) / 6.0,
        s3 / 6.0,
    ]
}

/// The tubes of a layout's layered limbs, pair by pair: each pair's label,
/// and its right limb's tube with the left limb's, its mirror image.
pub fn tubes(layout: &Layout) -> Vec<(String, Result<[Solid; 2], MeshError>)> {
    layout
        .drawn_limbs()
        .filter(|limb| !limb.welded && limb.side == Side::Right)
        .map(|limb| {
            let spine: Vec<[f64; 2]> = limb.spine.iter().map(|&(x, y)| [x, y]).collect();
            let tube = spine_tube(&SpineTube {
                spine: &spine,
                half_widths: &limb.half_widths,
                thickness: THICKNESS,
                segments: SEGMENTS,
            })
            .and_then(|right| {
                let [r, l] = mirror_pair(&right.mesh, layout.axis_x())?;
                let rough = right.rough.clone();
                Ok([
                    Solid {
                        mesh: r,
                        rough: rough.clone(),
                    },
                    Solid { mesh: l, rough },
                ])
            });
            (format!("{}", limb.pair), tube)
        })
        .collect()
}

/// The SHA-256 of a mesh's canonical bytes, in hex.
pub fn digest(mesh: &Mesh) -> String {
    let bytes = mesh.canonical_bytes().expect("a built mesh is finite");
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The pins file's lines without its comments: the cell, then for each
/// genome its body's digest and each layered pair's right and left tube
/// digests.
pub fn pin_lines() -> Vec<String> {
    let mut lines = vec![format!("cell\t{CELL}")];
    for (label, layout) in layouts() {
        let body = body(&layout).unwrap_or_else(|e| panic!("body/{label}: {e}"));
        lines.push(format!("body/{label}\t{}", digest(&body.mesh)));
        for (pair, tubes) in tubes(&layout) {
            let [right, left] = tubes.unwrap_or_else(|e| panic!("tube/{label}/{pair}: {e}"));
            lines.push(format!("tube/{label}/{pair}.R\t{}", digest(&right.mesh)));
            lines.push(format!("tube/{label}/{pair}.L\t{}", digest(&left.mesh)));
        }
    }
    lines
}

/// The committed pins file's lines without its comments.
pub fn committed() -> Vec<String> {
    let path = vectors().join(MESH_PINS);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}
