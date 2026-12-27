use avatar_svg::Mood;

use crate::{
    geom::Point,
    tabs::Tabs,
    tone::{Scale, Tone},
};

pub(crate) const fn tone(scale: Scale, step: f64) -> Tone {
    Tone { scale, step }
}

// Hundredths preserve the drawing coordinates without storing two f64 values per corner.
pub(crate) type Corner = [i16; 3];

pub(crate) fn corner([x, y, id]: Corner) -> (f64, f64, i16) {
    (f64::from(x) / 100.0, f64::from(y) / 100.0, id)
}

pub(crate) fn room(rooms: &[u32], id: usize) -> f64 {
    f64::from(rooms[id]) / 10_000.0
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mark {
    None,
    Blaze,
    Patch,
    Cheeks,
    Crown,
    Stripes,
    Half,
    Tips,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Layer {
    Behind,
    Back,
    Mid,
    Front,
    Over,
    Body,
}

pub(crate) struct FacePlane {
    pub points: &'static [Corner],
    pub tones: [Tone; 2],
    pub fold: bool,
    pub split: bool,
    pub tabs: Tabs,
}

pub(crate) struct CentrePlane {
    pub points: &'static [Corner],
    pub tone: Tone,
}

pub(crate) struct Beak {
    pub planes: &'static [FacePlane],
    pub lower: Option<CentrePlane>,
    pub hinge: f64,
}

pub(crate) struct Part {
    pub layer: Layer,
    pub group: usize,
    pub size: [f64; 2],
    pub turn: f64,
    pub swing: f64,
    pub root: Point,
    pub mirror: bool,
    pub flip: bool,
    pub short: bool,
    pub points: &'static [Corner],
    pub tones: [Tone; 2],
    pub tabs: Tabs,
}

pub(crate) struct Marking {
    pub points: &'static [Corner],
    pub tones: [Tone; 2],
    pub mirror: bool,
    pub lid: bool,
    pub room: f64,
}

pub(crate) struct BodyPlane {
    pub layer: Layer,
    pub front: u8,
    pub only: Option<&'static [Mood]>,
    pub except: &'static [Mood],
    pub mirror: bool,
    pub flip: bool,
    pub tail: bool,
    pub pale: bool,
    pub chest: bool,
    pub paw: bool,
    pub flank: bool,
    pub split: bool,
    pub points: &'static [Corner],
    pub tones: [Tone; 2],
    pub tabs: Tabs,
}

impl BodyPlane {
    pub const DEFAULT: Self = Self {
        layer: Layer::Body,
        front: 0,
        only: None,
        except: &[],
        mirror: true,
        flip: false,
        tail: false,
        pale: false,
        chest: false,
        paw: false,
        flank: false,
        split: false,
        points: &[],
        tones: [tone(Scale::Fur, 1.0); 2],
        tabs: Tabs::NONE,
    };
}

pub(crate) struct Tail {
    pub side: usize,
    pub root: Point,
}

pub(crate) struct Arms {
    pub arm: &'static [Point],
    pub hand: &'static [Point],
    pub lap: &'static [Point],
    pub lap_hand: &'static [Point],
}

pub(crate) struct EarPlane {
    pub points: &'static [Point],
    pub tones: [Tone; 2],
    pub inner: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum EarShape {
    Point,
    Round,
    Leaf,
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
    pub weight: f64,
    pub beak: Option<Beak>,
    pub ears: Option<Ears>,
    pub crest: Option<Crest>,
    pub parts: &'static [Part],
    pub rooms: &'static [u32],
}

pub(crate) struct Bones {
    pub width: f64,
    pub height: f64,
    pub taper: f64,
    pub bulge: f64,
    pub body: f64,
    pub muzzle: f64,
}

pub(crate) struct Animal {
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
    pub kinds: &'static [Kind],
    pub markings: &'static [Marking],
    pub bodies: &'static [Body],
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
