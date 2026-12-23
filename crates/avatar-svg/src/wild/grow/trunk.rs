//! The outline's second level: the spoke ring of version 5, reshaped.
//!
//! The spokes give the big shape, and it stays. Broad genes then make the
//! crown, the middle and the base a little wider or narrower and the whole
//! body a little taller or shorter, which is what tells two creatures apart
//! at icon size. Twenty knots down one side make small features on the big
//! shape: a shoulder, a notch, a hump, a toe. Each knot has a place, a size
//! and a softness. A knot's size grows with the cube of its gene, so most
//! knots barely show and a few are clear: twenty knots of one strength would
//! make every creature the same wobbly pebble.
//!
//! Only the right half is ever built. The left half is its mirror image, so
//! the outline is symmetric to the last bit.

use super::genes::{Genes, TRUNK};
use super::Pt;
use crate::wild::math;

/// How far a broad gene widens or narrows the body, and how far it makes it
/// taller or shorter, as shares. A person must see the version 5 creature
/// in the version 6 one, so this stays small.
const BROAD: f64 = 0.12;
/// How many knots run down the side.
const KNOTS: usize = 20;
/// The furthest a knot moves the outline out and in, as shares of the
/// trunk's size on a calm outline. In is less: a deep notch reads as a tear.
const OUT: f64 = 0.24;
const IN: f64 = 0.18;

/// One knot of the outline.
#[derive(Clone, Copy, Debug)]
pub struct Knot {
    /// Where it sits down the half outline, from 0 at the crown to 1 at the
    /// middle of the base.
    pub at: f64,
    /// How far it moves the outline: out above 0, in below, up to 1.
    pub push: f64,
    /// How far along the outline it reaches to either side, as a share of
    /// the half outline's length.
    pub reach: f64,
}

/// The trunk's own genes.
#[derive(Clone, Debug)]
pub struct TrunkGenes {
    /// Widths of the crown, the middle and the base, and height over width:
    /// each -1 to 1.
    pub broad: [f64; 4],
    pub knots: Vec<Knot>,
}

impl TrunkGenes {
    /// How much taller than version 5's the body is, for its spokes.
    pub(super) fn tall(&self) -> f64 {
        1.0 + BROAD * self.broad[3]
    }

    /// Bytes 0 to 3 of the region are the broad genes; each knot has three
    /// bytes from byte 8 on: its size, its place and its softness.
    pub(super) fn read(bytes: &[u8; crate::wild::GENOME_LEN]) -> Self {
        let g = Genes::new(bytes, TRUNK);
        let spacing = 1.0 / KNOTS as f64;
        let knots = (0..KNOTS)
            .map(|k| {
                let slot = 8 + 3 * k;
                let v = g.centred(slot);
                let push = v * v * v;
                let soft = g.unit(slot + 2);
                // A notch is never narrow, and neither is anything at the
                // crown: a narrow bump there reads as a hat's button.
                let least = if push < 0.0 || k < 2 { 1.5 } else { 0.95 };
                Knot {
                    at: spacing * (k as f64 + 0.5 + 0.8 * (g.unit(slot + 1) - 0.5)),
                    push: if k < 2 { 0.6 * push } else { push },
                    reach: spacing * (least + 2.0 * soft * soft),
                }
            })
            .collect();
        Self {
            broad: [0, 1, 2, 3].map(|i| g.centred(i)),
            knots,
        }
    }
}

/// A stretch of the body's height, as the ring has it, that must not get
/// narrower because the face needs it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Guard {
    pub(super) top: f64,
    pub(super) bottom: f64,
}

/// The right half of the closed outline `pts` that `build_raw_symmetric`
/// made, from the top of the axis down to its bottom, clockwise.
///
/// The ring runs evenly round, 18 points to a spoke, so it meets the axis
/// either at a spoke or half way between two, and its two axis points are
/// half the ring apart.
pub(super) fn right_half(pts: &[Pt]) -> Vec<Pt> {
    let n = pts.len();
    let half = n / 2;
    let size = pts
        .iter()
        .fold(0.0_f64, |m, p| m.max(p.0.abs()).max(p.1.abs()));
    let near = |a: Pt, b: Pt| (a.0 + b.0).abs() < 1e-6 * size && (a.1 - b.1).abs() < 1e-6 * size;
    let top = (0..half)
        .step_by(9)
        .find(|&a| {
            (1..half)
                .step_by(4)
                .all(|k| near(pts[(a + k) % n], pts[(a + n - k) % n]))
        })
        .unwrap_or(0);
    let top = if pts[top].1 <= pts[(top + half) % n].1 {
        top
    } else {
        top + half
    };
    let mut right: Vec<Pt> = (0..=half).map(|k| pts[(top + k) % n]).collect();
    right[0].0 = 0.0;
    right[half].0 = 0.0;
    tidy(right, size)
}

