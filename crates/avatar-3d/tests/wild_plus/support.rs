//! The cases every test runs over, built once, and the measures several
//! tests share.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use avatar_3d::mesh::Mesh;
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::wild_plus;
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_wild_plus::{Layout, Version};

/// The byte whose bit 0 picks the colours version 2 draws in.
pub const SCHEME_BYTE: usize = 16_002;

/// How many probe genomes, from seed 0, are built beside the corpus: the
/// 64 random genomes of the budget workload.
pub const PROBES: u64 = 64;

/// One genome at one version.
pub struct Case {
    pub label: String,
    pub genome: Box<[u8; GENOME_LEN]>,
    pub version: Version,
}

impl Case {
    /// The case's layout.
    pub fn layout(&self) -> Layout {
        Layout::from_genome(&self.genome, self.version)
    }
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

/// The corpus rows, each once: its id, version and genome.
pub fn corpus() -> Vec<(String, Version, Box<[u8; GENOME_LEN]>)> {
    let list = vectors().join("wild-plus/corpus.tsv");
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

/// Every case; see the crate documentation.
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
        out
    })
}

/// Each case's model built without textures, in case order.
pub fn models() -> &'static [Model] {
    static MODELS: OnceLock<Vec<Model>> = OnceLock::new();
    MODELS.get_or_init(|| {
        let cases = cases();
        let mut out: Vec<Option<Model>> = (0..cases.len()).map(|_| None).collect();
        std::thread::scope(|scope| {
            for (slot, chunk) in out.chunks_mut(8).zip(cases.chunks(8)) {
                scope.spawn(move || {
                    for (m, case) in slot.iter_mut().zip(chunk) {
                        *m = Some(
                            wild_plus::build_with(
                                &case.genome,
                                case.version,
                                BuildOptions::untextured(),
                            )
                            .unwrap_or_else(|e| panic!("{}: {e}", case.label)),
                        );
                    }
                });
            }
        });
        out.into_iter()
            .map(|m| m.expect("every case is built"))
            .collect()
    })
}

/// The case labelled `label`, with its model.
pub fn case(label: &str) -> (&'static Case, &'static Model) {
    let i = cases()
        .iter()
        .position(|c| c.label == label)
        .unwrap_or_else(|| panic!("no case {label}"));
    (&cases()[i], &models()[i])
}

/// The first triangle of `mesh` with less area than the share `share` of its
/// box's squared diagonal, or with none at all.
pub fn degenerate(mesh: &Mesh, share: f64) -> Option<usize> {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let least = share * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    (0..mesh.triangles.len()).find(|&t| {
        let a = area(mesh, t);
        // A NaN area counts as degenerate too.
        a.is_nan() || a < least
    })
}

/// The area of triangle `t` of `mesh` and the squared diagonal of the
/// mesh's box.
pub fn area(mesh: &Mesh, t: usize) -> f64 {
    let [a, b, c] = mesh.triangles[t].map(|i| mesh.positions[i as usize]);
    let (u, v) = (
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
        [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
    );
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
}

/// A closed set of a mesh's triangles, bucketed by their extent across x
/// and y so that a point asks only about those nearby.
pub struct Solid<'a> {
    mesh: &'a Mesh,
    /// The triangles that make up the solid.
    triangles: Vec<usize>,
    x0: f64,
    y0: f64,
    step: f64,
    nx: usize,
    ny: usize,
    buckets: Vec<Vec<usize>>,
}

