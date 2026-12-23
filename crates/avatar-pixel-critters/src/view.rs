//! The grid view: a decoded creature at rest as the 24 × 24 cells of its
//! neutral sprite, with the parts the cells belong to, each part's whole
//! mask (the cells other parts hide included), each mood's pose, and the
//! face drawn on its own. It is what a 3D creature is built from.
//!
//! Everything is given in the neutral fitted frame: the frame the fit cuts
//! the neutral sprite from, with the neutral sprite's shift in it, so each
//! cell is the cell of the finished neutral sprite at the same place.

use avatar_svg::{Mood, Rgb};

use crate::compose::Comp;
use crate::face::{draw_face, Face, FaceDraw};
use crate::fit::{draw_marks, Fit};
use crate::genes::Genes;
use crate::grid::{CW, N};
use crate::grow::frame::Calm;
use crate::grow::Grown;
use crate::palette::{Palette, INNER, OUTLINE_DARK, OUTLINE_LIT};
use crate::render::{cell_colour, Sprite, GROUP_ORDER};
use crate::sprite::{eased_pose, mood_index, Ctx, Layout, Lim, Part, Pose, Win, MOODS};

/// Cells across and down the grid.
const SIDE: i32 = N;
/// Cells in the grid.
const AREA: usize = (N * N) as usize;

/// How many talking steps [`Grid::face_layer`] draws beyond the mood's own
/// mouth: one for each of the 3D model's openings past rest (half open and
/// fully open).
pub const TALK_STEPS: u8 = 2;

/// One of the palette's shaded ramps: what a cell is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ramp {
    /// The body, in the body colour.
    Body,
    /// The belly, the muzzle and the inside of an ear: a lighter shade of
    /// the body.
    Belly,
    /// Spots and patches.
    Mark,
    /// Horns, claws and teeth.
    Horn,
    /// Wing membranes and fins.
    Wing,
    /// A beak.
    Beak,
    /// What glows: the knob of an antenna.
    Glow,
    /// Ears and a tail darker than the body.
    Point,
}

impl Ramp {
    /// Every ramp, in the palette's order.
    pub const ALL: [Ramp; 8] = [
        Ramp::Body,
        Ramp::Belly,
        Ramp::Mark,
        Ramp::Horn,
        Ramp::Wing,
        Ramp::Beak,
        Ramp::Glow,
        Ramp::Point,
    ];

    /// The ramp with the palette's number `index`.
    fn of(index: u8) -> Ramp {
        Ramp::ALL[usize::from(index)]
    }
}

/// A step of a ramp, from lightest to darkest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// The glint on a glossy coat.
    Glint,
    /// The lit side.
    Light,
    /// The ramp's own colour.
    Base,
    /// The shaded side.
    Shade,
    /// The deepest shade.
    Deep,
}

impl Level {
    /// Every level, lightest first.
    pub const ALL: [Level; 5] = [
        Level::Glint,
        Level::Light,
        Level::Base,
        Level::Shade,
        Level::Deep,
    ];
}

/// A colour of the palette's structure: a ramp at a level, an outline, or
/// a seam.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    /// A step of a ramp.
    Ramp {
        /// The ramp.
        ramp: Ramp,
        /// The step.
        level: Level,
    },
    /// The outline where it faces away from the light, also the colour of
    /// a part drawn as a line alone and of a head's seam over its torso.
    OutlineDark,
    /// The outline where it faces the light (up or to the left).
    OutlineLit,
    /// The lighter line between a part and a part behind it.
    Seam,
}

impl Slot {
    /// The slot of the colour-table entry `index`, for the entries a body
    /// cell can take; `None` for the others.
    fn of(index: u8) -> Option<Slot> {
        match index {
            1..=40 => Some(Slot::Ramp {
                ramp: Ramp::of((index - 1) / 5),
                level: Level::ALL[usize::from((index - 1) % 5)],
            }),
            OUTLINE_DARK => Some(Slot::OutlineDark),
            OUTLINE_LIT => Some(Slot::OutlineLit),
            INNER => Some(Slot::Seam),
            _ => None,
        }
    }

