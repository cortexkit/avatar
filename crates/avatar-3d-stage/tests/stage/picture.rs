//! The stage camera fitted to a creature's own 2D picture, and the margins
//! round the picture its reach needs, for every type and version the
//! stage draws, at three square sizes, in views from the square grown by
//! the margins up to ten times its width and its height, with the square at
//! the centre, each corner and the middle of each edge. Every projection
//! is the renderer's own (`View::projector`); the ink box is checked
//! against the picture `avatar::render_image` draws.
//!
//! The reach box holds every vertex of every pose it samples
//! (`Model::reach`), and a perspective projection keeps a box's points
//! within the outline of its projected corners, so the corners inside the
//! grown square put every sampled vertex inside it. For one creature of
//! each type and version the sampled vertices themselves are posed and
//! checked too, which shows the reach box is the right box, and give how
//! much the reported margins exceed what those vertices need.
//!
//! Each type and version's own test checks the 13 corpus genomes of
//! `vectors/wild/` (their flipped twins left out) and one random genome,
//! posing the vertices of [`POSED`]. The ignored test
//! [`every_type_and_version_holds_on_the_flipped_twins_and_more_random_genomes`]
//! checks the rest of the set the margins were measured on: the 12 flipped
//! twins and 15 more random genomes at every version, posing the vertices
//! of [`POSED`]'s twin and of one random genome.

use std::collections::HashSet;

use avatar::{render_image, Alpha, GroundShadow, ImageOptions};
use avatar_3d::model::camera::{posed, reach_poses};
use avatar_3d::model::fit::{rest_points, Margins};
use avatar_3d::model::{Model, Skin};
use avatar_3d::motion::Pose;
use avatar_3d_stage::{
    picture_fit, picture_view, PictureSquare, View, KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS,
    SPROUTS, WILD, WILD_PLUS,
};
use avatar_small_robots::Mood;
use avatar_svg::wild::probe_genome;

use crate::support::{fresh, genome};

/// The square edges checked, in view pixels at a scale of 1.
const EDGES: [u32; 3] = [96, 288, 864];

/// The view widths and heights checked, as multiples of the square grown
/// by the margins: the smallest, sizes the margins do not sample
/// themselves, the largest height they sample and a view beyond it, toward
/// the far limit they also hold for.
const SIZES: [f64; 5] = [1.0, 1.6, 2.7, 4.0, 10.0];

/// Where the square sits in the room the view leaves round the grown
/// square, across and down: at either end and in the middle.
const PLACES: [f64; 3] = [0.0, 0.5, 1.0];

/// The fit's largest error in view pixels on a 288-pixel square, scaled
/// with the square.
const FIT_TOLERANCE_AT_288: f64 = 1.0;

/// Every type the stage draws in 3D, with the two versions it draws.
const TYPES: [(&str, [u32; 2]); 6] = [
    (SMALL_ROBOTS, [1, 2]),
    (WILD, [3, 4]),
    (WILD_PLUS, [1, 2]),
    (PIXEL_CRITTERS, [1, 2]),
    (SPROUTS, [1, 2]),
    (KNITTED_TOYS, [1, 2]),
];

/// The random genomes' seeds. A type's own tests check the first at its
/// first version and the second at its second; the ignored test checks the
/// other fifteen at each version.
const RANDOM: std::ops::Range<u32> = 7_000..7_016;

/// The corpus genome whose sampled vertices each type and version's own
/// test poses; the ignored test poses its flipped twin.
const POSED: &str = "wild-port-0000";

/// A genome with its name.
type Genome = (String, Vec<u8>);

/// The corpus genomes of `vectors/wild/` by file name: the 13 that are not
/// flipped, then the 12 flipped twins (named `-flip`).
fn corpus() -> (Vec<Genome>, Vec<Genome>) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("the corpus directory reads")
        .map(|e| e.expect("a corpus entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "hex"))
        .collect();
    files.sort();
    let all: Vec<Genome> = files
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p).expect("a corpus genome reads");
            let text = text.trim();
            let bytes = (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
                .collect();
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, bytes)
        })
        .collect();
    assert_eq!(all.len(), 25, "the corpus has 25 genomes");
    let (flipped, plain): (Vec<Genome>, Vec<Genome>) = all
        .into_iter()
        .partition(|(name, _)| name.ends_with("-flip"));
    assert_eq!(
        (plain.len(), flipped.len()),
        (13, 12),
        "the corpus has 13 genomes and 12 flipped twins"
    );
    (plain, flipped)
}