/// The width, as a share of the body's size, below which a neck between two
/// stretches of outline is little more than a line: about two canvas units.
const PINCH: f64 = 0.03;

/// Cleans the half outline `right` of a body of size `size`: what is too
/// small to be a shape would only show as dirt on the line.
fn tidy(right: Vec<Pt>, size: f64) -> Vec<Pt> {
    let mut right = trim(right, PINCH * size);
    right.reverse();
    let mut right = trim(right, PINCH * size);
    right.reverse();
    for p in &mut right {
        p.0 = p.0.max(0.0);
    }
    unpinch(unloop(right), PINCH * size)
}

/// Cuts the start of `right`, which lies on the axis, back to where the line
/// leaves the axis for good. Before that it may cross the axis or all but
/// touch it, which would be drawn as a bead on the body or a pinhole in it,
/// or run along it as a whisker thinner than the pen.
fn trim(mut right: Vec<Pt>, neck: f64) -> Vec<Pt> {
    let third = right.len() / 3;
    let near = |i: usize| right[i].0 <= 0.6 * neck;
    let back = (1..third).rev().find(|&i| near(i));
    if let Some(i) = back {
        let crossed = right[..=i].iter().any(|p| p.0 < 0.0);
        let left = right[..i].iter().any(|p| p.0 > neck);
        let along = (right[i].1 - right[0].1).abs() > 2.0 * neck;
        if crossed || left || along {
            right.drain(..i);
        }
    }
    right[0].0 = 0.0;
    right
}

/// Cuts off whatever hangs on the open line `pts` by a neck narrower than
/// `neck`: the end of a horn thinner than the pen, which shows as a
/// whisker, and the inside of a notch whose mouth the pen closes, which
/// shows as a pinhole. A long stretch stays whatever its neck.
fn unpinch(mut pts: Vec<Pt>, neck: f64) -> Vec<Pt> {
    let longest = length(&pts) / 7.0;
    let mut i = 0;
    while i + 3 < pts.len() {
        let mut way = 0.0;
        let mut cut = None;
        for j in i + 1..pts.len() {
            way += dist(pts[j - 1], pts[j]);
            if way > longest {
                break;
            }
            if way > 3.0 * neck && dist(pts[i], pts[j]) < neck {
                cut = Some(j);
            }
        }
        if let Some(j) = cut {
            pts.drain(i + 1..j);
        }
        i += 1;
    }
    pts
}

/// Where the segments `a` to `b` and `c` to `d` cross, if they do.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let (rx, ry) = (b.0 - a.0, b.1 - a.1);
    let (sx, sy) = (d.0 - c.0, d.1 - c.1);
    let den = rx * sy - ry * sx;
    if den == 0.0 {
        return None;
    }
    let (qx, qy) = (c.0 - a.0, c.1 - a.1);
    let t = (qx * sy - qy * sx) / den;
    let u = (qx * ry - qy * rx) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then(|| (a.0 + rx * t, a.1 + ry * t))
}

/// Cuts the small loops out of the open line `pts`. A spline drawn tightly
/// round a sharp turn crosses itself there, and the loop shows as a bead, a
/// hook or a pinhole at the tip. A loop longer than a seventh of the line
/// is a shape of its own and stays.
pub(super) fn unloop(mut pts: Vec<Pt>) -> Vec<Pt> {
    let longest = length(&pts) / 7.0;
    let mut i = 0;
    while i + 3 < pts.len() {
        let mut way = 0.0;
        let mut cut = None;
        for j in i + 2..pts.len() - 1 {
            way += dist(pts[j - 1], pts[j]);
            if way > longest {
                break;
            }
            // The last crossing within reach, so that nested loops go in one
            // cut.
            if let Some(p) = crossing(pts[i], pts[i + 1], pts[j], pts[j + 1]) {
                cut = Some((j, p));
            }
        }
        if let Some((j, p)) = cut {
            pts.splice(i + 1..=j, [p]);
        }
        i += 1;
    }
    pts
}

/// The closed outline whose right half is `right`: the half and its exact
/// mirror image.
pub(super) fn close(right: &[Pt]) -> Vec<Pt> {
    let mut out = right.to_vec();
    out.extend(right[1..right.len() - 1].iter().rev().map(|p| (-p.0, p.1)));
    out
}

/// The length of the open line through `pts`.
pub(super) fn length(pts: &[Pt]) -> f64 {
    pts.windows(2).map(|w| dist(w[0], w[1])).sum()
}