    /// The colour-table entry of the slot.
    fn index(self) -> u8 {
        match self {
            Slot::Ramp { ramp, level } => crate::palette::ramp_colour(ramp as u8, level as u8),
            Slot::OutlineDark => OUTLINE_DARK,
            Slot::OutlineLit => OUTLINE_LIT,
            Slot::Seam => INNER,
        }
    }
}

impl Palette {
    /// The colour of a slot of the palette's structure.
    pub fn slot_colour(&self, slot: Slot) -> Rgb {
        self.colour(slot.index())
            .expect("every ramp step, outline and seam has a colour")
    }
}

/// What a cell of the neutral sprite shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellRole {
    /// The outline round the creature, or a part drawn as a line alone.
    Outline,
    /// The line between a part and a part behind it.
    Seam,
    /// The inside of a part, shaded and patterned.
    Body,
    /// A cell the face paints: an eye, a lid, a brow, a cheek, the nose or
    /// the mouth.
    Face,
}

/// One cell of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Cell {
    /// The colour the neutral sprite shows; `None` for an empty cell.
    pub colour: Option<Rgb>,
    /// The colour the cell has with no face drawn: the colour of the part
    /// that owns it; `None` where no part does.
    pub face_free: Option<Rgb>,
    /// What the cell shows; `None` for an empty cell.
    pub role: Option<CellRole>,
    /// The index in [`Grid::parts`] of the part the cell shows: the
    /// frontmost part whose mask holds it; `None` where no part does.
    pub owner: Option<usize>,
    /// The front slot: the slot of the face-free colour, so that
    /// [`Palette::slot_colour`] gives `face_free` back; `None` where no part
    /// owns the cell.
    pub front: Option<Slot>,
}

/// What a part is, by the name the generator gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    /// A body of one lobe, or a head welded to a belly: the whole mass,
    /// which carries the face.
    Body,
    /// The lower lobe of a head on a torso.
    Torso,
    /// The upper lobe of a head on a torso, which carries the face.
    Head,
    /// A bump or stalk that carries an eye above the head.
    EyeMount,
    /// An ear.
    Ear,
    /// A horn: a pair, a unicorn's single horn, or a knob between the ears.
    Horn,
    /// An antler, drawn as a line alone.
    Antler,
    /// An antenna's stalk, drawn as a line alone.
    Antenna,
    /// The glowing knob at the end of an antenna.
    AntennaKnob,
    /// A frill on top of the head.
    Frill,
    /// An arm, nub, claw, flipper or tentacle at the side.
    Arm,
    /// A wing.
    Wing,
    /// A foot under the body.
    Foot,
    /// A leg.
    Leg,
    /// A front leg of a four-legged body.
    ForeLeg,
    /// A hind leg of a four-legged body.
    HindLeg,
    /// A tentacle under the body.
    Tentacle,
    /// The wisp a floating body trails.
    Wisp,
    /// The tail.
    Tail,
    /// The tuft at the end of a tail.
    TailTip,
    /// Spines round the upper body of a spiky coat.
    Spines,
    /// Tufts of fur at the cheeks of a furry coat.
    Tufts,
    /// The warts of a warty coat.
    Warts,
}

impl PartKind {
    /// The kind a part's name (without its side) names.
    fn named(base: &str) -> Option<PartKind> {
        Some(match base {
            "body" => PartKind::Body,
            "torso" => PartKind::Torso,
            "head" => PartKind::Head,
            "eye-mount" => PartKind::EyeMount,
            "ear" => PartKind::Ear,
            "horn" => PartKind::Horn,
            "antler" => PartKind::Antler,
            "antenna" => PartKind::Antenna,
            "antenna-knob" => PartKind::AntennaKnob,
            "frill" => PartKind::Frill,
            "arm" => PartKind::Arm,
            "wing" => PartKind::Wing,
            "foot" => PartKind::Foot,
            "leg" => PartKind::Leg,
            "leg-fore" => PartKind::ForeLeg,
            "leg-hind" => PartKind::HindLeg,
            "tentacle" => PartKind::Tentacle,
            "wisp" => PartKind::Wisp,
            "tail" => PartKind::Tail,
            "tail-tip" => PartKind::TailTip,
            "spines" => PartKind::Spines,
            "tufts" => PartKind::Tufts,
            "warts" => PartKind::Warts,
            _ => return None,
        })
    }
}