/// The random genome of `seed`, named for it.
fn random(seed: u32) -> Genome {
    (format!("random-{seed}"), genome(seed))
}

/// Whether `version` is its type's first version (0) or its second (1).
fn version_index(avatar_type: &str, version: u32) -> usize {
    TYPES
        .iter()
        .find(|t| t.0 == avatar_type)
        .and_then(|t| t.1.iter().position(|v| *v == version))
        .unwrap_or_else(|| panic!("the stage draws no {avatar_type} v{version}"))
}

/// The corners of the convex hull of `points`' (a, b) pairs, by Andrew's
/// monotone chain, each with the index of its point.
fn hull_indices(points: &[[f64; 2]]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&i, &j| {
        let (a, b) = (points[i], points[j]);
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
    });
    order.dedup_by(|i, j| points[*i] == points[*j]);
    if order.len() < 3 {
        return order;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut out: Vec<usize> = Vec::new();
    for pass in [false, true] {
        let start = out.len();
        let ordered: Vec<usize> = if pass {
            order.iter().rev().copied().collect()
        } else {
            order.clone()
        };
        for i in ordered {
            while out.len() >= start + 2 {
                let (o, a) = (points[out[out.len() - 2]], points[out[out.len() - 1]]);
                if cross(o, a, points[i]) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(i);
        }
        out.pop();
    }
    out
}

/// Of `points`, those that can be the leftmost, rightmost, highest or
/// lowest of their projection through any camera looking along `view`'s
/// directions: the corners of the convex hulls of their (right, forward)
/// and (up, forward) coordinates. A projection's extreme across or up is
/// a linear-fractional function of those coordinates, so it lies at a
/// corner.
fn reduce(points: &[[f64; 3]], view: &View) -> Vec<[f64; 3]> {
    let [r, u, f] = view.basis();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let across: Vec<[f64; 2]> = points.iter().map(|p| [dot(*p, r), dot(*p, f)]).collect();
    let upward: Vec<[f64; 2]> = points.iter().map(|p| [dot(*p, u), dot(*p, f)]).collect();
    let mut keep: Vec<usize> = hull_indices(&across);
    keep.extend(hull_indices(&upward));
    keep.sort_unstable();
    keep.dedup();
    keep.into_iter().map(|i| points[i]).collect()
}

/// The box round `points` projected through `view` into a frame `width` by
/// `height`, in pixels from the top-left: left, top, right, bottom.
fn projected(view: &View, points: &[[f64; 3]], width: u32, height: u32) -> [f64; 4] {
    let projector = view.projector();
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in points {
        let [x, y, _] = projector.project(*p).expect("in front of the camera");
        let (x, y) = (
            (x + 1.0) * 0.5 * f64::from(width),
            (1.0 - y) * 0.5 * f64::from(height),
        );
        out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
    }
    out
}

/// Every sampled vertex that can be the leftmost, rightmost, highest or
/// lowest of its projection through a camera looking along `view`'s
/// directions, which every fitted view of the creature shares: [`reduce`]
/// of the rest vertices and of each vertex in every pose the reach box
/// samples ([`reach_poses`]), posed as the reach box poses it ([`posed`]).
///
/// Posing every vertex of every pose takes too long for a test, so the
/// vertices that cannot change the result are skipped: a vertex strictly
/// inside both hulls [`reduce`] keeps the corners of is no corner of them,
/// however many points join it. The vertices are gathered as
/// `Model::reach` gathers them ([`Gathering`]), and a gathering, an octant
/// of it or a cell of the octant is skipped in a pose when the box round
/// it, carried by each bone that moves it, lies inside both hulls of the
/// points kept so far.
fn sampled_vertices(model: &Model, view: &View) -> Vec<[f64; 3]> {
    let gatherings = Gathering::of(model);
    let rest = model
        .parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter().copied())
        .collect();
    let mut kept = Kept::new(view.basis(), rest);
    reach_poses(model, |pose| {
        let carried = Carried::of(pose, kept.axes);
        let mut outside = Vec::new();
        for gathering in &gatherings {
            if gathering.whole.inside(&carried, &kept) {
                continue;
            }
            for (octant, cells) in &gathering.octants {
                if octant.inside(&carried, &kept) {
                    continue;
                }
                for cell in cells {
                    if cell.inside(&carried, &kept) {
                        continue;
                    }
                    for &(part, index) in &cell.vertices {
                        let p = posed(model, &model.parts[part], index, pose);
                        if !kept.holds(p) {
                            outside.push(p);
                        }
                    }
                }
            }
        }
        if !outside.is_empty() {
            kept.absorb(outside);
        }
    });
    kept.points
}

