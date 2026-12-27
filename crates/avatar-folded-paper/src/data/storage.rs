//! The runtime table contains offsets, not references. The family files use
//! the drawing types so that editing an animal does not require counting offsets.

use std::marker::PhantomData;

use avatar_svg::Mood;

use crate::animal::{
    Animal, Arms, Beak, Body, Bones, CentrePlane, Corner, Crest, EarShape, Ears, Kind, Layer, Mark,
    Tail,
};
use crate::geom::Point;
use crate::tabs::Tabs;
use crate::tone::{Scale, Tone};

use super::drawing as draw;

#[derive(Clone, Copy)]
pub(crate) struct Span<T> {
    start: u16,
    len: u16,
    value: PhantomData<T>,
}

impl<T> Span<T> {
    const fn new(start: usize, len: usize) -> Self {
        assert!(start <= u16::MAX as usize && len <= u16::MAX as usize);
        Self {
            start: start as u16,
            len: len as u16,
            value: PhantomData,
        }
    }
}

impl<T: Stored> Span<T> {
    pub(crate) fn slice(self) -> &'static [T] {
        let start = usize::from(self.start);
        &T::pool()[start..start + usize::from(self.len)]
    }
}

pub(crate) trait Stored: Copy + 'static {
    fn pool() -> &'static [Self];
}

struct Buffer<T: Copy, const CAP: usize> {
    values: [T; CAP],
    len: usize,
}

// Shared limb outlines, corner lists and corner rooms recur across drawings.
// Intern full spans during compilation; only their packed offsets are shipped.
macro_rules! interns {
    ($($name:ident, $pool:ident, $index:ident, $item:ty, $key:ident);+ $(;)?) => {
        $(const fn $name(&mut self, new: Span<$item>) -> Span<$item> {
            if new.len == 0 {
                return Span::new(0, 0);
            }
            let start = new.start as usize;
            let len = new.len as usize;
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            let mut i = 0;
            while i < len {
                hash = (hash ^ $key(self.$pool.values[start + i])).wrapping_mul(0x0100_0000_01b3);
                i += 1;
            }
            let mut slot = (hash ^ (hash >> 32)) as usize % self.$index.len();
            let mut tried = 0;
            while tried < self.$index.len() {
                let old = self.$index[slot];
                if old.len == 0 {
                    self.$index[slot] = new;
                    return new;
                }
                if old.len == new.len {
                    let mut i = 0;
                    while i < len &&
                        $key(self.$pool.values[old.start as usize + i]) == $key(self.$pool.values[start + i]) {
                        i += 1;
                    }
                    if i == len {
                        self.$pool.len = start;
                        return old;
                    }
                }
                slot = (slot + 1) % self.$index.len();
                tried += 1;
            }
            panic!("drawing span index is full");
        })+
    };
}

const fn corner_key([x, y, id]: Corner) -> u64 {
    (x as u16 as u64) << 32 | (y as u16 as u64) << 16 | id as u16 as u64
}

const fn point_key(PackedPoint([x, y]): PackedPoint) -> u64 {
    (x.0 as u16 as u64) << 16 | y.0 as u16 as u64
}

const fn room_key(room: u32) -> u64 {
    room as u64
}

impl<T: Copy, const CAP: usize> Buffer<T, CAP> {
    const fn new(fill: T) -> Self {
        Self {
            values: [fill; CAP],
            len: 0,
        }
    }

    const fn put(&mut self, value: T) {
        self.values[self.len] = value;
        self.len += 1;
    }

    const fn append(&mut self, values: &[T]) -> Span<T> {
        let span = Span::new(self.len, values.len());
        let mut i = 0;
        while i < values.len() {
            self.put(values[i]);
            i += 1;
        }
        span
    }

    const fn trim<const N: usize>(&self) -> [T; N] {
        assert!(N == self.len);
        let mut out = [self.values[0]; N];
        let mut i = 0;
        while i < N {
            out[i] = self.values[i];
            i += 1;
        }
        out
    }
}

// Ordinary values use signed hundredths. The low range indexes the few values
// which do not round-trip on that grid. Compare bits, including signed zero.
#[derive(Clone, Copy)]
struct Scalar(i16);