/// Which of a mirrored pair a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The one on the right of the picture: the creature's own left.
    Right,
    /// The one on the left of the picture: the creature's own right.
    Left,
    /// A part with no mirror partner: on the axis, like the body, or to one
    /// side or both, like a tail or a set of warts.
    Single,
}

/// One part of the creature.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct GridPart {
    /// The generator's name for the part, as the sprite's layers name it,
    /// such as `ear-r`.
    pub name: String,
    /// What the part is.
    pub kind: PartKind,
    /// Which of a mirrored pair it is.
    pub side: Side,
    /// The index in [`Grid::parts`] of the part it grows from: the head (or
    /// the body of one lobe) for what grows on it and for the eye mounts,
    /// the torso for a head on one, the lobe the limbs hang from for arms,
    /// wings, legs and the tail, the antenna for its knob and the tail for
    /// its tip. `None` for the lobe the creature stands on.
    pub host: Option<usize>,
    /// How far forward the part is stacked: a part covers the parts of
    /// lower depth, and parts of one depth share one outline.
    pub depth: i32,
    /// The part's base ramp: the ramp it is painted from where it paints no
    /// patch.
    pub ramp: Ramp,
    /// The cells of the part, row by row: every cell it covers, the ones
    /// other parts hide included.
    pub mask: Vec<bool>,
    /// The surface slot of each cell of the mask, row by row (`None`
    /// outside it): the ramp of the patch (belly, marking, inner ear) the
    /// part paints there, else its base ramp. Outline and seam cells take
    /// the base ramp. A patch keeps its own ramp at every shading level:
    /// the sprite's shading bands and the one-cell shadow under a part in
    /// front are 2D lighting, which a 3D creature replaces with its own,
    /// so they pick no surface colour. A hidden cell takes the part's own
    /// slot, never the covering part's.
    pub surface: Vec<Option<Ramp>>,
    /// Whether each cell's surface slot is a coat marking's, row by row: a
    /// spot or a patch, dark ([`Ramp::Mark`]) or pale ([`Ramp::Belly`]),
    /// which covers the coat all round. A patch on the front (a belly, a
    /// muzzle, the inside of an ear) is not one, though it may share a
    /// marking's ramp. False outside the mask and wherever the cell takes
    /// the part's own ramp. Points (ears and a tail darker than the body, as
    /// on a Siamese cat) recolour a whole part, so they are its
    /// [`GridPart::ramp`], not a marking.
    pub coat: Vec<bool>,
}

/// What a face-layer cell belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceFeature {
    /// An eye: its white, iris, pupil and shine.
    Eye,
    /// A lid over an eye, a shut eye's line, or a lash line.
    Lid,
    /// A brow.
    Brow,
    /// A blushing cheek, or whisker marks.
    Cheek,
    /// The nose.
    Nose,
    /// The mouth, its tongue, teeth or beak.
    Mouth,
    /// A tear under an eye.
    Tear,
    /// The anger mark beside the head.
    Anger,
    /// The sleeper's Zz.
    Zz,
    /// The waiting thought dots.
    Dots,
    /// A drop of sweat beside the head.
    Sweat,
}

impl FaceFeature {
    /// The feature of an entry in the sprite's layer `group`, named `name`.
    fn of(group: &str, name: &str) -> FaceFeature {
        match (group, name) {
            ("eyes", _) => FaceFeature::Eye,
            ("lids", _) => FaceFeature::Lid,
            ("brows", _) => FaceFeature::Brow,
            ("cheeks", _) => FaceFeature::Cheek,
            ("nose", _) => FaceFeature::Nose,
            ("mouth", _) => FaceFeature::Mouth,
            (_, "tear") => FaceFeature::Tear,
            (_, "anger") => FaceFeature::Anger,
            (_, "zz") => FaceFeature::Zz,
            (_, "dots") => FaceFeature::Dots,
            (_, "sweat") => FaceFeature::Sweat,
            _ => unreachable!("the face draws no layer {group}/{name}"),
        }
    }
}

