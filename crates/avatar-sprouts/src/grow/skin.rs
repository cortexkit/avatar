//! The grown skin: the marks version 3 draws, each with a course, a size
//! and a place of its own. No mark is added and none is lost, so a plain
//! sprout stays plain.
//!
//! The marks are moved where version 3 lays them, on its body, before they
//! go through the map to the grown body with everything else. Marks of
//! different kinds move in different ways:
//!
//! * A long line down the body (a vein, a rib, a stripe, a seam) sways at
//!   its top, its middle and its foot, starts and ends where it likes, and
//!   has its own weight. The wool tufts on a cactus's rib go with it.
//! * Marks that cover the whole body in a pattern (scales, drupelets,
//!   florets, areoles) move with one slow drift over the body, so that the
//!   pattern is uneven but never torn.
//! * A single mark (a speckle, a dimple, a scar, a ring, a leaf in a shrub)
//!   has its own size and place.

use super::{genes, step, Grow};
use crate::body::{Body, Kind};
use crate::geometry::{Geo, Node};
use crate::maths::{clamp, lerp, max, min, rot, V};
use crate::skin::Skin;

/// Six bytes for each of nine long lines.
const LINES: usize = genes::SKIN;
/// The drift: a grid of four places across and five down, two bytes each.
const DRIFT: usize = genes::SKIN + 54;
/// Three bytes for each of twenty-two single marks.
const MARKS: usize = genes::SKIN + 94;

/// A long line's own course.
struct Course {
    /// How far across the body it runs in version 3, as a share of the
    /// half-width.
    f: f64,
    /// How far it sways at its top, its middle and its foot, in units.
    sway: [f64; 3],
    /// Where it starts and ends, as shares of its course in version 3.
    ends: [f64; 2],
    /// Its weight at its top, its middle and its foot, as factors.
    weight: [f64; 3],
}

fn three(k: [f64; 3], t: f64) -> f64 {
    if t < 0.5 {
        lerp(k[0], k[1], step(0.0, 0.5, t))
    } else {
        lerp(k[1], k[2], step(0.5, 1.0, t))
    }
}

impl Course {
    fn read(gr: &Grow, i: usize, f: f64, b: &Body, stripe: bool) -> Self {
        let o = LINES + 6 * (i % 9);
        let reach = 0.13 * b.w;
        Self {
            f,
            sway: std::array::from_fn(|k| reach * gr.signed(o + k)),
            ends: if stripe {
                [0.0, 1.0]
            } else {
                [gr.lin(o + 3, 0.0, 0.26), gr.lin(o + 4, 0.74, 1.0)]
            },
            weight: if stripe {
                std::array::from_fn(|k| gr.lin(o + 3 + k, 0.4, 1.8))
            } else {
                [gr.lin(o + 5, 0.75, 1.5); 3]
            },
        }
    }

    /// Where the line's own course takes a point near it.
    fn map(&self, b: &Body, p: V) -> V {
        let t = clamp((p[1] - b.top) / b.h, 0.0, 1.0);
        let moved = lerp(self.ends[0], self.ends[1], t);
        let y = b.top + moved * b.h;
        let half = |y: f64| max(b.hw(y), 0.25 * b.w);
        // Along a stripe, its width swells and shrinks about its middle.
        let middle = self.f * b.hw(p[1]);
        let off = p[0] - middle;
        [
            middle * half(y) / half(p[1]) + off * three(self.weight, t) + three(self.sway, t),
            y,
        ]
    }
}

/// How far the whole pattern drifts at a point, in units.
fn drift(gr: &Grow, b: &Body, p: V, reach: f64) -> V {
    let u = clamp((p[0] / b.w + 1.0) / 2.0, 0.0, 1.0) * 3.0;
    let v = clamp((p[1] - b.top) / b.h, 0.0, 1.0) * 4.0;
    let (i, j) = (min(u.floor(), 2.0), min(v.floor(), 3.0));
    let (s, t) = (step(0.0, 1.0, u - i), step(0.0, 1.0, v - j));
    let at = |i: usize, j: usize, k: usize| gr.signed(DRIFT + 2 * (4 * j + i) + k);
    let (i, j) = (i as usize, j as usize);
    std::array::from_fn(|k| {
        reach
            * lerp(
                lerp(at(i, j, k), at(i + 1, j, k), s),
                lerp(at(i, j + 1, k), at(i + 1, j + 1, k), s),
                t,
            )
    })
}

/// Moves one mark, drawn by one or more items, to its own place and gives it
/// its own size and turn.
fn own_mark(gr: &Grow, b: &Body, i: usize, items: &mut [Node], reach: f64) {
    sized_mark(gr, b, i, items, reach, [0.65, 1.5]);
}

/// As [`own_mark`], with its size a factor from `sizes[0]` to `sizes[1]`.
fn sized_mark(gr: &Grow, b: &Body, i: usize, items: &mut [Node], reach: f64, sizes: [f64; 2]) {
    let o = MARKS + 3 * (i % 22);
    let place = gr.byte(o);
    let half = |v: u8| f64::from(v & 15) / 7.5 - 1.0;
    let to = [
        reach * 0.09 * b.w * half(place >> 4),
        reach * 0.05 * b.h * half(place),
    ];
    let size = gr.lin(o + 1, sizes[0], sizes[1]);
    // Only a mark with a direction shows that it is turned, so a round one
    // leaves this byte alone.
    let round = items.iter().all(|n| {
        matches!(
            n,
            Node::Item {
                geo: Geo::Circle { .. } | Geo::Ellipse { .. },
                ..
            }
        )
    });
    let turn = if round { 0.0 } else { 0.5 * gr.signed(o + 2) };
    let bx = items
        .iter()
        .fold(None, |a, n| crate::geometry::join_box(a, n.bx()))
        .unwrap_or([0.0; 4]);
    let c = [(bx[0] + bx[2]) / 2.0, (bx[1] + bx[3]) / 2.0];
    for item in items.iter_mut() {
        item.map(&|p| {
            let v = rot([(p[0] - c[0]) * size, (p[1] - c[1]) * size], turn);
            [c[0] + v[0] + to[0], c[1] + v[1] + to[1]]
        });
        if let Node::Item { geo, .. } = item {
            match geo {
                Geo::Circle { r, .. } => *r *= size,
                Geo::Ellipse { rx, ry, .. } => {
                    *rx *= size;
                    *ry *= size;
                }
                Geo::Path(_) => {}
            }
        }
    }
}