/// Each bone of a pose as it carries a point relative to its joint, seen
/// along the camera's right, up and forward directions: a point `o`
/// carried by bone `b` lies at `dot(o, along[b][i]) + offset[b][i]` along
/// direction `i`.
struct Carried {
    along: Vec<[[f64; 3]; 3]>,
    offset: Vec<[f64; 3]>,
}

impl Carried {
    fn of(pose: &Pose, axes: [[f64; 3]; 3]) -> Self {
        let mut along = Vec::with_capacity(pose.bones.len());
        let mut offset = Vec::with_capacity(pose.bones.len());
        for m in &pose.bones {
            // The bone's matrix is column-major: column i is m[4i..4i + 3],
            // and its translation m[12..15].
            along.push(axes.map(|d| {
                [0, 1, 2].map(|i| d[0] * m[4 * i] + d[1] * m[4 * i + 1] + d[2] * m[4 * i + 2])
            }));
            offset.push(axes.map(|d| dot([m[12], m[13], m[14]], d)));
        }
        Self { along, offset }
    }
}

/// The points [`reduce`] keeps of every point seen so far, with the two
/// hulls they are the corners of, each counter-clockwise: of their
/// (right, forward) and of their (up, forward) coordinates.
struct Kept {
    /// The camera's right, up and forward directions.
    axes: [[f64; 3]; 3],
    points: Vec<[f64; 3]>,
    across: Vec<[f64; 2]>,
    upward: Vec<[f64; 2]>,
}

impl Kept {
    fn new(axes: [[f64; 3]; 3], points: Vec<[f64; 3]>) -> Self {
        let mut kept = Self {
            axes,
            points: Vec::new(),
            across: Vec::new(),
            upward: Vec::new(),
        };
        kept.absorb(points);
        kept
    }

    /// The (right, forward) and (up, forward) coordinates of `p`.
    fn coordinates(&self, p: [f64; 3]) -> ([f64; 2], [f64; 2]) {
        let [r, u, f] = self.axes;
        let forward = dot(p, f);
        ([dot(p, r), forward], [dot(p, u), forward])
    }

    /// Keeps the corners of both hulls of the points kept and `fresh`.
    fn absorb(&mut self, fresh: Vec<[f64; 3]>) {
        let mut all = std::mem::take(&mut self.points);
        all.extend(fresh);
        let (across, upward): (Vec<[f64; 2]>, Vec<[f64; 2]>) =
            all.iter().map(|p| self.coordinates(*p)).unzip();
        let a = hull_indices(&across);
        let b = hull_indices(&upward);
        self.across = a.iter().map(|&i| across[i]).collect();
        self.upward = b.iter().map(|&i| upward[i]).collect();
        let mut keep = a;
        keep.extend(b);
        keep.sort_unstable();
        keep.dedup();
        self.points = keep.into_iter().map(|i| all[i]).collect();
    }

    /// Whether `p` lies strictly inside both hulls.
    fn holds(&self, p: [f64; 3]) -> bool {
        let (a, b) = self.coordinates(p);
        strictly_inside(&self.across, a) && strictly_inside(&self.upward, b)
    }

    /// Whether every point whose right, up and forward coordinates lie
    /// within `half` of `centre` lies strictly inside both hulls: the
    /// rectangle they span in each plane does.
    fn holds_span(&self, centre: [f64; 3], half: [f64; 3]) -> bool {
        let ([a, c, b], [ea, ec, eb]) = (centre, half);
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .iter()
            .all(|(sx, sy)| {
                strictly_inside(&self.across, [a + sx * ea, b + sy * eb])
                    && strictly_inside(&self.upward, [c + sx * ec, b + sy * eb])
            })
    }
}