/// One cell a face layer paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FaceCell {
    /// The colour the sprite paints there. A lid takes the colour of the
    /// body under it, so a lid drawn where no part is shows black, as the
    /// sprite draws it.
    pub colour: Rgb,
    /// What it belongs to.
    pub feature: FaceFeature,
}

/// One mood's face as a 24 × 24 image: for each cell, row by row, what the
/// face paints there, as the sprite shows it, or `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceLayer {
    cells: Vec<Option<FaceCell>>,
}

impl FaceLayer {
    /// Every cell, row by row from the top, each row left to right.
    pub fn cells(&self) -> &[Option<FaceCell>] {
        &self.cells
    }

    /// The cell `x` across and `y` down.
    pub fn cell(&self, x: u32, y: u32) -> Option<FaceCell> {
        self.cells[index(x, y)]
    }
}

/// The place in a row-by-row list of the cell `x` across and `y` down.
fn index(x: u32, y: u32) -> usize {
    assert!(
        x < SIDE as u32 && y < SIDE as u32,
        "({x}, {y}) is off the grid"
    );
    (y * SIDE as u32 + x) as usize
}

/// A decoded creature at rest, cell by cell, in the neutral fitted frame:
/// the frame the fit cuts the neutral sprite from, with the neutral
/// sprite's shift in it. Cells and masks are 24 × 24, listed row by row
/// from the top, each row left to right.
#[derive(Clone, Debug)]
pub struct Grid {
    cells: Vec<Cell>,
    parts: Vec<GridPart>,
    face_host: usize,
    poses: [Pose; 7],
    footprint: Vec<bool>,
    outside: [usize; 7],
    neutral: Neutral,
}