impl<'a> Solid<'a> {
    /// The solid that triangles `triangles` of `mesh` make up.
    pub fn of(mesh: &'a Mesh, triangles: Vec<usize>) -> Self {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for &t in &triangles {
            for v in mesh.triangles[t] {
                let p = mesh.positions[v as usize];
                lo = [lo[0].min(p[0]), lo[1].min(p[1])];
                hi = [hi[0].max(p[0]), hi[1].max(p[1])];
            }
        }
        let step = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / 32.0).max(1e-9);
        let nx = ((hi[0] - lo[0]) / step) as usize + 1;
        let ny = ((hi[1] - lo[1]) / step) as usize + 1;
        let mut buckets = vec![Vec::new(); nx * ny];
        for &t in &triangles {
            let tri = mesh.triangles[t];
            let ps = tri.map(|i| mesh.positions[i as usize]);
            let cell = |v: f64, o: f64, n: usize| (((v - o) / step) as usize).min(n - 1);
            let (ax, bx) = (
                ps.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
                ps.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
            );
            let (ay, by) = (
                ps.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
                ps.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
            );
            for j in cell(ay, lo[1], ny)..=cell(by, lo[1], ny) {
                for i in cell(ax, lo[0], nx)..=cell(bx, lo[0], nx) {
                    buckets[j * nx + i].push(t);
                }
            }
        }
        Self {
            mesh,
            triangles,
            x0: lo[0],
            y0: lo[1],
            step,
            nx,
            ny,
            buckets,
        }
    }

    /// Whether `p` lies inside the mesh: the ray from it toward +z crosses
    /// its triangles an odd number of times.
    pub fn contains(&self, p: [f64; 3]) -> bool {
        let (fx, fy) = ((p[0] - self.x0) / self.step, (p[1] - self.y0) / self.step);
        if fx < 0.0 || fy < 0.0 || fx >= self.nx as f64 || fy >= self.ny as f64 {
            return false;
        }
        let bucket = &self.buckets[fy as usize * self.nx + fx as usize];
        let mut crossings = 0;
        for &t in bucket {
            let [a, b, c] = self.mesh.triangles[t].map(|i| self.mesh.positions[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
            let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
            let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
            let wc = 1.0 - wa - wb;
            if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                continue;
            }
            if wa * a[2] + wb * b[2] + wc * c[2] > p[2] {
                crossings += 1;
            }
        }
        crossings % 2 == 1
    }

    /// The distance from `p` to the solid's surface, over every triangle.
    pub fn distance(&self, p: [f64; 3]) -> f64 {
        self.triangles
            .iter()
            .map(|&t| {
                let [a, b, c] = self.mesh.triangles[t].map(|v| self.mesh.positions[v as usize]);
                distance_to_triangle(p, a, b, c)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether `p` lies within `reach` of the mesh's surface.
    pub fn near(&self, p: [f64; 3], reach: f64) -> bool {
        let cell = |v: f64, o: f64, n: usize| (((v - o) / self.step).max(0.0) as usize).min(n - 1);
        let (i0, i1) = (
            cell(p[0] - reach, self.x0, self.nx),
            cell(p[0] + reach, self.x0, self.nx),
        );
        let (j0, j1) = (
            cell(p[1] - reach, self.y0, self.ny),
            cell(p[1] + reach, self.y0, self.ny),
        );
        if p[0] + reach < self.x0 || p[1] + reach < self.y0 {
            return false;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                for &t in &self.buckets[j * self.nx + i] {
                    let [a, b, c] = self.mesh.triangles[t].map(|v| self.mesh.positions[v as usize]);
                    if distance_to_triangle(p, a, b, c) <= reach {
                        return true;
                    }
                }
            }
        }
        false
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The distance from `p` to the triangle `abc`, by the closest point on it
/// (Ericson, Real-Time Collision Detection, 5.1.5).
fn distance_to_triangle(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let closest = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let (d3, d4) = (dot(ab, bp), dot(ac, bp));
        let cp = sub(p, c);
        let (d5, d6) = (dot(ab, cp), dot(ac, cp));
        let vc = d1 * d4 - d3 * d2;
        let vb = d5 * d2 - d1 * d6;
        let va = d3 * d6 - d5 * d4;
        let at =
            |o: [f64; 3], d: [f64; 3], t: f64| [o[0] + t * d[0], o[1] + t * d[1], o[2] + t * d[2]];
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
            at(a, ab, d1 / (d1 - d3))
        } else if d6 >= 0.0 && d5 <= d6 {
            c
        } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
            at(a, ac, d2 / (d2 - d6))
        } else if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
            at(b, sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)))
        } else {
            let denom = 1.0 / (va + vb + vc);
            let (v, w) = (vb * denom, vc * denom);
            [
                a[0] + ab[0] * v + ac[0] * w,
                a[1] + ab[1] * v + ac[1] * w,
                a[2] + ab[2] * v + ac[2] * w,
            ]
        }
    };
    let d = sub(p, closest);
    dot(d, d).sqrt()
}

/// The median of `values`.
pub fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        0.5 * (values[n / 2 - 1] + values[n / 2])
    }
}

/// The pieces of `mesh`: its triangles split into the sets that share
/// corners, with vertices welded by exact position, largest first and
/// otherwise by their first triangle.
pub fn pieces(mesh: &Mesh) -> Vec<Vec<usize>> {
    use std::collections::HashMap;
    let mut welded: HashMap<[u64; 3], usize> = HashMap::new();
    let id: Vec<usize> = mesh
        .positions
        .iter()
        .map(|p| {
            let key = p.map(|v| (v + 0.0).to_bits());
            let next = welded.len();
            *welded.entry(key).or_insert(next)
        })
        .collect();
    let mut parent: Vec<usize> = (0..welded.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for tri in &mesh.triangles {
        let [a, b, c] = tri.map(|v| root(&mut parent, id[v as usize]));
        parent[b] = a;
        let c = root(&mut parent, c);
        let a = root(&mut parent, a);
        parent[c] = a;
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let r = root(&mut parent, id[tri[0] as usize]);
        groups.entry(r).or_default().push(t);
    }
    let mut out: Vec<Vec<usize>> = groups.into_values().collect();
    out.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    out
}