fn dist(a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (dx * dx + dy * dy).sqrt()
}

/// How far from the ring's middle the closed outline `outline` lies in the
/// direction `theta`: the nearest crossing, or `None` where it has none.
pub(super) fn radius_at(outline: &[Pt], theta: f64) -> Option<f64> {
    let (dx, dy) = (math::cos(theta), math::sin(theta));
    let across = |p: Pt| p.0 * dy - p.1 * dx;
    (0..outline.len())
        .filter_map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
            let (sa, sb) = (across(a), across(b));
            if (sa <= 0.0) == (sb <= 0.0) {
                return None;
            }
            let t = sa / (sa - sb);
            let along = (a.0 + (b.0 - a.0) * t) * dx + (a.1 + (b.1 - a.1) * t) * dy;
            (along > 1e-9).then_some(along)
        })
        .min_by(|a, b| math::compare(*a, *b))
}

/// The point of the closed outline `outline` nearest to `p`.
pub(super) fn nearest(outline: &[Pt], p: Pt) -> Pt {
    let mut best = (f64::MAX, p);
    for (i, &a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let along = ((p.0 - a.0) * ex + (p.1 - a.1) * ey) / (ex * ex + ey * ey).max(1e-12);
        let t = along.clamp(0.0, 1.0);
        let q = (a.0 + ex * t, a.1 + ey * t);
        let d = dist(p, q);
        if d < best.0 {
            best = (d, q);
        }
    }
    best.1
}

/// The radius of the circle with the area of the closed outline whose right
/// half is `right`.
pub(super) fn size(right: &[Pt]) -> f64 {
    let area: f64 = right
        .windows(2)
        .map(|w| (w[1].1 - w[0].1) * (w[0].0 + w[1].0))
        .sum();
    (area.abs() / std::f64::consts::PI).sqrt()
}

/// 0 below 0, 1 above 1 and a smooth rise between them.
pub(super) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the outline may move at each point of the half outline `right`
/// before it meets another part of itself: the distance to the nearest such
/// part, which is the other side of a thin horn or of a narrow notch. A stretch of outline counts as another part when the way
/// to it along the outline is much longer than the way across. Towards a
/// sharp tip the two sides close in on each other, so the room runs out and
/// the tip stays as it is. The room is measured at every third point and
/// holds until the next.
fn room(right: &[Pt]) -> Vec<f64> {
    /// The way along the outline over the way across it, above which two
    /// points are on different parts. Round a circle it is at most 1.57.
    const APART: f64 = 1.9;
    let ring = close(right);
    let n = ring.len();
    let mut along = Vec::with_capacity(n + 1);
    along.push(0.0);
    for i in 0..n {
        along.push(along[i] + dist(ring[i], ring[(i + 1) % n]));
    }
    let round = along[n];
    let mut out: Vec<f64> = Vec::with_capacity(right.len());
    for (i, &p) in right.iter().enumerate() {
        if i % 3 != 0 {
            out.push(out[i - 1]);
            continue;
        }
        let mut near = f64::MAX;
        for (j, &q) in ring.iter().enumerate() {
            let way = (along[j] - along[i]).abs();
            let way = way.min(round - way);
            let across = dist(p, q);
            if across < near && way > APART * across {
                near = across;
            }
        }
        out.push(near);
    }
    out
}

/// The outward normals of the half outline `right`, each across the line
/// between its two neighbours, a missing neighbour at an end being the
/// mirror image of the one it has.
fn normals(right: &[Pt]) -> Vec<Pt> {
    let n = right.len();
    let mirror = |p: Pt| (-p.0, p.1);
    (0..n)
        .map(|i| {
            let a = if i == 0 {
                mirror(right[1])
            } else {
                right[i - 1]
            };
            let b = if i == n - 1 {
                mirror(right[n - 2])
            } else {
                right[i + 1]
            };
            let l = dist(a, b).max(1e-12);
            ((b.1 - a.1) / l, -(b.0 - a.0) / l)
        })
        .collect()
}

/// Two passes of a three-point average over `values`, each end's missing
/// neighbour being its mirror image, which equals the one it has.
fn soften(values: &mut [f64]) {
    let n = values.len();
    for _ in 0..2 {
        let before = values.to_vec();
        for i in 0..n {
            let a = before[if i == 0 { 1 } else { i - 1 }];
            let b = before[if i == n - 1 { n - 2 } else { i + 1 }];
            values[i] = 0.5 * before[i] + 0.25 * (a + b);
        }
    }
}