impl Grid {
    /// The grid of `creature`, whose fit is `fit` and whose neutral sprite,
    /// cut from the fit's frame, is `sprite`.
    pub(crate) fn new(creature: &crate::Creature, fit: &Fit, sprite: Sprite) -> Grid {
        let k = mood_index(Mood::Neutral);
        let shift = fit.shifts[k];
        let ctx = sprite.built.ctx;
        let neutral = Neutral {
            genes: creature.genes.clone(),
            palette: creature.palette.clone(),
            bytes: creature.bytes.clone(),
            blocked_waits: creature.blocked_waits,
            pose: ctx.pose,
            lim: ctx.lim,
            layout: ctx.l,
            face: ctx.f,
            parts: ctx.parts,
            head: ctx.head,
            torso: ctx.torso,
            trunk_part: ctx.trunk_part,
            fdx: ctx.fdx,
            fdy: ctx.fdy,
            head_dx: ctx.head_dx,
            grown: creature.grown.clone(),
            calm: ctx.calm,
            face_dx: ctx.face_dx,
            win: fit.win,
            comp: sprite.built.comp,
            anger: fit.anger,
            origin: (fit.win.x0 - shift.0, fit.win.y0 - shift.1),
            shift,
        };
        let comp = &neutral.comp;
        let made = &neutral.parts;

        // Each part's mask in the frame. A part with no cell there (a coat
        // that found no room on the rim) is left out, and the others are
        // numbered without it.
        let masks: Vec<Vec<bool>> = made
            .iter()
            .map(|part| {
                (0..AREA)
                    .map(|p| neutral.working(p).is_some_and(|c| part.mask.at(c)))
                    .collect()
            })
            .collect();
        let mut kept: Vec<Option<usize>> = vec![None; made.len()];
        let mut count = 0;
        for (i, mask) in masks.iter().enumerate() {
            if mask.contains(&true) {
                kept[i] = Some(count);
                count += 1;
            }
        }
        let hosts: Vec<Option<usize>> = (0..made.len())
            .map(|i| host_of(made, i, neutral.head, neutral.torso, neutral.trunk_part))
            .collect();
        // A host left out passes the part on to its own host.
        let kept_host = |i: usize| {
            let mut host = hosts[i];
            while let Some(h) = host {
                if kept[h].is_some() {
                    return kept[h];
                }
                host = hosts[h];
            }
            None
        };
        let mut parts = Vec::with_capacity(count);
        for (i, part) in made.iter().enumerate() {
            if kept[i].is_none() {
                continue;
            }
            let (kind, side) = kind_of(&part.name);
            let surface: Vec<Option<Ramp>> = (0..AREA)
                .map(|p| {
                    if !masks[i][p] {
                        return None;
                    }
                    let c = neutral.working(p).expect("a mask cell lies on the canvas") as usize;
                    let ramp = if comp.own[c] == i as i16 {
                        // The ramp the composite painted the cell from, after
                        // patches too small to keep went back to the part's.
                        if comp.line[c] == 0 {
                            comp.ramp[c]
                        } else {
                            part.ramp
                        }
                    } else {
                        // Hidden: the patch the part lays there, if any.
                        part.over
                            .as_ref()
                            .and_then(|over| over.get(&(c as i32)).copied())
                            .unwrap_or(part.ramp)
                    };
                    Some(Ramp::of(ramp))
                })
                .collect();
            // A coat marking's cell is one the part marks as coat that still
            // takes the ramp the marking laid there, not the part's own.
            let own = Some(Ramp::of(part.ramp));
            let coat = (0..AREA)
                .map(|p| {
                    let Some(c) = neutral.working(p) else {
                        return false;
                    };
                    let laid = part.over.as_ref().and_then(|over| over.get(&c).copied());
                    let marked = part.coat.as_ref().is_some_and(|coat| coat.contains(&c));
                    marked
                        && surface[p] != own
                        && laid.is_some_and(|r| surface[p] == Some(Ramp::of(r)))
                })
                .collect();
            parts.push(GridPart {
                name: part.name.clone(),
                kind,
                side,
                host: kept_host(i),
                depth: part.z,
                ramp: Ramp::of(part.ramp),
                mask: masks[i].clone(),
                surface,
                coat,
            });
        }
        let face_host = kept[neutral.head].expect("the head has cells in the frame");

        // Every face layer: by mood, blink and talking step.
        let layers: Vec<Vec<FaceLayer>> = MOODS
            .iter()
            .map(|&mood| {
                [false, true]
                    .into_iter()
                    .flat_map(|blinking| (0..=TALK_STEPS).map(move |step| (blinking, step)))
                    .map(|(blinking, step)| neutral.face_layer(mood, blinking, step))
                    .collect()
            })
            .collect();
        let drawn = &layers[k][0];

        let cells = (0..AREA)
            .map(|p| {
                let Some(c) = neutral.working(p) else {
                    return Cell {
                        colour: drawn.cells[p].map(|f| f.colour),
                        face_free: None,
                        role: drawn.cells[p].map(|_| CellRole::Face),
                        owner: None,
                        front: None,
                    };
                };
                let c = c as usize;
                let owner = usize::try_from(comp.own[c]).ok();
                let face_free = owner.map(|_| cell_colour(&neutral.palette, comp.col[c]));
                let role = match (drawn.cells[p], owner, comp.line[c]) {
                    (Some(_), _, _) => Some(CellRole::Face),
                    (None, None, _) => None,
                    (None, Some(_), 1) => Some(CellRole::Outline),
                    (None, Some(_), 2) => Some(CellRole::Seam),
                    (None, Some(_), _) => Some(CellRole::Body),
                };
                Cell {
                    colour: drawn.cells[p].map(|f| f.colour).or(face_free),
                    face_free,
                    role,
                    owner: owner.and_then(|o| kept[o]),
                    front: owner.and_then(|_| Slot::of(comp.col[c])),
                }
            })
            .collect();

        // The face footprint: what any face layer paints on the face hosts.
        let hosts_mask: Vec<bool> = (0..AREA)
            .map(|p| {
                parts.iter().enumerate().any(|(i, part)| {
                    (i == face_host || part.kind == PartKind::EyeMount) && part.mask[p]
                })
            })
            .collect();
        let painted: Vec<Vec<bool>> = layers
            .iter()
            .map(|images| {
                (0..AREA)
                    .map(|p| images.iter().any(|image| image.cells[p].is_some()))
                    .collect()
            })
            .collect();
        let footprint: Vec<bool> = (0..AREA)
            .map(|p| hosts_mask[p] && painted.iter().any(|mood| mood[p]))
            .collect();
        let outside = std::array::from_fn(|m| {
            (0..AREA)
                .filter(|&p| painted[m][p] && !footprint[p])
                .count()
        });
        let poses =
            std::array::from_fn(|m| eased_pose(MOODS[m], fit.eases[m], creature.blocked_waits));
        Grid {
            cells,
            parts,
            face_host,
            poses,
            footprint,
            outside,
            neutral,
        }
    }

