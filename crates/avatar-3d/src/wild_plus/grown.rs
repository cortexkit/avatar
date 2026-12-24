//! The solids of a creature whose shapes grew from its genome, as version 4
//! draws them.
//!
//! The body is inflated from its outline as the earlier versions' are, and
//! the parts are placed as theirs are. But a grown creature has thinner
//! necks, thinner tips and pieces of every shape, and the earlier versions
//! must stay what they are, so what that needs is here and not in the code
//! they share:
//!
//! - the body is inflated on a grid as fine as the triangles the parts leave
//!   allow, and its thin stretches are widened to what that grid can hold
//!   ([`body`]);
//! - its coat is a row of small solids on its skin ([`coat`]);
//! - each piece of a part is made from the points of its own outline
//!   ([`solids`]), and laid on what it is drawn on ([`lay`]);
//! - parts that cross lie in front of each other as they are drawn
//!   ([`order`]).

mod body;
mod coat;
mod lay;
mod order;
mod solids;

pub(super) use body::{body, Inside};
pub(super) use coat::grow as grow_coat;
pub(super) use lay::{lay, perched, stood};
pub(super) use order::order;
pub(super) use solids::Detail;

use avatar_svg::Rgb;
use avatar_wild_plus::Layout;

use super::depth::Depth;
use super::shapes::{contact_shift, move_deep, Context};
use crate::mesh::Solid;

/// The most triangles a grown creature should have, a little less than the
/// 12,000 any creature may.
const MOST_TRIANGLES: usize = 11_500;

/// About how many of them its parts may take before they are made coarser.
const PARTS_TRIANGLES: f64 = 4_200.0;

/// How many triangles a body needs beside a coat.
const BODY_BESIDE_COAT: usize = 4_000;

/// How the triangles of a creature are shared out.
#[derive(Clone, Copy, Debug)]
pub(super) struct Plan {
    /// How finely its parts are made.
    pub detail: Detail,
    /// How much plainer than they could be the tufts of its coat are made,
    /// and whether it has a row on the back.
    pub plainer: usize,
    pub on_back: bool,
    /// How many triangles are left for the bare body.
    pub body: usize,
}

impl Plan {
    /// The plan for the creature `layout` describes.
    pub fn of(layout: &Layout, depth: &Depth) -> Self {
        let mut parts = lay::triangles(layout, depth, Detail::FULL);
        let detail = Detail::within(parts, PARTS_TRIANGLES);
        if detail != Detail::FULL {
            parts = lay::triangles(layout, depth, detail);
        }
        let room = MOST_TRIANGLES.saturating_sub(parts + BODY_BESIDE_COAT);
        let (plainer, [rim, back]) = coat::plan(layout, room);
        let taken = parts + rim;
        let on_back = back > 0 && taken + back + BODY_BESIDE_COAT <= MOST_TRIANGLES;
        let taken = taken + if on_back { back } else { 0 };
        Self {
            detail,
            plainer,
            on_back,
            body: MOST_TRIANGLES.saturating_sub(taken),
        }
    }
}

/// How deep the body must be at a place for a part behind it to be hidden
/// there, in canvas units. Nearer to its outline the body is thinner than
/// any part, and a part that leaves the body there has to pass through it.
const HIDES: f64 = 2.5;

/// How far behind the body's front a part must stay where the body hides it.
const BEHIND_FRONT: f64 = 0.6;

/// The ball of an eye of radius `r` about `centre`, `ratio` times as deep as
/// it is wide.
pub(super) fn ball(detail: Detail, centre: [f64; 2], r: f64, ratio: f64) -> Option<Solid> {
    solids::ball(detail, centre, r, ratio)
}

/// Moves the solids of a part drawn behind the body back until none comes
/// out through the front of the body, but not so far that the part leaves
/// the body. Returns how far they moved, 0 or below.
pub(super) fn set_back(cx: &Context, built: &mut [(usize, Rgb, Solid)]) -> f64 {
    let points = built.iter().flat_map(|b| &b.2.mesh.positions);
    let out = points
        .filter_map(|p| {
            let front = cx.body.at([p[0], p[1]]).filter(|z| *z > HIDES)?;
            Some(p[2] - (front - BEHIND_FRONT))
        })
        .fold(0.0, f64::max);
    if out == 0.0 {
        return 0.0;
    }
    move_deep(built, -out);
    let back = contact_shift(cx, built.iter().map(|b| &b.2.mesh)).unwrap_or(0.0);
    move_deep(built, back);
    back - out
}