impl Scalar {
    const ZERO: Self = Self(0);
    const FIRST_GRID: i16 = -32_512;

    fn get(self) -> f64 {
        if self.0 < Self::FIRST_GRID {
            SCALARS[(i32::from(self.0) - i32::from(i16::MIN)) as usize]
        } else {
            f64::from(self.0) / 100.0
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PackedPoint([Scalar; 2]);

impl PackedPoint {
    const ZERO: Self = Self([Scalar::ZERO; 2]);

    pub(crate) fn get(self) -> Point {
        self.0.map(Scalar::get)
    }
}

#[derive(Clone, Copy)]
struct PackedTone(u16);

impl PackedTone {
    const FUR: Self = Self(0);

    const fn new(tone: Tone) -> Self {
        let step = (tone.step * 100.0 + 0.5) as u16;
        assert!(step < 512 && (step as f64 / 100.0).to_bits() == tone.step.to_bits());
        Self((tone.scale as u16) << 9 | step)
    }

    fn get(self) -> Tone {
        let scale = [
            Scale::Fur,
            Scale::Mark,
            Scale::Pale,
            Scale::Beak,
            Scale::Ink,
            Scale::Light,
            Scale::Blush,
        ];
        Tone {
            scale: scale[usize::from(self.0 >> 9)],
            step: f64::from(self.0 & 511) / 100.0,
        }
    }
}

const fn tones(value: [Tone; 2]) -> [PackedTone; 2] {
    [PackedTone::new(value[0]), PackedTone::new(value[1])]
}

#[derive(Clone, Copy)]
struct PackedTabs(u16, u16);

impl PackedTabs {
    const NONE: Self = Self(0, 0);

    const fn new(value: Tabs) -> Self {
        assert!(value.later <= u16::MAX as u32 && value.middle <= u16::MAX as u32);
        Self(value.later as u16, value.middle as u16)
    }

    fn get(self) -> Tabs {
        Tabs {
            later: self.0.into(),
            middle: self.1.into(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FacePlane {
    corners: Span<Corner>,
    colours: [PackedTone; 2],
    tabs: PackedTabs,
    flags: u8,
}

impl FacePlane {
    const EMPTY: Self = Self {
        corners: Span::new(0, 0),
        colours: [PackedTone::FUR; 2],
        tabs: PackedTabs::NONE,
        flags: 0,
    };

    pub(crate) fn points(self) -> &'static [Corner] {
        self.corners.slice()
    }
    pub(crate) fn tones(self) -> [Tone; 2] {
        self.colours.map(PackedTone::get)
    }
    pub(crate) fn tabs(self) -> Tabs {
        self.tabs.get()
    }
    pub(crate) fn fold(self) -> bool {
        self.flags & 1 != 0
    }
    pub(crate) fn split(self) -> bool {
        self.flags & 2 != 0
    }
}

#[derive(Clone, Copy)]
struct PackedCentre {
    corners: Span<Corner>,
    colour: PackedTone,
}

impl PackedCentre {
    fn get(self) -> CentrePlane {
        CentrePlane {
            points: self.corners.slice(),
            tone: self.colour.get(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Part {
    corners: Span<Corner>,
    colours: [PackedTone; 2],
    size: [Scalar; 2],
    root: PackedPoint,
    turn: Scalar,
    swing: Scalar,
    tabs: PackedTabs,
    pub layer: Layer,
    group: u8,
    flags: u8,
}

impl Part {
    const EMPTY: Self = Self {
        corners: Span::new(0, 0),
        colours: [PackedTone::FUR; 2],
        size: [Scalar::ZERO; 2],
        root: PackedPoint::ZERO,
        turn: Scalar::ZERO,
        swing: Scalar::ZERO,
        tabs: PackedTabs::NONE,
        layer: Layer::Mid,
        group: 0,
        flags: 0,
    };

    pub(crate) fn points(self) -> &'static [Corner] {
        self.corners.slice()
    }
    pub(crate) fn tones(self) -> [Tone; 2] {
        self.colours.map(PackedTone::get)
    }
    pub(crate) fn tabs(self) -> Tabs {
        self.tabs.get()
    }
    pub(crate) fn size(self) -> [f64; 2] {
        self.size.map(Scalar::get)
    }
    pub(crate) fn root(self) -> Point {
        self.root.get()
    }
    pub(crate) fn turn(self) -> f64 {
        self.turn.get()
    }
    pub(crate) fn swing(self) -> f64 {
        self.swing.get()
    }
    pub(crate) fn group(self) -> usize {
        self.group.into()
    }
    pub(crate) fn mirror(self) -> bool {
        self.flags & 1 != 0
    }
    pub(crate) fn flip(self) -> bool {
        self.flags & 2 != 0
    }
    pub(crate) fn short(self) -> bool {
        self.flags & 4 != 0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Marking {
    corners: Span<Corner>,
    colours: [PackedTone; 2],
    room: Scalar,
    flags: u8,
}

impl Marking {
    const EMPTY: Self = Self {
        corners: Span::new(0, 0),
        colours: [PackedTone::FUR; 2],
        room: Scalar::ZERO,
        flags: 0,
    };

    pub(crate) fn points(self) -> &'static [Corner] {
        self.corners.slice()
    }
    pub(crate) fn tones(self) -> [Tone; 2] {
        self.colours.map(PackedTone::get)
    }
    pub(crate) fn room(self) -> f64 {
        self.room.get()
    }
    pub(crate) fn mirror(self) -> bool {
        self.flags & 1 != 0
    }
    pub(crate) fn lid(self) -> bool {
        self.flags & 2 != 0
    }
}

const fn mood_bit(mood: Mood) -> u8 {
    1 << match mood {
        Mood::Neutral => 0,
        Mood::Working => 1,
        Mood::Waiting => 2,
        Mood::Blocked => 3,
        Mood::Sleepy => 4,
        Mood::Happy => 5,
        Mood::Sad => 6,
    }
}

const fn mood_mask(moods: &[Mood]) -> u8 {
    let mut bits = 0;
    let mut n = 0;
    while n < moods.len() {
        bits |= mood_bit(moods[n]);
        n += 1;
    }
    bits
}

#[derive(Clone, Copy)]
pub(crate) struct BodyPlane {
    corners: Span<Corner>,
    colours: [PackedTone; 2],
    tabs: PackedTabs,
    pub layer: Layer,
    pub front: u8,
    moods: u8,
    flags: u8,
}

impl BodyPlane {
    const EMPTY: Self = Self {
        corners: Span::new(0, 0),
        colours: [PackedTone::FUR; 2],
        tabs: PackedTabs::NONE,
        layer: Layer::Body,
        front: 0,
        moods: 0,
        flags: 0,
    };

    pub(crate) fn points(self) -> &'static [Corner] {
        self.corners.slice()
    }
    pub(crate) fn tones(self) -> [Tone; 2] {
        self.colours.map(PackedTone::get)
    }
    pub(crate) fn tabs(self) -> Tabs {
        self.tabs.get()
    }
    pub(crate) fn in_mood(self, mood: Mood) -> bool {
        self.moods & mood_bit(mood) != 0
    }
    pub(crate) fn mirror(self) -> bool {
        self.flags & 1 != 0
    }
    pub(crate) fn flip(self) -> bool {
        self.flags & 2 != 0
    }
    pub(crate) fn tail(self) -> bool {
        self.flags & 4 != 0
    }
    pub(crate) fn pale(self) -> bool {
        self.flags & 8 != 0
    }
    pub(crate) fn chest(self) -> bool {
        self.flags & 16 != 0
    }
    pub(crate) fn paw(self) -> bool {
        self.flags & 32 != 0
    }
    pub(crate) fn flank(self) -> bool {
        self.flags & 64 != 0
    }
    pub(crate) fn split(self) -> bool {
        self.flags & 128 != 0
    }
}

#[derive(Clone, Copy)]
pub(crate) struct EarPlane {
    points: Span<PackedPoint>,
    colours: [PackedTone; 2],
    pub inner: bool,
}

impl EarPlane {
    const EMPTY: Self = Self {
        points: Span::new(0, 0),
        colours: [PackedTone::FUR; 2],
        inner: false,
    };
    pub(crate) fn points(self) -> impl Iterator<Item = Point> {
        self.points.slice().iter().map(|p| p.get())
    }
    pub(crate) fn tones(self) -> [Tone; 2] {
        self.colours.map(PackedTone::get)
    }
}

#[derive(Clone, Copy)]
struct PackedBeak {
    faces: Span<FacePlane>,
    lower: Option<PackedCentre>,
    hinge: Scalar,
}

impl PackedBeak {
    fn get(self) -> Beak {
        Beak {
            planes: self.faces.slice(),
            lower: self.lower.map(PackedCentre::get),
            hinge: self.hinge.get(),
        }
    }
}

#[derive(Clone, Copy)]
struct PackedEars {
    at: PackedPoint,
    width: [Scalar; 2],
    height: [Scalar; 2],
    lean: [Scalar; 2],
    turn: [Scalar; 2],
    swing: Scalar,
    one: Option<u8>,
    fold: Scalar,
    shape: EarShape,
    planes: Option<Span<EarPlane>>,
}

impl PackedEars {
    fn get(self) -> Ears {
        Ears {
            at: self.at.get(),
            width: self.width.map(Scalar::get),
            height: self.height.map(Scalar::get),
            lean: self.lean.map(Scalar::get),
            turn: self.turn.map(Scalar::get),
            swing: self.swing.get(),
            one: self.one.map(usize::from),
            fold: self.fold.get(),
            shape: self.shape,
            planes: self.planes.map(Span::slice),
        }
    }
}

#[derive(Clone, Copy)]
struct PackedCrest {
    at: PackedPoint,
    blades: [u8; 2],
    spread: [Scalar; 2],
    tilt: Scalar,
    length: [Scalar; 2],
    width: [Scalar; 2],
    scale: Scale,
}

impl PackedCrest {
    fn get(self) -> Crest {
        Crest {
            at: self.at.get(),
            blades: self.blades.map(usize::from),
            spread: self.spread.map(Scalar::get),
            tilt: self.tilt.get(),
            length: self.length.map(Scalar::get),
            width: self.width.map(Scalar::get),
            scale: self.scale,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PackedKind {
    weight: Scalar,
    beak: Option<PackedBeak>,
    ears: Option<PackedEars>,
    crest: Option<PackedCrest>,
    parts: Span<Part>,
    rooms: Span<u32>,
}

impl PackedKind {
    const EMPTY: Self = Self {
        weight: Scalar::ZERO,
        beak: None,
        ears: None,
        crest: None,
        parts: Span::new(0, 0),
        rooms: Span::new(0, 0),
    };

    pub(crate) fn weight(self) -> f64 {
        self.weight.get()
    }

    pub(crate) fn get(self) -> Kind {
        Kind {
            beak: self.beak.map(PackedBeak::get),
            ears: self.ears.map(PackedEars::get),
            crest: self.crest.map(PackedCrest::get),
            parts: self.parts.slice(),
            rooms: self.rooms.slice(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PackedBody {
    planes: Span<BodyPlane>,
    tail: Option<(u8, PackedPoint)>,
    width: Scalar,
    head_size: Scalar,
    chin: Scalar,
    dx: Scalar,
    tilt: Scalar,
    dip: [Scalar; 7],
    arm_tones: [PackedTone; 2],
    hand_tones: [PackedTone; 2],
    desk_hand: Option<[PackedTone; 2]>,
    arms: [Span<PackedPoint>; 4],
    flags: u8,
    rooms: Span<u32>,
}

impl PackedBody {
    const EMPTY: Self = Self {
        planes: Span::new(0, 0),
        tail: None,
        width: Scalar::ZERO,
        head_size: Scalar::ZERO,
        chin: Scalar::ZERO,
        dx: Scalar::ZERO,
        tilt: Scalar::ZERO,
        dip: [Scalar::ZERO; 7],
        arm_tones: [PackedTone::FUR; 2],
        hand_tones: [PackedTone::FUR; 2],
        desk_hand: None,
        arms: [Span::new(0, 0); 4],
        flags: 0,
        rooms: Span::new(0, 0),
    };

    pub(crate) fn get(self) -> Body {
        let [arm, hand, lap, lap_hand] = self.arms.map(Span::slice);
        Body {
            planes: self.planes.slice(),
            tail: self.tail.map(|(side, root)| Tail {
                side: side.into(),
                root: root.get(),
            }),
            width: self.width.get(),
            head_size: self.head_size.get(),
            chin: self.chin.get(),
            dx: self.dx.get(),
            tilt: self.tilt.get(),
            dip: self.dip.map(Scalar::get),
            arm_tones: self.arm_tones.map(PackedTone::get),
            hand_tones: self.hand_tones.map(PackedTone::get),
            desk_hand: self.desk_hand.map(|t| t.map(PackedTone::get)),
            arms: Arms {
                arm,
                hand,
                lap,
                lap_hand,
            },
            wings: self.flags & 1 != 0,
            keep_front: self.flags & 2 != 0,
            rooms: self.rooms.slice(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PackedAnimal {
    #[cfg(test)]
    pub name: &'static str,
    head: Span<FacePlane>,
    bumps: Span<FacePlane>,
    nose: Option<PackedCentre>,
    marks: Span<Mark>,
    parts: Span<Part>,
    kinds: Span<PackedKind>,
    markings: Span<Marking>,
    bodies: Span<PackedBody>,
    head_rooms: Span<u32>,
    top: Scalar,
    eye: [Scalar; 3],
    eye_room: Scalar,
    mouth: Option<[Scalar; 2]>,
    lift: Option<[Scalar; 2]>,
    lid: Option<[PackedTone; 2]>,
    iris: Option<PackedTone>,
    saddle: [PackedTone; 2],
    flags: u8,
    mark_y: Option<Scalar>,
    sleep: Scalar,
    bones: [Scalar; 6],
}

impl PackedAnimal {
    const EMPTY: Self = Self {
        #[cfg(test)]
        name: "",
        head: Span::new(0, 0),
        bumps: Span::new(0, 0),
        nose: None,
        marks: Span::new(0, 0),
        parts: Span::new(0, 0),
        kinds: Span::new(0, 0),
        markings: Span::new(0, 0),
        bodies: Span::new(0, 0),
        head_rooms: Span::new(0, 0),
        top: Scalar::ZERO,
        eye: [Scalar::ZERO; 3],
        eye_room: Scalar::ZERO,
        mouth: None,
        lift: None,
        lid: None,
        iris: None,
        saddle: [PackedTone::FUR; 2],
        flags: 0,
        mark_y: None,
        sleep: Scalar::ZERO,
        bones: [Scalar::ZERO; 6],
    };

    pub(crate) fn get(self) -> Animal {
        let [width, height, taper, bulge, body, muzzle] = self.bones.map(Scalar::get);
        Animal {
            #[cfg(test)]
            name: self.name,
            head: self.head.slice(),
            bumps: self.bumps.slice(),
            nose: self.nose.map(PackedCentre::get),
            marks: self.marks.slice(),
            parts: self.parts.slice(),
            kinds: self.kinds.slice(),
            markings: self.markings.slice(),
            bodies: self.bodies.slice(),
            head_rooms: self.head_rooms.slice(),
            top: self.top.get(),
            eye: self.eye.map(Scalar::get),
            eye_room: self.eye_room.get(),
            mouth: self.mouth.map(|v| v.map(Scalar::get)),
            lift: self.lift.map(|v| v.map(Scalar::get)),
            lid: self.lid.map(|v| v.map(PackedTone::get)),
            iris: self.iris.map(PackedTone::get),
            saddle: self.saddle.map(PackedTone::get),
            disc: self.flags & 1 != 0,
            plain: self.flags & 2 != 0,
            mark_y: self.mark_y.map(Scalar::get),
            sleep: self.sleep.get(),
            bones: Bones {
                width,
                height,
                taper,
                bulge,
                body,
                muzzle,
            },
        }
    }
}

struct Build {
    corners: Buffer<Corner, 32_768>,
    points: Buffer<PackedPoint, 8_192>,
    rooms: Buffer<u32, 16_384>,
    corner_spans: [Span<Corner>; 4_096],
    point_spans: [Span<PackedPoint>; 2_048],
    room_spans: [Span<u32>; 1_024],
    marks: Buffer<Mark, 1_024>,
    scalars: Buffer<f64, 256>,
    faces: Buffer<FacePlane, 4_096>,
    parts: Buffer<Part, 1_024>,
    markings: Buffer<Marking, 1_024>,
    planes: Buffer<BodyPlane, 8_192>,
    ears: Buffer<EarPlane, 2_048>,
    kinds: Buffer<PackedKind, 1_024>,
    bodies: Buffer<PackedBody, 1_024>,
    animals: Buffer<PackedAnimal, 64>,
}

// A parent appends its own list to one pool. Its children go to different
// pools, so the parent list stays contiguous.
macro_rules! lists {
    ($($name:ident, $pool:ident, $source:ty, $stored:ty, $item:ident);+ $(;)?) => {
        $(const fn $name(&mut self, values: &[$source]) -> Span<$stored> {
            let span = Span::new(self.$pool.len, values.len());
            let mut i = 0;
            while i < values.len() {
                let value = self.$item(&values[i]);
                self.$pool.put(value);
                i += 1;
            }
            span
        })+
    };
}

const fn bits<const N: usize>(values: [bool; N]) -> u8 {
    assert!(N <= 8);
    let mut value = 0;
    let mut i = 0;
    while i < N {
        value |= (values[i] as u8) << i;
        i += 1;
    }
    value
}

const fn small(n: usize) -> u8 {
    assert!(n <= u8::MAX as usize);
    n as u8
}

macro_rules! map {
    ($value:expr, $item:ident => $result:expr) => {
        match $value {
            Some($item) => Some($result),
            None => None,
        }
    };
}

impl Build {
    const fn new() -> Self {
        Self {
            corners: Buffer::new([0; 3]),
            points: Buffer::new(PackedPoint::ZERO),
            rooms: Buffer::new(0),
            corner_spans: [Span::new(0, 0); 4_096],
            point_spans: [Span::new(0, 0); 2_048],
            room_spans: [Span::new(0, 0); 1_024],
            marks: Buffer::new(Mark::None),
            scalars: Buffer::new(0.0),
            faces: Buffer::new(FacePlane::EMPTY),
            parts: Buffer::new(Part::EMPTY),
            markings: Buffer::new(Marking::EMPTY),
            planes: Buffer::new(BodyPlane::EMPTY),
            ears: Buffer::new(EarPlane::EMPTY),
            kinds: Buffer::new(PackedKind::EMPTY),
            bodies: Buffer::new(PackedBody::EMPTY),
            animals: Buffer::new(PackedAnimal::EMPTY),
        }
    }

    const fn scalar(&mut self, value: f64) -> Scalar {
        let scaled = value * 100.0;
        let integer = (scaled + if scaled < 0.0 { -0.5 } else { 0.5 }) as i16;
        if integer >= Scalar::FIRST_GRID && (integer as f64 / 100.0).to_bits() == value.to_bits() {
            return Scalar(integer);
        }
        let mut i = 0;
        while i < self.scalars.len && self.scalars.values[i].to_bits() != value.to_bits() {
            i += 1;
        }
        if i == self.scalars.len {
            self.scalars.put(value);
        }
        Scalar((i16::MIN as i32 + i as i32) as i16)
    }

    const fn numbers<const N: usize>(&mut self, values: [f64; N]) -> [Scalar; N] {
        let mut out = [Scalar::ZERO; N];
        let mut i = 0;
        while i < N {
            out[i] = self.scalar(values[i]);
            i += 1;
        }
        out
    }

    const fn point(&mut self, p: &Point) -> PackedPoint {
        PackedPoint(self.numbers(*p))
    }

    interns! {
        intern_corners, corners, corner_spans, Corner, corner_key;
        intern_points, points, point_spans, PackedPoint, point_key;
        intern_rooms, rooms, room_spans, u32, room_key;
    }

    const fn corners(&mut self, values: &[Corner]) -> Span<Corner> {
        let span = self.corners.append(values);
        self.intern_corners(span)
    }

    const fn rooms(&mut self, values: &[u32]) -> Span<u32> {
        let span = self.rooms.append(values);
        self.intern_rooms(span)
    }

    const fn points(&mut self, values: &[Point]) -> Span<PackedPoint> {
        let span = Span::new(self.points.len, values.len());
        let mut i = 0;
        while i < values.len() {
            let point = self.point(&values[i]);
            self.points.put(point);
            i += 1;
        }
        self.intern_points(span)
    }

    const fn face(&mut self, plane: &draw::FacePlane) -> FacePlane {
        FacePlane {
            corners: self.corners(plane.points),
            colours: tones(plane.tones),
            tabs: PackedTabs::new(plane.tabs),
            flags: bits([plane.fold, plane.split]),
        }
    }

    const fn centre(&mut self, plane: &draw::CentrePlane) -> PackedCentre {
        PackedCentre {
            corners: self.corners(plane.points),
            colour: PackedTone::new(plane.tone),
        }
    }

    const fn beak(&mut self, b: &draw::Beak) -> PackedBeak {
        PackedBeak {
            faces: self.faces(b.planes),
            lower: map!(&b.lower, p => self.centre(p)),
            hinge: self.scalar(b.hinge),
        }
    }

    const fn part(&mut self, p: &draw::Part) -> Part {
        Part {
            corners: self.corners(p.points),
            colours: tones(p.tones),
            size: self.numbers(p.size),
            root: self.point(&p.root),
            turn: self.scalar(p.turn),
            swing: self.scalar(p.swing),
            tabs: PackedTabs::new(p.tabs),
            layer: p.layer,
            group: small(p.group),
            flags: bits([p.mirror, p.flip, p.short]),
        }
    }

    const fn marking(&mut self, p: &draw::Marking) -> Marking {
        Marking {
            corners: self.corners(p.points),
            colours: tones(p.tones),
            room: self.scalar(p.room),
            flags: bits([p.mirror, p.lid]),
        }
    }

    const fn body_plane(&mut self, p: &draw::BodyPlane) -> BodyPlane {
        let allowed = match p.only {
            Some(moods) => mood_mask(moods),
            None => 0x7f,
        };
        BodyPlane {
            corners: self.corners(p.points),
            colours: tones(p.tones),
            tabs: PackedTabs::new(p.tabs),
            layer: p.layer,
            front: p.front,
            moods: allowed & !mood_mask(p.except),
            flags: bits([
                p.mirror, p.flip, p.tail, p.pale, p.chest, p.paw, p.flank, p.split,
            ]),
        }
    }

    const fn ear_plane(&mut self, p: &draw::EarPlane) -> EarPlane {
        EarPlane {
            points: self.points(p.points),
            colours: tones(p.tones),
            inner: p.inner,
        }
    }

    const fn ear(&mut self, e: &draw::Ears) -> PackedEars {
        PackedEars {
            at: self.point(&e.at),
            width: self.numbers(e.width),
            height: self.numbers(e.height),
            lean: self.numbers(e.lean),
            turn: self.numbers(e.turn),
            swing: self.scalar(e.swing),
            one: map!(e.one, i => small(i)),
            fold: self.scalar(e.fold),
            shape: e.shape,
            planes: map!(e.planes, p => self.ears(p)),
        }
    }

    const fn crest(&mut self, c: &draw::Crest) -> PackedCrest {
        PackedCrest {
            at: self.point(&c.at),
            blades: [small(c.blades[0]), small(c.blades[1])],
            spread: self.numbers(c.spread),
            tilt: self.scalar(c.tilt),
            length: self.numbers(c.length),
            width: self.numbers(c.width),
            scale: c.scale,
        }
    }

    const fn kind(&mut self, k: &draw::Kind) -> PackedKind {
        PackedKind {
            weight: self.scalar(k.weight),
            beak: map!(&k.beak, b => self.beak(b)),
            ears: map!(&k.ears, e => self.ear(e)),
            crest: map!(&k.crest, c => self.crest(c)),
            parts: self.parts(k.parts),
            rooms: self.rooms(k.rooms),
        }
    }

    const fn body(&mut self, b: &draw::Body) -> PackedBody {
        PackedBody {
            planes: self.planes(b.planes),
            tail: map!(&b.tail, t => (small(t.side), self.point(&t.root))),
            width: self.scalar(b.width),
            head_size: self.scalar(b.head_size),
            chin: self.scalar(b.chin),
            dx: self.scalar(b.dx),
            tilt: self.scalar(b.tilt),
            dip: self.numbers(b.dip),
            arm_tones: tones(b.arm_tones),
            hand_tones: tones(b.hand_tones),
            desk_hand: map!(b.desk_hand, t => tones(t)),
            arms: [
                self.points(b.arms.arm),
                self.points(b.arms.hand),
                self.points(b.arms.lap),
                self.points(b.arms.lap_hand),
            ],
            flags: bits([b.wings, b.keep_front]),
            rooms: self.rooms(b.rooms),
        }
    }

    const fn animal(&mut self, a: &draw::Animal) -> PackedAnimal {
        PackedAnimal {
            #[cfg(test)]
            name: a.name,
            head: self.faces(a.head),
            bumps: self.faces(a.bumps),
            nose: map!(&a.nose, p => self.centre(p)),
            marks: self.marks.append(a.marks),
            parts: self.parts(a.parts),
            kinds: self.kinds(a.kinds),
            markings: self.markings(a.markings),
            bodies: self.bodies(a.bodies),
            head_rooms: self.rooms(a.head_rooms),
            top: self.scalar(a.top),
            eye: self.numbers(a.eye),
            eye_room: self.scalar(a.eye_room),
            mouth: map!(a.mouth, v => self.numbers(v)),
            lift: map!(a.lift, v => self.numbers(v)),
            lid: map!(a.lid, v => tones(v)),
            iris: map!(a.iris, v => PackedTone::new(v)),
            saddle: tones(a.saddle),
            flags: bits([a.disc, a.plain]),
            mark_y: map!(a.mark_y, v => self.scalar(v)),
            sleep: self.scalar(a.sleep),
            bones: self.numbers([
                a.bones.width,
                a.bones.height,
                a.bones.taper,
                a.bones.bulge,
                a.bones.body,
                a.bones.muzzle,
            ]),
        }
    }

    lists! {
        faces, faces, draw::FacePlane, FacePlane, face;
        parts, parts, draw::Part, Part, part;
        markings, markings, draw::Marking, Marking, marking;
        planes, planes, draw::BodyPlane, BodyPlane, body_plane;
        ears, ears, draw::EarPlane, EarPlane, ear_plane;
        kinds, kinds, draw::Kind, PackedKind, kind;
        bodies, bodies, draw::Body, PackedBody, body;
    }
}

const fn pack() -> Build {
    let mut out = Build::new();
    let mut i = 0;
    while i < super::DRAWINGS.len() {
        let a = out.animal(super::DRAWINGS[i]);
        out.animals.put(a);
        i += 1;
    }
    out
}

static BUILD: Build = pack();

// Only the used part of each pool belongs to the library. The source drawings
// and the compiler's work buffers are not referenced at runtime.
macro_rules! pool {
    ($($name:ident, $field:ident, $item:ty);+ $(;)?) => {
        $(static $name: [$item; BUILD.$field.len] = BUILD.$field.trim();
        impl Stored for $item {
            fn pool() -> &'static [Self] { &$name }
        })+
    };
}

pool! {
    CORNERS, corners, Corner;
    POINTS, points, PackedPoint;
    ROOMS, rooms, u32;
    MARKS, marks, Mark;
    FACES, faces, FacePlane;
    PARTS, parts, Part;
    MARKINGS, markings, Marking;
    PLANES, planes, BodyPlane;
    EARS, ears, EarPlane;
    KINDS, kinds, PackedKind;
    BODIES, bodies, PackedBody;
}

static SCALARS: [f64; BUILD.scalars.len] = BUILD.scalars.trim();
pub(crate) static ANIMALS: [PackedAnimal; BUILD.animals.len] = BUILD.animals.trim();