    /// Every cell, row by row from the top, each row left to right.
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// The cell `x` across and `y` down.
    pub fn cell(&self, x: u32, y: u32) -> &Cell {
        &self.cells[index(x, y)]
    }

    /// The creature's parts. A cell's owner and a part's host index this
    /// list.
    pub fn parts(&self) -> &[GridPart] {
        &self.parts
    }

    /// The index in [`Grid::parts`] of the part the face is drawn on: the
    /// head, or the body of one lobe.
    pub fn face_host(&self) -> usize {
        self.face_host
    }

    /// The face hosts: the part the face is drawn on, then every eye mount,
    /// as indices in [`Grid::parts`].
    pub fn face_hosts(&self) -> Vec<usize> {
        std::iter::once(self.face_host)
            .chain(
                self.parts
                    .iter()
                    .enumerate()
                    .filter(|(_, part)| part.kind == PartKind::EyeMount)
                    .map(|(i, _)| i),
            )
            .collect()
    }

    /// The pose the creature takes in `mood`: the mood's own pose with the
    /// components the fit puts back at rest, so that the mood's sprite fits
    /// its frame, at rest.
    pub fn pose(&self, mood: Mood) -> Pose {
        self.poses[mood_index(mood)]
    }

    /// The colours the creature is drawn in.
    pub fn palette(&self) -> &Palette {
        &self.neutral.palette
    }

    /// The face of `mood` alone, as a 24 × 24 image in the neutral fitted
    /// frame. It is the neutral sprite's face drawn as `mood` draws it, on
    /// the neutral body: the mood's pose is not applied, so the face does
    /// not move with a stretch, a tilt or a glance of the head, while the
    /// eyes still glance within it. Each call draws afresh from the neutral
    /// sprite, so no earlier call changes it.
    ///
    /// It holds what the sprite draws over the body: eyes, lids, brows,
    /// cheeks, nose and mouth, a tear, and the mood's marks beside the head
    /// (Zz, thought dots, sweat, the anger mark), each where the mood's
    /// sprite puts it in the frame.
    ///
    /// When `blinking`, each eye the mood draws open is drawn shut as the
    /// sleepy mood shuts eyes: a lid in the colour of the body under it
    /// over the whole eye, and one dark line along its bottom row, the end
    /// cells a row higher. It stays in the box the open eye is drawn in,
    /// and nothing else changes; eyes the mood already shuts stay as they
    /// are.
    ///
    /// At `step` 0 the mouth is the mood's own. Steps 1 to [`TALK_STEPS`]
    /// open it for talking: a mouth whose mood draws it open (the happy
    /// mouth, the sleepy yawn, an open beak) keeps that shape, and any other
    /// takes its kind's open mouth (the one it draws when happy). Each step
    /// then opens that shape further: a row deeper, its bottom row moving
    /// down and the gap filled with the inside of the mouth as wide as the
    /// row above, or, where that row
    /// would not show on the head's skin, a cell wider on each side, each
    /// half moving out and the two middle columns repeated across the gap.
    /// Like every mouth it shows only on the head's skin, so a mouth with
    /// no room either way keeps its shape. A larger step gives `None`.
    pub fn face_layer(&self, mood: Mood, blinking: bool, step: u8) -> Option<FaceLayer> {
        (step <= TALK_STEPS).then(|| self.neutral.face_layer(mood, blinking, step))
    }

    /// `layer` drawn over the face-free colours: for each cell, row by row,
    /// the face's colour where it paints one, else the cell's face-free
    /// colour. The neutral face layer as drawn gives the neutral sprite.
    pub fn composite(&self, layer: &FaceLayer) -> Vec<Option<Rgb>> {
        self.cells
            .iter()
            .zip(&layer.cells)
            .map(|(cell, face)| face.map(|f| f.colour).or(cell.face_free))
            .collect()
    }

