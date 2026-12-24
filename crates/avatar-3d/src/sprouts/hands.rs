//! The hand chain: what each side's gestures are made with.
//!
//! On each side the hand is, in order: an `arm` shoot on that side, then
//! an `ear` shoot, then the highest leaf on that side, then the highest
//! stem tip on that side or on the axis; with none, the creature makes the
//! gesture with its body alone. An arm's or an ear's hand lies at the
//! centre of what it holds, which moves with it, or else at its tip. A
//! welded arm or ear whose own axis lies, beyond the stretch inside the
//! body, within one of its widths of the body's outline is frozen: turning
//! it would tear the weld, so it is skipped and the chain passes on.

use avatar_sprouts::layout::{Layout, OrganKind, OrganShape, Shoot};

use super::body::{ring_of, OUTLINE_POINTS};
use super::grown::Lopside;
use super::organs::along;

/// What a Sprout may make a gesture with as a hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HandKind {
    /// An `arm` shoot.
    Arm,
    /// An `ear` shoot.
    Ear,
    /// A leaf, the highest on its side.
    Leaf,
    /// A stem's tip, the highest on its side.
    Stem,
}

/// A Sprout's hand priority on each side, most wanted first.
pub const HANDS: [HandKind; 4] = [HandKind::Arm, HandKind::Ear, HandKind::Leaf, HandKind::Stem];

/// The most of a gesture's angle a welded arm or ear turns when it serves
/// as a hand: a limb welded to the body turns 45% as far as a free one
/// would, so its join with the body does not open.
pub const WELDED_HAND_SHARE: f64 = 0.45;

/// The share of a gesture's angle a stem's tip turns as a hand, as Wild's
/// ears do ([`crate::wild::EAR_HAND_SHARE`]).
pub const STEM_HAND_SHARE: f64 = crate::wild::EAR_HAND_SHARE;

/// What serves as one side's hand, by the layout's indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    /// An arm or ear shoot.
    Shoot { shoot: usize },
    /// A leaf.
    Leaf { shoot: usize, organ: usize },
    /// The tip of a stem.
    Stem { shoot: usize, axis: usize },
}

/// The hands the chain picks and the welded arms and ears it skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HandPlan {
    /// The viewer's left, then right.
    pub sides: [Option<(HandKind, Pick)>; 2],
    /// The welded arm and ear shoots frozen to the body.
    pub frozen: Vec<usize>,
}

impl HandPlan {
    /// Whether the leaf `organ` of `shoot` serves as a hand.
    pub fn leaf_hand(&self, shoot: usize, organ: usize) -> bool {
        self.sides
            .iter()
            .flatten()
            .any(|(_, p)| *p == Pick::Leaf { shoot, organ })
    }
}

fn inside(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] <= p[1]) != (b[1] <= p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if x > p[0] {
                odd = !odd;
            }
        }
    }
    odd
}

fn distance_to(ring: &[[f64; 2]], p: [f64; 2]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let ap = [p[0] - a[0], p[1] - a[1]];
            let l = ab[0] * ab[0] + ab[1] * ab[1];
            let t = if l > 0.0 {
                ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = [ap[0] - t * ab[0], ap[1] - t * ab[1]];
            (d[0] * d[0] + d[1] * d[1]).sqrt()
        })
        .fold(f64::INFINITY, f64::min)
}

/// Whether a welded shoot's own axis hugs the body: beyond the stretch
/// inside the body's outline `ring`, every point lies within its width of
/// the outline.
pub(super) fn frozen(shoot: &Shoot, ring: &[[f64; 2]]) -> bool {
    let Some(own) = shoot.axes.iter().find(|a| a.parent.is_none()) else {
        return true;
    };
    own.tube
        .points
        .iter()
        .zip(&own.tube.widths)
        .filter(|(p, _)| !inside(ring, [p.0, p.1]))
        .all(|(p, w)| distance_to(ring, [p.0, p.1]) <= *w)
}

/// The side, −1, 0 or +1, of canvas x `x` from the axis.
fn side_of(x: f64, axis: f64) -> i32 {
    if x < axis {
        -1
    } else if x > axis {
        1
    } else {
        0
    }
}