/// Whether `p` lies strictly inside the convex polygon `polygon`, whose
/// corners run counter-clockwise; never when it has fewer than three. The
/// polygon is cut into a fan of triangles from its first corner and the
/// triangle `p` could lie in is found by bisection.
fn strictly_inside(polygon: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let o = polygon[0];
    if cross(o, polygon[1], p) <= 0.0 || cross(o, polygon[n - 1], p) >= 0.0 {
        return false;
    }
    let (mut lo, mut hi) = (1, n - 1);
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if cross(o, polygon[mid], p) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cross(polygon[lo], polygon[lo + 1], p) > 0.0
}

/// A vertex as its part and its index in the part.
type Vertex = (usize, usize);

/// What carries a vertex: a rigid part's bone, or a skinned part's four
/// joints.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Carrier {
    Bone(usize),
    Joints([u32; 4]),
}

/// The cells along each axis a gathering is split into, as `Model::reach`
/// splits a set of skinned vertices.
const CELLS: usize = 4;

/// The distinct rest vertices one [`Carrier`] carries, as a whole, split
/// into the octants of the box round them, and each octant split into the
/// cells of a grid over that box that lie in it.
struct Gathering {
    whole: Cell,
    octants: Vec<(Cell, Vec<Cell>)>,
}

/// Distinct vertices with the same carrier.
struct Cell {
    vertices: Vec<Vertex>,
    /// For each bone that moves the vertices, the centre and half size of
    /// the box round their rest positions less that bone's joint.
    bones: Vec<(usize, [f64; 3], [f64; 3])>,
    /// Whether each posed vertex lies among the points its bones carry it
    /// to: on a rigid part, or with weights all at least 0 that add up to
    /// 1. Only then do the boxes in `bones`, carried, hold the vertices.
    convex: bool,
}

impl Gathering {
    /// The model's vertices gathered by carrier, each distinct vertex
    /// once: a rigid vertex by its rest position, a skinned one by its
    /// rest position and weights.
    fn of(model: &Model) -> Vec<Self> {
        let mut gathered: Vec<(Carrier, Vec<Vertex>)> = Vec::new();
        let mut seen = HashSet::new();
        for (part_index, part) in model.parts.iter().enumerate() {
            for (index, v) in part.mesh.positions.iter().enumerate() {
                let (carrier, weights) = match &part.skin {
                    Skin::Rigid { bone } => (Carrier::Bone(*bone), [0; 4]),
                    Skin::Skinned { joints, weights } => (
                        Carrier::Joints(joints[index]),
                        weights[index].map(f64::to_bits),
                    ),
                    _ => panic!("part {part_index} has a skin the test cannot gather"),
                };
                if !seen.insert((carrier, weights, v.map(f64::to_bits))) {
                    continue;
                }
                match gathered.iter_mut().find(|g| g.0 == carrier) {
                    Some(g) => g.1.push((part_index, index)),
                    None => gathered.push((carrier, vec![(part_index, index)])),
                }
            }
        }
        gathered
            .into_iter()
            .map(|(carrier, vertices)| {
                let rest = |&(part, index): &Vertex| model.parts[part].mesh.positions[index];
                let (lo, hi) = extent(vertices.iter().map(rest));
                let mut cells: Vec<([usize; 3], Vec<Vertex>)> = Vec::new();
                for vertex in &vertices {
                    let v = rest(vertex);
                    let key = [0, 1, 2].map(|k| {
                        let span = hi[k] - lo[k];
                        if span > 0.0 {
                            (((v[k] - lo[k]) / span * CELLS as f64) as usize).min(CELLS - 1)
                        } else {
                            0
                        }
                    });
                    match cells.iter_mut().find(|c| c.0 == key) {
                        Some(c) => c.1.push(*vertex),
                        None => cells.push((key, vec![*vertex])),
                    }
                }
                let mut octants: Vec<([usize; 3], Vec<Vertex>, Vec<Cell>)> = Vec::new();
                for (key, vertices) in cells {
                    let octant = key.map(|k| 2 * k / CELLS);
                    let at = octants
                        .iter()
                        .position(|o| o.0 == octant)
                        .unwrap_or_else(|| {
                            octants.push((octant, Vec::new(), Vec::new()));
                            octants.len() - 1
                        });
                    octants[at].1.extend(&vertices);
                    octants[at].2.push(Cell::new(model, carrier, vertices));
                }
                Self {
                    whole: Cell::new(model, carrier, vertices),
                    octants: octants
                        .into_iter()
                        .map(|(_, vertices, cells)| (Cell::new(model, carrier, vertices), cells))
                        .collect(),
                }
            })
            .collect()
    }
}