    /// The face footprint, row by row: the cells of the face hosts' masks
    /// ([`Grid::face_hosts`]) that some face layer paints, over every mood,
    /// blinking or not, at every talking step. It is computed for the
    /// creature's own colours, so two versions that draw the same creature
    /// have the same footprint.
    pub fn footprint(&self) -> &[bool] {
        &self.footprint
    }

    /// How many cells `mood`'s face layers paint outside the footprint, over
    /// its images blinking or not and at every talking step: the marks
    /// beside the head, and any face cell that falls off the face hosts.
    pub fn outside_footprint(&self, mood: Mood) -> usize {
        self.outside[mood_index(mood)]
    }
}

/// The neutral sprite as it was built, on which every face layer is drawn.
#[derive(Clone, Debug)]
struct Neutral {
    genes: Genes,
    palette: Palette,
    bytes: Vec<u8>,
    blocked_waits: bool,
    pose: Pose,
    lim: Lim,
    layout: Layout,
    face: Face,
    parts: Vec<Part>,
    head: usize,
    torso: Option<usize>,
    trunk_part: usize,
    fdx: i32,
    fdy: i32,
    head_dx: i32,
    grown: Option<Box<Grown>>,
    calm: Calm,
    face_dx: (i32, i32),
    win: Win,
    comp: Comp,
    anger: Option<(i32, i32)>,
    /// The working-canvas cell at the frame's top-left corner.
    origin: (i32, i32),
    /// The neutral sprite's shift within the frame.
    shift: (i32, i32),
}

impl Neutral {
    /// The working-canvas index of the frame's cell `p`, row by row; `None`
    /// off the canvas.
    fn working(&self, p: usize) -> Option<i32> {
        let (gx, gy) = ((p as i32) % SIDE, (p as i32) / SIDE);
        let (x, y) = (gx + self.origin.0, gy + self.origin.1);
        crate::grid::inside(x, y).then_some(y * CW + x)
    }

    /// The neutral sprite's context, about to draw the face of `mood`.
    fn ctx(&self, mood: Mood) -> Ctx<'_> {
        Ctx {
            g: &self.genes,
            p: &self.palette,
            bytes: &self.bytes,
            mood,
            blocked_waits: self.blocked_waits,
            pose: self.pose,
            lim: self.lim,
            l: self.layout.clone(),
            f: self.face.clone(),
            parts: self.parts.clone(),
            face: Vec::new(),
            marks: Vec::new(),
            head: self.head,
            torso: self.torso,
            trunk_part: self.trunk_part,
            fdx: self.fdx,
            fdy: self.fdy,
            head_dx: self.head_dx,
            win: Some(self.win),
            grown: self.grown.as_deref(),
            calm: self.calm,
            rest: None,
            face_dx: self.face_dx,
            #[cfg(test)]
            bend: None,
        }
    }

    /// The face layer of `mood`; see [`Grid::face_layer`].
    fn face_layer(&self, mood: Mood, blinking: bool, step: u8) -> FaceLayer {
        let mut ctx = self.ctx(mood);
        let how = FaceDraw {
            blink: blinking,
            talk: step,
            settled: true,
        };
        draw_face(&mut ctx, &self.comp, how);
        draw_marks(&mut ctx, &self.comp, self.anger);
        let (ox, oy) = self.origin;
        let (sx, sy) = self.shift;
        let mut list: Vec<Entry<'_>> = Vec::new();
        for e in ctx.face.iter().chain(&ctx.marks) {
            // As `render::finish` places them: a mood mark stands in the
            // frame, and the creature's shift does not move it.
            let floating = e.group == "marks" && e.name != "tear";
            let (gx, gy) = if floating {
                (e.x - ox - sx, e.y - oy - sy)
            } else {
                (e.x - ox, e.y - oy)
            };
            if gx < 0 || gy < 0 || gx >= SIDE || gy >= SIDE {
                continue;
            }
            list.push(Entry {
                at: (gy * SIDE + gx) as usize,
                col: e.col,
                group: e.group,
                name: &e.name,
            });
        }
        stack(&list, &self.palette)
    }
}

