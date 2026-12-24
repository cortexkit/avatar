//! The coat: the tufts of wool or fur, the spines and the warts that the
//! drawing has round the edge of the body.
//!
//! The grid a body is inflated on is as coarse as a tuft, so the body is
//! inflated from the bare skin and each tuft is a small closed solid of its
//! own, with the edge the drawing gives it and its root deep in the skin.
//! The tufts are part of the body's mesh: they have its colour and its paint
//! and move with it.
//!
//! All tufts on one plane would look like the seam of a cushion from the
//! side. So every second one sits further back, and wool and fur have
//! another row on the creature's back, where the drawing says nothing.

use avatar_wild_plus::layout::{CoatTuft, TuftKind};
use avatar_wild_plus::Layout;

use super::lay::stood;
use super::solids::{settle, spanned_from};
use super::Plan;
use crate::inflated::front::Front;
use crate::inflated::joined;
use crate::mesh::{mirror_pair, MeshError, Solid};

/// How far a tuft reaches into the skin, over the width it has there.
const ROOT: f64 = 0.6;

/// How deep a tuft of each kind is to either side of its middle, over half
/// its width.
const BUMP_DEEP: f64 = 1.15;
const LOCK_DEEP: f64 = 0.85;
const SPINE_DEEP: f64 = 0.9;

/// How far back every second tuft sits, over its half-depth.
const BACK: f64 = 0.9;

/// How far inside the outline the row on the back starts, over a tuft's
/// width, and how much farther every second tuft of it.
const INSET: [f64; 2] = [1.05, 0.8];

/// How much larger the tufts of that row are than the ones on the rim. There
/// is one for every second of those.
const LARGER: f64 = 1.3;

/// The most triangles the tufts on the rim may have.
const RIM_TRIANGLES: usize = 5_000;

/// How finely the tufts of a coat are made: how many of the drawing's points
/// of a round edge go to one of the solid's, and in how many steps its front
/// and its back round off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tufts {
    every: usize,
    steps: u32,
}

/// The ways to make them, the finest first.
const TUFTS: [Tufts; 6] = [
    Tufts { every: 1, steps: 4 },
    Tufts { every: 1, steps: 3 },
    Tufts { every: 2, steps: 3 },
    Tufts { every: 2, steps: 2 },
    Tufts { every: 3, steps: 2 },
    Tufts { every: 3, steps: 1 },
];

impl Tufts {
    /// How a tuft that is `half` wide to either side is made, `plainer` steps
    /// below the way at which it shows no corners.
    fn of(half: f64, plainer: usize) -> Self {
        let finest = match half {
            h if h > 9.0 => 0,
            h if h > 7.0 => 1,
            h if h > 4.5 => 2,
            _ => 3,
        };
        TUFTS[(finest + plainer).min(TUFTS.len() - 1)]
    }
}

/// A tuft's place: the middle and half of the line it leaves the skin on,
/// from one end to the other, and the unit way into the body.
struct Seat {
    middle: [f64; 2],
    half: [f64; 2],
    inwards: [f64; 2],
    width: f64,
}

impl Seat {
    fn of(tuft: &CoatTuft) -> Option<Self> {
        let (a, b) = (tuft.edge.first()?, tuft.edge.last()?);
        let half = [0.5 * (b.0 - a.0), 0.5 * (b.1 - a.1)];
        let l = size(half);
        if l < 0.2 {
            return None;
        }
        let middle = [0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)];
        let mut inwards = [-half[1] / l, half[0] / l];
        let out = [tuft.tip.0 - middle[0], tuft.tip.1 - middle[1]];
        if inwards[0] * out[0] + inwards[1] * out[1] > 0.0 {
            inwards = inwards.map(|v| -v);
        }
        Some(Self {
            middle,
            half,
            inwards,
            width: 2.0 * l,
        })
    }

    /// The point `along` halves from the middle and `deep` into the body.
    fn at(&self, along: f64, deep: f64) -> [f64; 2] {
        [0, 1].map(|k| self.middle[k] + along * self.half[k] + deep * self.inwards[k])
    }
}

fn size(v: [f64; 2]) -> f64 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

/// The solid of a tuft about z = 0, and its half-depth; see [`Tufts::of`].
fn solid(tuft: &CoatTuft, plainer: usize) -> Option<(Solid, f64)> {
    let seat = Seat::of(tuft)?;
    let root = ROOT * seat.width;
    let half = 0.5 * seat.width;
    let how = Tufts::of(half, plainer);
    // A pointed tuft is narrow, and its edge has few points as it is.
    let (deep, every, steps) = match tuft.kind {
        TuftKind::Bump => (BUMP_DEEP * half, how.every, how.steps),
        TuftKind::Lock => (LOCK_DEEP * half, 1, how.steps.min(2)),
        _ => (SPINE_DEEP * half, 1, how.steps.min(2)),
    };
    let mut ring: Vec<[f64; 2]> = tuft
        .edge
        .iter()
        .step_by(every)
        .map(|p| [p.0, p.1])
        .collect();
    ring.push(seat.at(0.65, root));
    ring.push(seat.at(-0.65, root));
    let solid = spanned_from(&ring, [deep; 2], steps)?;
    Some((solid, deep))
}