impl Cell {
    fn new(model: &Model, carrier: Carrier, vertices: Vec<Vertex>) -> Self {
        let weights = |&(part, index): &Vertex| match &model.parts[part].skin {
            Skin::Skinned { weights, .. } => weights[index],
            Skin::Rigid { .. } => [1.0, 0.0, 0.0, 0.0],
            _ => panic!("part {part} has a skin the test cannot gather"),
        };
        let mut moving: Vec<usize> = match carrier {
            Carrier::Bone(bone) => vec![bone],
            Carrier::Joints(joints) => (0..4)
                .filter(|slot| vertices.iter().any(|v| weights(v)[*slot] != 0.0))
                .map(|slot| joints[slot] as usize)
                .collect(),
        };
        moving.sort_unstable();
        moving.dedup();
        let bones = moving
            .into_iter()
            .map(|bone| {
                let j = model.bones[bone].joint;
                let (lo, hi) = extent(vertices.iter().map(|&(part, index)| {
                    let v = model.parts[part].mesh.positions[index];
                    [v[0] - j[0], v[1] - j[1], v[2] - j[2]]
                }));
                let centre = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
                let half = [0, 1, 2].map(|k| 0.5 * (hi[k] - lo[k]));
                (bone, centre, half)
            })
            .collect();
        let convex = vertices.iter().all(|v| {
            let w = weights(v);
            w.iter().all(|x| *x >= 0.0) && (w[0] + w[1] + w[2] + w[3] - 1.0).abs() < 1e-12
        });
        Self {
            vertices,
            bones,
            convex,
        }
    }

    /// Whether every vertex, posed in the pose `carried` describes, lies
    /// strictly inside both of `kept`'s hulls: each bone's box, carried by
    /// the bone, does, its coordinates widened by far more than the
    /// rounding of working them out this way rather than by posing a
    /// vertex, as `Model::reach` widens its boxes.
    fn inside(&self, carried: &Carried, kept: &Kept) -> bool {
        self.convex
            && self.bones.iter().all(|(bone, centre, half)| {
                let (along, offset) = (&carried.along[*bone], carried.offset[*bone]);
                let mid = [0, 1, 2].map(|i| dot(*centre, along[i]) + offset[i]);
                let reach = [0, 1, 2].map(|i| {
                    let d = along[i];
                    d[0].abs() * half[0] + d[1].abs() * half[1] + d[2].abs() * half[2]
                });
                let size = [0, 1, 2]
                    .iter()
                    .map(|&i| mid[i].abs() + reach[i])
                    .sum::<f64>();
                let slack = 1e-9 * (1.0 + size);
                kept.holds_span(mid, reach.map(|r| r + slack))
            })
    }
}

/// The least and the greatest of `points` on each axis.
fn extent(points: impl Iterator<Item = [f64; 3]>) -> ([f64; 3], [f64; 3]) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The margins `points` need in the view that is a 288-pixel square grown
/// by them, the square at its own place: grown from none until the
/// projection of `points` in the view they make needs no more.
fn self_consistent(fit: &avatar_3d::model::fit::PictureFit, points: &[[f64; 3]]) -> Margins {
    let edge = 288.0;
    let mut m = Margins::default();
    for _ in 0..64 {
        let width = ((1.0 + m.left + m.right) * edge).ceil();
        let height = ((1.0 + m.top + m.bottom) * edge).ceil();
        let square = PictureSquare {
            x: m.left * edge,
            y: m.top * edge,
            edge,
        };
        let view = picture_view(fit, width as u32, height as u32, 1.0, square).expect("fits");
        let [l, t, r, b] = projected(&view, points, width as u32, height as u32);
        let next = Margins {
            top: ((square.y - t) / edge).max(0.0),
            left: ((square.x - l) / edge).max(0.0),
            right: ((r - square.x - edge) / edge).max(0.0),
            bottom: ((b - square.y - edge) / edge).max(0.0),
        };
        let moved = (next.top - m.top).abs()
            + (next.left - m.left).abs()
            + (next.right - m.right).abs()
            + (next.bottom - m.bottom).abs();
        m = next;
        if moved < 1e-9 {
            break;
        }
    }
    m
}

