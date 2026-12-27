//! Only the selected animal, kind, and body need their numbers as `f64`.
//! Their views borrow the packed plane tables so the renderer can read each
//! plane in painter order without allocating another copy of the drawings.

pub(crate) use crate::data::drawing::{
    corner, room, tone, Bones, Corner, EarShape, Layer, Mark, Tail,
};
use crate::data::storage::{BodyPlane, EarPlane, Marking, PackedBody, PackedKind, PackedPoint};
pub(crate) use crate::data::storage::{FacePlane, Part};
use crate::geom::Point;
use crate::tone::{Scale, Tone};

pub(crate) struct CentrePlane {
    pub points: &'static [Corner],
    pub tone: Tone,
}

pub(crate) struct Beak {
    pub planes: &'static [FacePlane],
    pub lower: Option<CentrePlane>,
    pub hinge: f64,
}

pub(crate) struct Arms {
    pub arm: &'static [PackedPoint],
    pub hand: &'static [PackedPoint],
    pub lap: &'static [PackedPoint],
    pub lap_hand: &'static [PackedPoint],
}

pub(crate) struct Ears {
    pub at: Point,
    pub width: [f64; 2],
    pub height: [f64; 2],
    pub lean: [f64; 2],
    pub turn: [f64; 2],
    pub swing: f64,
    pub one: Option<usize>,
    pub fold: f64,
    pub shape: EarShape,
    pub planes: Option<&'static [EarPlane]>,
}

pub(crate) struct Crest {
    pub at: Point,
    pub blades: [usize; 2],
    pub spread: [f64; 2],
    pub tilt: f64,
    pub length: [f64; 2],
    pub width: [f64; 2],
    pub scale: Scale,
}

pub(crate) struct Kind {
    pub beak: Option<Beak>,
    pub ears: Option<Ears>,
    pub crest: Option<Crest>,
    pub parts: &'static [Part],
    pub rooms: &'static [u32],
}

pub(crate) struct Animal {
    #[cfg(test)]
    pub name: &'static str,
    pub top: f64,
    pub head: &'static [FacePlane],
    pub nose: Option<CentrePlane>,
    pub bumps: &'static [FacePlane],
    pub eye: [f64; 3],
    pub eye_room: f64,
    pub mouth: Option<[f64; 2]>,
    pub lift: Option<[f64; 2]>,
    pub lid: Option<[Tone; 2]>,
    pub iris: Option<Tone>,
    pub saddle: [Tone; 2],
    pub disc: bool,
    pub plain: bool,
    pub mark_y: Option<f64>,
    pub sleep: f64,
    pub marks: &'static [Mark],
    pub bones: Bones,
    pub parts: &'static [Part],
    pub kinds: &'static [PackedKind],
    pub markings: &'static [Marking],
    pub bodies: &'static [PackedBody],
    pub head_rooms: &'static [u32],
}

pub(crate) struct Body {
    pub planes: &'static [BodyPlane],
    pub tail: Option<Tail>,
    pub width: f64,
    pub head_size: f64,
    pub chin: f64,
    pub dx: f64,
    pub tilt: f64,
    pub dip: [f64; 7],
    pub arm_tones: [Tone; 2],
    pub hand_tones: [Tone; 2],
    pub desk_hand: Option<[Tone; 2]>,
    pub arms: Arms,
    pub wings: bool,
    pub keep_front: bool,
    pub rooms: &'static [u32],
}