/// How far across the body a long line runs, as a share of the half-width
/// at its middle, or `None` for a mark that is no long line.
fn long_line(item: &Node, b: &Body) -> Option<f64> {
    let bx = item.bx()?;
    let Node::Item {
        geo: Geo::Path(_), ..
    } = item
    else {
        return None;
    };
    if bx[3] - bx[1] < 0.5 * b.h {
        return None;
    }
    // A meridian leans outwards from the axis: its outer edge is its place
    // at the body's widest.
    let x = if bx[0] + bx[2] >= 0.0 { bx[2] } else { bx[0] };
    Some(x / b.w)
}

/// Shapes the marks `skin` of version 3's body `old`, in its coordinates.
/// `lumps` says how much each of a shrub's lobes grew.
pub(crate) fn shape(gr: &Grow, skin: &mut Skin, old: &Body, lumps: &[f64]) {
    let gloss = usize::from(skin.gloss);
    let marks = skin.items.len() - gloss;
    let kind = skin.kind;
    let (items, shine) = skin.items.split_at_mut(marks);
    for item in shine.iter_mut() {
        own_mark(gr, old, 21, std::slice::from_mut(item), 1.0);
    }
    match kind {
        "veins" | "stripes" | "ribs" | "seam" => {
            let mut courses: Vec<Course> = Vec::new();
            let mut single = 0;
            for item in items.iter_mut() {
                if let Some(f) = long_line(item, old) {
                    // The outer edge of a stripe lies outside its middle.
                    let stripe = kind == "stripes";
                    let f = if stripe {
                        stripe_middle(item, old, f)
                    } else {
                        f
                    };
                    let course = Course::read(gr, courses.len(), f, old, stripe);
                    item.map(&|p| course.map(old, p));
                    if !stripe {
                        item.style_mut().sw *= course.weight[0];
                    }
                    courses.push(course);
                } else if kind == "ribs" {
                    let c = item.bx().expect("a tuft has a box");
                    let p = [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0];
                    let f = p[0] / max(old.hw(p[1]), 1.0);
                    let near = courses
                        .iter()
                        .min_by(|a, b| (a.f - f).abs().total_cmp(&(b.f - f).abs()));
                    if let Some(course) = near {
                        // A tuft keeps its height on the rib that bends
                        // under it.
                        item.map(&|p| {
                            let t = clamp((p[1] - old.top) / old.h, 0.0, 1.0);
                            [p[0] + three(course.sway, t), p[1]]
                        });
                    }
                } else {
                    own_mark(gr, old, single, std::slice::from_mut(item), 0.6);
                    single += 1;
                }
            }
        }
        "scales" | "drupelets" | "florets" | "areoles" => {
            for item in items.iter_mut() {
                item.map(&|p| {
                    let d = drift(gr, old, p, 6.5);
                    [p[0] + d[0], p[1] + d[1]]
                });
            }
        }
        "tufts" => {
            let lobes = &old.lobes;
            let (scallops, leaves) = items.split_at_mut(lobes.len().min(items.len()));
            for (i, item) in scallops.iter_mut().enumerate() {
                let (l, k) = (lobes[i], lumps.get(i).copied().unwrap_or(1.0));
                item.map(&|p| [l[0] + (p[0] - l[0]) * k, l[1] + (p[1] - l[1]) * k]);
            }
            for (i, item) in leaves.iter_mut().enumerate() {
                own_mark(gr, old, i, std::slice::from_mut(item), 1.0);
            }
        }
        // A dimple is a crease and a dot, and the crease between two joints
        // of a cane a dark and a light line: each pair moves as one mark.
        "dimples" => own_marks(gr, old, items, 2),
        "rings" => own_marks(
            gr,
            old,
            items,
            if old.kind == Kind::Taproot { 1 } else { 2 },
        ),
        "speckles" => own_marks(gr, old, items, 1),
        // The scar on a plain seed stays a small one.
        _ => sized_mark(gr, old, 0, items, 1.0, [0.6, 1.0]),
    }
}

fn own_marks(gr: &Grow, b: &Body, items: &mut [Node], each: usize) {
    for (i, mark) in items.chunks_mut(each).enumerate() {
        own_mark(gr, b, i, mark, 1.0);
    }
}

/// How far across the body the middle of a stripe runs, as a share of the
/// half-width, given the place `f` of its outer edge.
fn stripe_middle(item: &Node, b: &Body, f: f64) -> f64 {
    let Node::Item {
        geo: Geo::Path(d), ..
    } = item
    else {
        return f;
    };
    // The points down one edge, then back up the other: the two edges at
    // half height are a quarter and three quarters of the way round.
    let ends: Vec<V> = d
        .subs
        .iter()
        .flat_map(|s| s.segments.iter())
        .map(crate::geometry::end_of)
        .collect();
    let n = ends.len();
    let (p, q) = (ends[n / 4], ends[3 * n / 4]);
    (p[0] / max(b.hw(p[1]), 1.0) + q[0] / max(b.hw(q[1]), 1.0)) / 2.0
}