/// What one type and version showed over its genomes.
#[derive(Default)]
struct Findings {
    /// The fit's largest error, in pixels of a 288-pixel square.
    fit_error: f64,
    /// Each creature's margins, top, left, right, bottom.
    margins: Vec<[f64; 4]>,
    /// Each posed creature's margins less the exact self-consistent
    /// margins of its sampled vertices.
    excess: Vec<[f64; 4]>,
    /// Each posed creature's self-consistent margins of its reach box's
    /// corners less those of its sampled vertices.
    corner_excess: Vec<[f64; 4]>,
    /// The largest distance from an edge of the ink box to the same edge
    /// of the drawn picture's alpha box, in pixels at 288.
    ink_to_pixels: f64,
}

fn sides(m: Margins) -> [f64; 4] {
    [m.top, m.left, m.right, m.bottom]
}

/// The median and the largest of each side.
fn spread(rows: &[[f64; 4]]) -> [(f64, f64); 4] {
    std::array::from_fn(|k| {
        let mut v: Vec<f64> = rows.iter().map(|r| r[k]).collect();
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() - 1])
    })
}

/// The alpha box of the drawn picture at `size` pixels, its ground shadow
/// left out: left, top, right, bottom, each the pixel edge.
fn alpha_box(genome: &[u8], avatar_type: &str, version: u32, size: u32) -> [f64; 4] {
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Straight,
    };
    let image = render_image(genome, avatar_type, version, Mood::Neutral, size, &options)
        .expect("the picture draws");
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for y in 0..size {
        for x in 0..size {
            if image.pixels[((y * size + x) * 4 + 3) as usize] > 0 {
                let (x, y) = (f64::from(x), f64::from(y));
                out = [
                    out[0].min(x),
                    out[1].min(y),
                    out[2].max(x + 1.0),
                    out[3].max(y + 1.0),
                ];
            }
        }
    }
    out
}