/// Where a leaf serves as a hand: the middle of its blade, or halfway
/// along its heading for any other leaf.
pub(super) fn leaf_middle(shoot: &Shoot, organ: usize) -> [f64; 2] {
    let o = &shoot.organs[organ];
    let (direction, length) = match &o.shape {
        OrganShape::Blade(b) if b.midrib.len() >= 2 => {
            let midrib: Vec<[f64; 2]> = b.midrib.iter().map(|p| [p.0, p.1]).collect();
            return along(&midrib, 0.5);
        }
        OrganShape::Blade(b) => (b.direction, b.length),
        OrganShape::Leaflets(l) => (l.direction, l.length),
        OrganShape::Fan(f) => (f.direction, f.length),
        OrganShape::Needles(n) => (n.direction, n.length),
        OrganShape::Crozier(c) => (c.direction, c.length),
        _ => (o.heading, 0.0),
    };
    [
        o.base.0 + 0.5 * length * direction.0,
        o.base.1 + 0.5 * length * direction.1,
    ]
}

/// The hand chain of the creature `layout` describes, whose shoots at rest
/// are `shoots` and whose body `lopside` bends.
pub(super) fn plan(layout: &Layout, lopside: Option<&Lopside>, shoots: &[Shoot]) -> HandPlan {
    let axis = layout.axis_x();
    // Which side of the body a point lies on, wherever its middle leans.
    let side_of = |p: (f64, f64)| {
        let p = [p.0, p.1];
        side_of(lopside.map_or(p, |l| l.even(p))[0], axis)
    };
    let ring = ring_of(&layout.drawn_body().outline, OUTLINE_POINTS);
    let frozen: Vec<usize> = shoots
        .iter()
        .enumerate()
        .filter(|(_, s)| s.welded && (s.place == "arm" || s.place == "ear") && frozen(s, &ring))
        .map(|(i, _)| i)
        .collect();
    let mut sides = [None, None];
    for (slot, side) in [(0, -1), (1, 1)] {
        let serves = |p: (f64, f64)| {
            let s = side_of(p);
            s == side || s == 0
        };
        let pick_place = |place: &str| {
            shoots.iter().enumerate().find_map(|(i, s)| {
                let tip = s.axes.iter().find(|a| a.parent.is_none())?;
                let root = tip.tube.points.first()?;
                (s.place == place && !frozen.contains(&i) && side_of(*root) == side)
                    .then_some(Pick::Shoot { shoot: i })
            })
        };
        let leaf = || {
            let mut best: Option<(f64, Pick)> = None;
            for (i, s) in shoots.iter().enumerate() {
                for (k, o) in s.organs.iter().enumerate() {
                    if o.kind != OrganKind::Leaf || !serves(o.base) {
                        continue;
                    }
                    let y = leaf_middle(s, k)[1];
                    if best.is_none_or(|(b, _)| y < b) {
                        best = Some((y, Pick::Leaf { shoot: i, organ: k }));
                    }
                }
            }
            best.map(|b| b.1)
        };
        let stem = || {
            let mut best: Option<(f64, Pick)> = None;
            for (i, s) in shoots.iter().enumerate() {
                for (a, ax) in s.axes.iter().enumerate() {
                    if ax.welded {
                        continue;
                    }
                    let Some(tip) = ax.tube.points.last() else {
                        continue;
                    };
                    if !serves(*tip) || ax.tube.points.len() < 2 {
                        continue;
                    }
                    if best.is_none_or(|(b, _)| tip.1 < b) {
                        best = Some((tip.1, Pick::Stem { shoot: i, axis: a }));
                    }
                }
            }
            best.map(|b| b.1)
        };
        sides[slot] = pick_place("arm")
            .map(|p| (HandKind::Arm, p))
            .or_else(|| pick_place("ear").map(|p| (HandKind::Ear, p)))
            .or_else(|| leaf().map(|p| (HandKind::Leaf, p)))
            .or_else(|| stem().map(|p| (HandKind::Stem, p)));
    }
    HandPlan { sides, frozen }
}