/// How much plainer than they could be the tufts of a coat are made that may
/// have `room` triangles, and how many those on the rim have and those on
/// the back would have.
pub(super) fn plan(layout: &Layout, room: usize) -> (usize, [usize; 2]) {
    let room = room.min(RIM_TRIANGLES);
    // The row on the back is for wool and fur, not for single warts or for
    // spines. It has a tuft for every second one on the rim.
    let wool = layout.tufts().iter().all(|t| t.kind != TuftKind::Spine) && is_wool(layout);
    let mut out = (0, [0; 2]);
    for plainer in 0..TUFTS.len() {
        let of = |t: &CoatTuft| solid(t, plainer).map_or(0, |(s, _)| s.mesh.triangles.len());
        let rim = 2 * layout.tufts().iter().map(of).sum::<usize>();
        out = (plainer, [rim, if wool { rim / 2 + 200 } else { 0 }]);
        if rim <= room {
            break;
        }
    }
    out
}

/// Whether the coat is wool or fur: tufts all along it, not warts here and
/// there, which are bumps as well.
fn is_wool(layout: &Layout) -> bool {
    let tufts = layout.tufts();
    let joined = tufts
        .windows(2)
        .filter(|w| w[0].edge.last() == w[1].edge.first())
        .count();
    2 * joined >= tufts.len()
}

/// Sets the coat of the creature `layout` describes on its body `body`, cut
/// at canvas height `cut`. `back` is the back of the bare body turned over,
/// and `plan` says how its tufts are made.
pub(in crate::wild_plus) fn grow(
    body: &mut Solid,
    layout: &Layout,
    back: &Front,
    cut: f64,
    plan: &Plan,
) -> Result<(), MeshError> {
    let axis = layout.axis_x();
    let mut solids = Vec::new();
    for (k, tuft) in layout.tufts().iter().enumerate() {
        let (Some((flat, deep)), Some(seat)) = (solid(tuft, plan.plainer), Seat::of(tuft)) else {
            continue;
        };
        let second = k % 2 == 1;
        let mut rim = flat.clone();
        for p in &mut rim.mesh.positions {
            if second {
                p[2] -= BACK * deep;
            }
        }
        solids.push(rim);
        if plan.on_back && !second {
            let far = if k % 4 == 0 { 0.0 } else { INSET[1] };
            let inset = seat.width * (INSET[0] + far);
            let tuft = behind(tuft, &flat, &seat, inset, deep, back);
            // One that lies half on the floor would be cut to a splinter.
            let stands = |s: &Solid| s.mesh.positions.iter().all(|p| p[1] < cut);
            solids.extend(tuft.filter(stands));
        }
    }
    // Cut each at the floor on its own, and let one that ends on the axis
    // reach a little over it: it would share that edge with its mirror image.
    let cut_off = solids.into_iter().filter_map(|solid| {
        let mut solid = stood(solid, cut)?;
        for p in &mut solid.mesh.positions {
            if (p[0] - axis).abs() < 0.03 {
                p[0] = axis - 0.03;
            }
        }
        Some(solid)
    });
    let Some(right) = joined(cut_off.collect()) else {
        return Ok(());
    };
    let [right_mesh, left_mesh] = mirror_pair(&right.mesh, axis)?;
    let sides = [right_mesh, left_mesh].map(|mesh| Solid {
        mesh,
        rough: right.rough.clone(),
    });
    let skin = std::mem::replace(
        body,
        Solid {
            mesh: right.mesh,
            rough: right.rough,
        },
    );
    if let Some(all) = joined(std::iter::once(skin).chain(sides).collect()) {
        *body = all;
    }
    Ok(())
}

/// The twin of a tuft on the creature's back, `inset` inside the outline: a
/// bump of wool, or a lock that lies on the skin with its tip off it. `None`
/// where the body is too thin to hold it.
fn behind(
    tuft: &CoatTuft,
    flat: &Solid,
    seat: &Seat,
    inset: f64,
    deep: f64,
    back: &Front,
) -> Option<Solid> {
    let skin = back.at(seat.at(0.0, inset))?;
    if skin < 1.5 * deep {
        return None;
    }
    // Only its back shows. Its front would have the paint of the creature's
    // front on it where it came out of the skin.
    let mut flat = flat.clone();
    flat.mesh.positions.iter_mut().for_each(|p| {
        p[2] *= if p[2] > 0.0 { 0.25 } else { 1.2 };
    });
    let by = seat.inwards.map(|v| v * inset);
    let way = [tuft.tip.0 - seat.middle[0], tuft.tip.1 - seat.middle[1]];
    let length = size(way).max(1e-6);
    // How far off the skin a tuft's middle plane lies at its root and how
    // much farther at its tip, over its half-depth.
    let (from, rise) = match tuft.kind {
        TuftKind::Bump => (-0.15, 0.0),
        _ => (-0.4, 1.1),
    };
    let mut out = flat;
    for p in &mut out.mesh.positions {
        // How far along the tuft the point lies, 0 at the skin and 1 at the
        // tip.
        let on = [p[0] - seat.middle[0], p[1] - seat.middle[1]];
        let along = (on[0] * way[0] + on[1] * way[1]) / (length * length);
        let q = [0, 1].map(|k| seat.middle[k] + LARGER * on[k] + by[k]);
        let height = back.at(q).unwrap_or(skin).max(0.0);
        *p = [
            q[0],
            q[1],
            LARGER * p[2] - height - (from + rise * along) * LARGER * deep,
        ];
    }
    settle(&mut out.mesh);
    Some(out)
}