/// Checks the fit and the margins of `genomes` built as `avatar_type` at
/// `version`, posing the sampled vertices of those named in `posed`, and
/// prints what they showed, naming the set as `set`.
fn check(
    avatar_type: &str,
    version: u32,
    set: &str,
    genomes: &[Genome],
    posed: &[&str],
) -> Findings {
    for name in posed {
        assert!(
            genomes.iter().any(|(n, _)| n == name),
            "{name} is not among the genomes checked"
        );
    }
    let mut findings = Findings::default();
    for (name, genome) in genomes {
        let model = fresh(avatar_type, version, genome);
        let fit = picture_fit(&model).expect("every type the stage draws has a picture");
        let margins = fit.margins.expect("the creature is fitted in every view");
        let m = sides(margins);
        assert!(
            m.iter().all(|v| v.is_finite() && *v >= 0.0),
            "{name}: {margins:?}"
        );

        // The ink box against the picture drawn at 288 pixels.
        let ink = fit.picture.ink_in_square(Some(288)).map(|v| v * 288.0);
        let alpha = alpha_box(genome, avatar_type, version, 288);
        for k in 0..4 {
            findings.ink_to_pixels = findings.ink_to_pixels.max((ink[k] - alpha[k]).abs());
        }

        // One view gives the camera's directions, which every fitted view
        // shares, so the vertices are reduced once.
        let probe = picture_view(
            &fit,
            288,
            288,
            1.0,
            PictureSquare {
                x: 0.0,
                y: 0.0,
                edge: 288.0,
            },
        )
        .expect("fits");
        let rest = reduce(&rest_points(&model), &probe);
        let box_ = model.reach();
        let corners: Vec<[f64; 3]> = (0..8)
            .map(|i| {
                [0, 1, 2].map(|k| {
                    if i >> k & 1 == 0 {
                        box_.lo[k]
                    } else {
                        box_.hi[k]
                    }
                })
            })
            .collect();
        let posed = posed
            .contains(&name.as_str())
            .then(|| sampled_vertices(&model, &probe));

        for edge in EDGES {
            let e = f64::from(edge);
            let ink = fit.picture.ink_in_square(Some(edge));
            let tolerance = FIT_TOLERANCE_AT_288 * e / 288.0;
            let grown = [(1.0 + m[1] + m[2]) * e, (1.0 + m[0] + m[3]) * e];
            for kw in SIZES {
                for kh in SIZES {
                    let (width, height) = ((kw * grown[0]).ceil(), (kh * grown[1]).ceil());
                    for fx in PLACES {
                        for fy in PLACES {
                            let square = PictureSquare {
                                x: m[1] * e + fx * (width - grown[0]),
                                y: m[0] * e + fy * (height - grown[1]),
                                edge: e,
                            };
                            let (w, h) = (width as u32, height as u32);
                            let view = picture_view(&fit, w, h, 1.0, square)
                                .unwrap_or_else(|| panic!("{name} fits in {w}x{h}"));
                            let [l, t, r, b] = projected(&view, &rest, w, h);
                            let want_height = (ink[3] - ink[1]) * e;
                            let want_bottom = square.y + ink[3] * e;
                            let want_centre = square.x + 0.5 * (ink[0] + ink[2]) * e;
                            let error = ((b - t) - want_height)
                                .abs()
                                .max((b - want_bottom).abs())
                                .max((0.5 * (l + r) - want_centre).abs());
                            assert!(
                                error <= tolerance,
                                "{name} at edge {edge} in {w}x{h}, square {square:?}: \
                                 the rest pose is {error} px off its picture"
                            );
                            findings.fit_error = findings.fit_error.max(error * 288.0 / e);
                            let held = std::iter::once(&corners).chain(posed.as_ref());
                            for (what, points) in ["reach box", "sampled vertices"].iter().zip(held)
                            {
                                let [l, t, r, b] = projected(&view, points, w, h);
                                let slack = 1e-6 * e;
                                assert!(
                                    l >= square.x - m[1] * e - slack
                                        && t >= square.y - m[0] * e - slack
                                        && r <= square.x + (1.0 + m[2]) * e + slack
                                        && b <= square.y + (1.0 + m[3]) * e + slack,
                                    "{name} at edge {edge} in {w}x{h}, square {square:?}: \
                                     the {what} spans {:?} beyond margins {margins:?}",
                                    [
                                        (square.x - l) / e,
                                        (square.y - t) / e,
                                        (r - square.x) / e - 1.0,
                                        (b - square.y) / e - 1.0,
                                    ]
                                );
                            }
                        }
                    }
                }
            }
        }

        findings.margins.push(m);
        if let Some(posed) = &posed {
            let exact = sides(self_consistent(&fit, posed));
            let boxed = sides(self_consistent(&fit, &corners));
            findings
                .excess
                .push(std::array::from_fn(|k| m[k] - exact[k]));
            findings
                .corner_excess
                .push(std::array::from_fn(|k| boxed[k] - exact[k]));
        }
    }
    let [mt, ml, mr, mb] = spread(&findings.margins);
    let [et, el, er, eb] = spread(&findings.excess);
    let [ct, cl, cr, cb] = spread(&findings.corner_excess);
    eprintln!(
        "{avatar_type} v{version}, {set}: fit error {:.4} px at 288; ink to pixels {:.2} px at 288; \
         margins median/max top {:.3}/{:.3} left {:.3}/{:.3} right {:.3}/{:.3} bottom {:.3}/{:.3}; \
         excess over exact median/max top {:.3}/{:.3} left {:.3}/{:.3} right {:.3}/{:.3} bottom {:.3}/{:.3}; \
         of it the reach box's corners top {:.3}/{:.3} left {:.3}/{:.3} right {:.3}/{:.3} bottom {:.3}/{:.3}",
        findings.fit_error,
        findings.ink_to_pixels,
        mt.0, mt.1, ml.0, ml.1, mr.0, mr.1, mb.0, mb.1,
        et.0, et.1, el.0, el.1, er.0, er.1, eb.0, eb.1,
        ct.0, ct.1, cl.0, cl.1, cr.0, cr.1, cb.0, cb.1,
    );
    findings
}

/// The picture box against the drawn picture: within two pixels at 288 on
/// every side, for antialiasing and the stroke's joins.
const INK_TO_PIXELS: f64 = 2.0;

/// Checks `genomes` as [`check`] does and the ink box against the drawn
/// picture.
fn holds(avatar_type: &str, version: u32, set: &str, genomes: &[Genome], posed: &[&str]) {
    let findings = check(avatar_type, version, set, genomes, posed);
    assert!(
        findings.ink_to_pixels <= INK_TO_PIXELS,
        "{avatar_type} v{version}: the ink box is {} px off the drawn picture",
        findings.ink_to_pixels
    );
}