/// What a trunk is grown with besides its genes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Terms {
    /// Scales the knots, from 0 to 1: an outline that is busy already takes
    /// less.
    pub(super) calm: f64,
    /// Whether to use the knots at all.
    pub(super) knots: bool,
    /// Keeps the face's stretch of the body from getting narrower.
    pub(super) guard: Option<Guard>,
    /// The height of the brows. What stands above them is the creature's
    /// top.
    pub(super) brows: Option<f64>,
}

/// How much of a knot's push the top above height `brows` takes, from 0 to
/// 1. A steep top, a spire or a stalk, takes hardly any: swollen half way
/// up it reads as an onion or a lamp. A low, broad one takes all of it.
fn top_share(right: &[Pt], brows: f64) -> f64 {
    let top = right[0].1;
    let wide = right
        .iter()
        .take_while(|p| p.1 < brows)
        .fold(0.0_f64, |m, p| m.max(p.0));
    let steep = (brows - top) / wide.max(1e-9);
    1.0 - 0.92 * smooth((steep - 0.45) / 0.5)
}

/// Reshapes the half outline `right` by its genes, on the `terms` given.
pub(super) fn grow(right: &[Pt], genes: &TrunkGenes, terms: Terms) -> Vec<Pt> {
    let Terms {
        calm,
        knots,
        guard,
        brows,
    } = terms;
    let (top, bottom) = right
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let tall = (bottom - top).max(1e-9);
    let guarded = |y: f64| -> f64 {
        // 1 well inside the guarded stretch, fading to 0 a tenth of the
        // body's height outside it.
        guard.map_or(0.0, |g| {
            let out = (g.top - y).max(y - g.bottom).max(0.0) / (0.1 * tall);
            (1.0 - out).max(0.0)
        })
    };
    let keep = |v: f64, y: f64| if v < 0.0 { v * (1.0 - guarded(y)) } else { v };

    let [crown, middle, base, _] = genes.broad;
    let mut pts: Vec<Pt> = right
        .iter()
        .map(|&(x, y)| {
            // The three widths share the height out between them, each fading
            // smoothly into the next. The ring's origin stays where it is,
            // because the limbs are placed round it.
            let t = (y - top) / tall;
            let upper = smooth(1.0 - t / 0.55);
            let lower = smooth((t - 0.45) / 0.55);
            let wide = crown * upper + middle * (1.0 - upper - lower) + base * lower;
            (x * (1.0 + keep(BROAD * wide, y)), y * genes.tall())
        })
        .collect();
    if !knots {
        return pts;
    }

    let total = length(&pts).max(1e-9);
    let size = size(&pts);
    // How much less a height takes for being part of a steep top, fading out
    // a tenth of the body's height below the brows.
    let less = brows.map_or(0.0, |b| 1.0 - top_share(right, b));
    let high = |y: f64| brows.map_or(0.0, |b| less * (1.0 - smooth((y - b) / (0.1 * tall))));
    let normals = normals(&pts);
    let room = room(&pts);
    let mut along = 0.0;
    let mut moves: Vec<f64> = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        if i > 0 {
            along += dist(pts[i - 1], pts[i]);
        }
        let s = along / total;
        let mut push = 0.0;
        for k in &genes.knots {
            // A knot near an end acts on the other side of the axis too, so
            // that the two halves meet smoothly.
            for at in [k.at, -k.at, 2.0 - k.at] {
                let d = (s - at) / k.reach;
                if d.abs() < 1.0 {
                    let w = 1.0 - d * d;
                    push += k.push * w * w;
                }
            }
        }
        let push = calm * size * if push < 0.0 { IN * push } else { OUT * push };
        let push = keep(push, right[i].1) * (1.0 - high(right[i].1));
        // Both sides of a horn may move at once, so each takes only a small
        // share of the room between them, and less of it inwards: a pinched
        // horn ends in a whisker.
        // A thin one takes next to nothing: a bump on it reads as a bead.
        let share = smooth((room[i] / size - 0.15) / 0.4);
        moves.push(push.clamp(-0.12 * share * room[i], 0.2 * share * room[i]));
    }
    soften(&mut moves);
    let ground = pts.iter().fold(f64::MIN, |m, p| m.max(p.1));
    for (i, p) in pts.iter_mut().enumerate() {
        let (nx, ny) = normals[i];
        // Under the body the outline hardly moves up or down, so that the
        // creature still sits flat on the ground.
        let low = ((p.1 - (ground - 0.12 * tall)) / (0.12 * tall)).clamp(0.0, 1.0);
        let down = moves[i] * ny * (1.0 - 0.75 * low);
        *p = (p.0 + moves[i] * nx, p.1 + down);
    }
    tidy(pts, size)
}
