//! What version 4 copies from the version 3 creature of the same genome.
//!
//! Version 3 decides some things by the room a part has: a limb whose ball
//! would hang beside the head is left off, a mouth too wide for its head
//! becomes a plain one, a belly patch too flat to read is not drawn. A grown
//! body has other room, so version 4 would decide some of these another way
//! and a creature would gain or lose a part. It takes them from the version
//! 3 creature instead.

use super::ratio;
use crate::creature::Built;
use crate::face_draw::rests_with_brows;
use crate::genes::Ext;
use crate::geom::{bbox_of, P};

/// Where one limb slot ended up, and whether it is drawn.
#[derive(Clone, Copy)]
pub struct SlotPick {
    /// The slot's limb pair is drawn.
    pub drawn: bool,
    /// The direction the limb leaves the head in, and its genes, once the
    /// search for a pose is over.
    pub d: P,
    pub e: Ext,
    pub near: bool,
    /// One of the pair has a quirk of its own.
    pub odd: bool,
    /// How far the limb stands out from the head, in the unit limb lengths
    /// are given in.
    pub shows: f64,
}

/// The decisions of one version 3 creature that version 4 keeps.
pub struct Picks {
    /// The limbs on top are turned outward to make room for a low face.
    pub spread: bool,
    /// The finished head, which version 4 grows from.
    pub head: Vec<P>,
    /// The width over the height of the body's masses.
    pub ratio: f64,
    pub slots: Vec<SlotPick>,
    /// How far the crest stands out from the head (`Body::crest_shows`).
    pub crest_shows: f64,
    pub eye_plan: usize,
    pub mouth_plan: usize,
    pub mouth_fits: bool,
    /// How many eyes the face has.
    pub eyes: usize,
    pub extras_moved: bool,
    pub extras: [bool; 3],
    pub rest_brows: bool,
    pub marking: usize,
    /// The eyes' radius, or a single eye's, in frame units.
    pub eye_size: f64,
    /// The eye line's height on the head, from 0 at its top to 1 at its
    /// base.
    pub eye_line: f64,
    /// How far over the ground its outline ends, in frame units.
    pub hangs: f64,
    /// The hide pattern found no room.
    pub unmarked: bool,
    /// The belly has a patch, and creases across it.
    pub belly: bool,
    pub plated: bool,
    /// Each part's fills, by the part's name: a limb that shows only as a
    /// bump takes the skin's colour, and which limbs do depends on room.
    pub fills: Vec<(String, Vec<&'static str>)>,
    /// How much the creature has already, from 0 for a plain blob to about 6
    /// for one with a coat, a crest and three pairs of limbs.
    pub busy: f64,
}

impl Picks {
    /// What the version 3 creature `c` decided.
    pub fn of(c: &Built) -> Self {
        let f = &c.face;
        let hb = bbox_of(&c.head);
        let limbs = c.b.slots.iter().filter(|s| s.drawn).count();
        let named = |stem: &str| c.parts.iter().any(|p| p.name.starts_with(stem));
        let has = |yes: bool, weight: f64| if yes { weight } else { 0.0 };
        let busy = 0.6 * limbs as f64
            + has(c.coat_kind != 0, 1.0)
            + has(named("crest"), 0.6)
            + has(named("tail"), 0.4)
            + has(named("arm"), 0.4)
            + has(c.surface.kind != 0, 0.4)
            + [0.0, 0.0, 0.4, 0.3, 0.0, 0.6, 0.3][c.b.plan];
        Self {
            spread: c.spread,
            head: c.b.first_head.clone(),
            ratio: ratio(c.b.mass),
            slots: c.b.slots.clone(),
            crest_shows: c.b.crest_shows,
            eye_plan: f.eye_plan,
            mouth_plan: f.mouth_plan,
            mouth_fits: f.p.mouth_fits,
            eyes: f.eyes.len(),
            extras_moved: f.extras_moved,
            extras: f.extras,
            rest_brows: rests_with_brows(c),
            marking: f.marking,
            eye_size: if f.eye_plan == 1 { f.p.big } else { f.p.r },
            eye_line: (f.p.eye_y - hb[1]) / (hb[3] - hb[1]),
            hangs: c.ground_y - c.bbox[3],
            unmarked: c.surface.unmarked,
            belly: !c.surface.belly.is_empty(),
            plated: c.surface.belly.len() > 1,
            fills: c
                .parts
                .iter()
                .map(|p| (p.name.clone(), p.layers.iter().map(|l| l.fill).collect()))
                .collect(),
            busy,
        }
    }
}