/// A type and version's own test: the 13 corpus genomes and the random
/// genome of its version, posing the vertices of [`POSED`].
fn holds_on_the_corpus(avatar_type: &str, version: u32) {
    let (mut genomes, _) = corpus();
    let seed = RANDOM.start + version_index(avatar_type, version) as u32;
    genomes.push(random(seed));
    holds(avatar_type, version, "corpus", &genomes, &[POSED]);
}

#[test]
fn small_robots_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(SMALL_ROBOTS, 1);
}

#[test]
fn small_robots_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(SMALL_ROBOTS, 2);
}

#[test]
fn wild_v3_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(WILD, 3);
}

#[test]
fn wild_v4_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(WILD, 4);
}

#[test]
fn wild_plus_v1_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(WILD_PLUS, 1);
}

#[test]
fn wild_plus_v2_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(WILD_PLUS, 2);
}

/// Version 4 grows tails that reach far to one side: beside the corpus, the
/// probe genomes whose tails reach farthest beyond the rest of the creature
/// among the first 2,000, one of them bent as far as a creature gets.
#[test]
fn wild_plus_v4_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    let (mut genomes, _) = corpus();
    for (seed, strength) in [(336, None), (765, None), (1715, Some(255))] {
        let mut genome = probe_genome(seed).to_vec();
        if let Some(strength) = strength {
            // The two bytes that say how lopsided a creature is.
            genome[3072..3074].fill(strength);
        }
        genomes.push((format!("tail-{seed}"), genome));
    }
    holds(
        WILD_PLUS,
        4,
        "corpus and tails",
        &genomes,
        &[POSED, "tail-336"],
    );
}

#[test]
fn pixel_critters_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(PIXEL_CRITTERS, 1);
}

#[test]
fn pixel_critters_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(PIXEL_CRITTERS, 2);
}

#[test]
fn sprouts_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(SPROUTS, 1);
}

#[test]
fn sprouts_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(SPROUTS, 2);
}

#[test]
fn knitted_toys_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(KNITTED_TOYS, 1);
}

#[test]
fn knitted_toys_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds_on_the_corpus(KNITTED_TOYS, 2);
}

/// Version 4 grows every part and bends some toys: the corpus, and probe
/// genomes bent as far as a toy gets.
#[test]
fn knitted_toys_v4_are_fitted_to_their_picture_and_their_margins_hold() {
    let (mut genomes, _) = corpus();
    for seed in [0, 1, 2] {
        let mut genome = probe_genome(seed).to_vec();
        // The two bytes that say how lopsided a toy is.
        genome[2304..2306].fill(255);
        genomes.push((format!("bent-{seed}"), genome));
    }
    holds(
        KNITTED_TOYS,
        4,
        "corpus and bent toys",
        &genomes,
        &[POSED, "bent-0"],
    );
}

/// The rest of the set the margins were measured on, for every type and
/// version, each on its own thread: the 12 flipped corpus twins and the 15
/// random genomes the type's own test leaves out at that version, posing
/// the vertices of [`POSED`]'s twin and of the first of those random
/// genomes. Its report prints how far the margins exceed what the posed
/// vertices need.
#[test]
#[ignore = "slow: the flipped corpus twins and 15 more random genomes for every type and \
            version, about 11 s on 8 cores in release; run with cargo test --release \
            -p cortexkit-avatar-3d-stage --test stage -- --ignored --nocapture picture::"]
fn every_type_and_version_holds_on_the_flipped_twins_and_more_random_genomes() {
    let (_, flipped) = corpus();
    let twin = format!("{POSED}-flip");
    std::thread::scope(|scope| {
        for (avatar_type, versions) in TYPES {
            for (index, version) in versions.into_iter().enumerate() {
                let mut genomes = flipped.clone();
                let own = RANDOM.start + index as u32;
                genomes.extend(RANDOM.filter(|seed| *seed != own).map(random));
                let first_random = genomes[flipped.len()].0.clone();
                let twin = &twin;
                scope.spawn(move || {
                    holds(
                        avatar_type,
                        version,
                        "flipped twins and more random genomes",
                        &genomes,
                        &[twin, &first_random],
                    );
                });
            }
        }
    });
}