/// A face entry placed in the frame.
struct Entry<'a> {
    /// The frame cell, row by row.
    at: usize,
    /// The colour-table entry.
    col: u8,
    /// The layer's group and name, as the sprite's layers are keyed.
    group: &'static str,
    name: &'a str,
}

/// The face entries as the finished sprite shows them, cell by cell
/// (`render::tree_of`): the entries of one group and name make a layer,
/// layers are drawn group by group in the sprite's order and otherwise in
/// the order they first appear, and only the last layer to reach a cell
/// keeps it there, except that eyes and lids always do. Within a layer the
/// last entry at a cell is the one drawn.
fn stack(list: &[Entry], palette: &Palette) -> FaceLayer {
    let mut layers: Vec<(&str, &str)> = Vec::new();
    let of: Vec<usize> = list
        .iter()
        .map(|e| {
            layers
                .iter()
                .position(|&(g, n)| g == e.group && n == e.name)
                .unwrap_or_else(|| {
                    layers.push((e.group, e.name));
                    layers.len() - 1
                })
        })
        .collect();
    let mut top = vec![0usize; AREA];
    for (e, &li) in list.iter().zip(&of) {
        top[e.at] = top[e.at].max(li);
    }
    let rank = |g: &str| GROUP_ORDER.iter().position(|&o| o == g).unwrap_or(99);
    let mut order: Vec<usize> = (0..list.len()).collect();
    order.sort_by_key(|&k| (of[k], k));
    let mut best: Vec<Option<((usize, usize), usize)>> = vec![None; AREA];
    for k in order {
        let e = &list[k];
        if !(e.group == "eyes" || e.group == "lids" || top[e.at] == of[k]) {
            continue;
        }
        let key = (rank(e.group), of[k]);
        if best[e.at].is_none_or(|(b, _)| key >= b) {
            best[e.at] = Some((key, k));
        }
    }
    FaceLayer {
        cells: best
            .into_iter()
            .map(|b| {
                b.map(|(_, k)| FaceCell {
                    colour: cell_colour(palette, list[k].col),
                    feature: FaceFeature::of(list[k].group, list[k].name),
                })
            })
            .collect(),
    }
}

/// A part's kind and side, from its name.
fn kind_of(name: &str) -> (PartKind, Side) {
    let (base, side) = if let Some(base) = name.strip_suffix("-r") {
        (base, Side::Right)
    } else if let Some(base) = name.strip_suffix("-l") {
        (base, Side::Left)
    } else {
        (name, Side::Single)
    };
    let kind =
        PartKind::named(base).unwrap_or_else(|| panic!("the generator makes no part {name}"));
    (kind, side)
}

/// The index among `parts` of the part that part `i` grows from; see
/// [`GridPart::host`].
fn host_of(
    parts: &[Part],
    i: usize,
    head: usize,
    torso: Option<usize>,
    trunk: usize,
) -> Option<usize> {
    let named = |name: &str| parts.iter().position(|p| p.name == name);
    let (kind, side) = kind_of(&parts[i].name);
    match kind {
        PartKind::Body | PartKind::Torso => None,
        PartKind::Head => torso,
        PartKind::EyeMount
        | PartKind::Ear
        | PartKind::Horn
        | PartKind::Antler
        | PartKind::Antenna
        | PartKind::Frill
        | PartKind::Spines
        | PartKind::Tufts
        | PartKind::Warts => Some(head),
        PartKind::AntennaKnob => {
            let stalk = match side {
                Side::Right => "antenna-r",
                Side::Left => "antenna-l",
                Side::Single => "antenna",
            };
            named(stalk).or(Some(head))
        }
        PartKind::TailTip => named("tail").or(Some(trunk)),
        PartKind::Arm
        | PartKind::Wing
        | PartKind::Foot
        | PartKind::Leg
        | PartKind::ForeLeg
        | PartKind::HindLeg
        | PartKind::Tentacle
        | PartKind::Wisp
        | PartKind::Tail => Some(trunk),
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
