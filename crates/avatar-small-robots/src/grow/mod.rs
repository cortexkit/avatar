//! Version 4: the robot version 3 builds, grown from more of its genome.
//!
//! Version 3 picks each part from a list and draws it the same way every
//! time, so its robots repeat. Version 4 keeps every pick version 3 makes,
//! and every colour, and grows the shape of each part from genes of its
//! own ([`genes`] says where they are). Three kinds of gene do it:
//!
//! - **Fine genes** move every amount version 3 reads from a few bits by up
//!   to half of its step, so amounts no longer come in steps
//!   ([`crate::kit::Reader::grown`]).
//! - **Grown curves** give an outline knots of its own ([`outline`]).
//! - **Kinds as places on a scale**: where a list holds things that differ
//!   only in proportion, each kind is a set of numbers that genes move.
//!
//! A pick of version 3 that depends on the room a part has as well as on
//! its genes (a screen too narrow for its head becomes two lenses, a pipe
//! with no free corner is left off) is taken from the version 3 robot of
//! the same genome ([`Picks`]), so that growing a part never changes what
//! the robot has.

pub(crate) mod face;
pub(crate) mod fittings;
pub(crate) mod genes;
pub(crate) mod limbs;
pub(crate) mod outline;
pub(crate) mod panels;
pub(crate) mod running;
pub(crate) mod shapes;
pub(crate) mod stand;
#[cfg(test)]
mod tests;

use crate::face::{build_face, BrowKind, MouthKind, Tech};
use crate::hull::Hull;
use crate::kit::Reader;
use crate::marks::{face_extent, Decor};
use crate::robot::Robot;
use outline::{grow, Guard, Lopsided, Outline, Posture};

/// The picks of a version 3 robot that version 4 keeps although they
/// depend on room, and the size of its face, which version 4 keeps too.
#[derive(Clone, Debug)]
pub(crate) struct Picks {
    pub(crate) tech: Tech,
    pub(crate) mouth: MouthKind,
    pub(crate) brow_kind: BrowKind,
    pub(crate) brow_room: bool,
    pub(crate) cheeks: bool,
    pub(crate) tear: bool,
    /// The face's size: its eyes' radius before the size gene, or a
    /// screen's half-width and half-height.
    pub(crate) fit: [f64; 2],
    /// The heights the face reaches, as shares of the head's height from
    /// its base up.
    pub(crate) band: [f64; 2],
    pub(crate) back: &'static str,
    /// The side of the head a pipe stands on.
    pub(crate) pipe_side: f64,
    pub(crate) chest: &'static str,
    pub(crate) decor: Decor,
    /// How many wheels a track runs round.
    pub(crate) wheels: Option<u32>,
}

impl Picks {
    /// What the version 3 robot `c` picked.
    pub(crate) fn of(c: &Robot) -> Self {
        let f = &c.f;
        let ext = face_extent(f);
        let h = c.head.h;
        Self {
            tech: f.tech,
            mouth: f.mouth.kind,
            brow_kind: f.brow_kind,
            brow_room: f.brow_room,
            cheeks: f.cheeks.is_some(),
            tear: f.has_tear(),
            fit: f.fit,
            band: [-ext.bot / h, -ext.top / h],
            back: c.back,
            pipe_side: c.pipe.as_ref().map_or(0.0, |p| p.sd),
            chest: c.chest.kind,
            decor: c.decor.clone(),
            wheels: c.gear.wheels(),
        }
    }
}

/// How much smaller than version 3's a grown face may come out before the
/// head is grown again with room kept for it.
const FACE_SLACK: f64 = 0.97;

/// Grows a head of `kind`, `size` being its half-width, height and the two
/// shape genes version 3 reads, from its outline genes `o`, lopsided as
/// `lop` says.
///
/// The head must still hold a face as large as version 3's: where a grown
/// outline leaves less room, the outline is pulled out rather than the eyes
/// shrunk. It is grown freely first; if the face then comes out smaller,
/// again with the band the face takes kept from moving in; and if it is
/// still smaller, once more at version 3's height for its width.
#[allow(clippy::too_many_arguments)]
pub(crate) fn grow_head(
    r: &Reader,
    kind: &'static str,
    tech: Tech,
    scale: f64,
    size: [f64; 4],
    o: &Outline,
    lop: Option<&Lopsided>,
    picks: &Picks,
) -> Hull {
    let [w, h, a, b] = size;
    let posture = match lop {
        Some(l) => Posture::Head(l),
        None => Posture::Upright,
    };
    let tall = o.tall(&outline::HEAD).sqrt();
    let guard = Guard {
        band: [picks.band[0] - 0.04, picks.band[1] + 0.04],
    };
    let tries = [
        (w, h, None),
        (w, h, Some(guard)),
        (w * tall, h / tall, Some(guard)),
    ];
    let mut last = None;
    for (w, h, g) in tries {
        let hull = grow(kind, w, h, a, b, o, &outline::HEAD, g, posture);
        let f = build_face(r, &hull, tech, scale, Some(picks));
        if f.fit[0] >= picks.fit[0] * FACE_SLACK && f.fit[1] >= picks.fit[1] * FACE_SLACK {
            return hull;
        }
        last = Some(hull);
    }
    last.expect("a head is grown at least once")
}
