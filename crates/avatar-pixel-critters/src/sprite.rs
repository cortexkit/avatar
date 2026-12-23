//! Building a creature in one mood: the parts, the poses and the layout of
//! the body's lobes, and the order the builders run in.

use avatar_svg::Mood;
use std::collections::{BTreeMap, BTreeSet};

use crate::body;
use crate::compose::{compose, Comp, Shading};
use crate::face::{
    build_eye_mounts, draw_face, face_carry, face_layout, face_shift, Face, FaceDraw,
};
use crate::fit::draw_marks;
use crate::genes::{CoatKind, EyePlan, Genes, LegKind, Plan, SideKind};
use crate::grid::{clamp, lobe, rndi, Corner, Mask, CH, CW, GY};
use crate::grow::frame::Calm;
use crate::grow::Grown;
use crate::palette::{Palette, BODY};
use crate::pattern::build_pattern;

/// One lobe of the body as half-widths per row, from row `top` to row
/// `bottom`, centred on the axis.
#[derive(Clone, Debug)]
pub(crate) struct Lobe {
    /// The greatest half-width the lobe was built for.
    pub(crate) a: i32,
    pub(crate) rows: Vec<i32>,
    /// On a grown lobe (version 4), the rows its kind gives before growth:
    /// what hangs from the widest row hangs from the kind's own.
    pub(crate) kind_rows: Option<Vec<i32>>,
    pub(crate) top: i32,
    pub(crate) bottom: i32,
}

impl Lobe {
    /// The half-width in row `y`, 0 outside the lobe.
    pub(crate) fn width_at(&self, y: i32) -> i32 {
        if y >= self.top && y <= self.bottom {
            self.rows[(y - self.top) as usize]
        } else {
            0
        }
    }

    /// The half-width its kind gives row `y`, before growth.
    pub(crate) fn kind_width_at(&self, y: i32) -> i32 {
        let rows = self.kind_rows.as_ref().unwrap_or(&self.rows);
        if y >= self.top && y <= self.bottom {
            rows[(y - self.top) as usize]
        } else {
            0
        }
    }

    /// Repeats row `at`, counted from the top, or takes it out, and moves the
    /// top of the lobe by it.
    pub(crate) fn add_row(&mut self, at: usize, by: i32) {
        let mut lists = [Some(&mut self.rows), self.kind_rows.as_mut()];
        for list in lists.iter_mut().flatten() {
            let at = at.min(list.len() - 1);
            match by {
                1 => list.insert(at, list[at]),
                -1 => drop(list.remove(at)),
                _ => {}
            }
        }
        self.top -= by;
    }

    /// The first row from the top in which the lobe covers the column `dx`
    /// cells right of the axis.
    pub(crate) fn top_at(&self, dx: i32) -> i32 {
        for (i, &w) in self.rows.iter().enumerate() {
            if w > dx {
                return self.top + i as i32;
            }
        }
        self.bottom
    }

    /// The middle of the lobe's widest run of rows.
    pub(crate) fn widest_row(&self) -> i32 {
        let rows = self.kind_rows.as_ref().unwrap_or(&self.rows);
        let mut best = 0;
        for i in 1..rows.len() {
            if rows[i] > rows[best] {
                best = i;
            }
        }
        let mut last = best;
        while last + 1 < rows.len() && rows[last + 1] == rows[best] {
            last += 1;
        }
        self.top + ((best + last) >> 1) as i32
    }

    pub(crate) fn len(&self) -> i32 {
        self.rows.len() as i32
    }
}

/// Depths. Parts of one depth are welded into one outline.
pub(crate) const Z_TAIL: i32 = 10;
pub(crate) const Z_WING: i32 = 12;
pub(crate) const Z_HIND: i32 = 14;
pub(crate) const Z_TORSO: i32 = 20;
pub(crate) const Z_ARM: i32 = 24;
pub(crate) const Z_HEAD: i32 = 30;
pub(crate) const Z_FEET: i32 = 34;
pub(crate) const Z_FRONT: i32 = 36;

/// The seven moods in the reference's order.
pub(crate) const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

pub(crate) fn mood_index(mood: Mood) -> usize {
    match mood {
        Mood::Neutral => 0,
        Mood::Working => 1,
        Mood::Happy => 2,
        Mood::Waiting => 3,
        Mood::Blocked => 4,
        Mood::Sad => 5,
        Mood::Sleepy => 6,
    }
}

/// How a limb or the ears are carried in a pose (their carriage). Each part
/// has drawings for only some of these values and draws any other value as
/// at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Car {
    /// As the creature stands at rest.
    Rest,
    /// Raised: ears pricked, arms and wings up, the tail held high.
    Up,
    /// Ears turned, one higher than the other.
    Cocked,
    /// Ears laid back.
    Back,
    /// Ears hanging down.
    Droop,
    /// Arms held in front of the body.
    Front,
    /// One arm half raised, on the creature's own side, and the other at
    /// rest.
    One,
    /// Arms folded across the body.
    Crossed,
    /// Arms hanging limp.
    Limp,
    /// An arm half raised: the raised arm of [`Car::One`], or arms held in
    /// front where there is no torso to hold them in front of.
    Half,
    /// Arms held out to the side: crossed arms where there is no torso to
    /// cross them over, or on a creature that does not cross its arms
    /// ([`crate::Temper::crossed`]).
    Out,
    /// The tail flicked to one side.
    Flick,
    /// The tail bristling.
    Bristle,
    /// The tail hanging down.
    Down,
    /// Wings spread wide.
    Spread,
    /// Wings folded against the body.
    Fold,
}

/// What a mood does to the body. `stretch` adds rows to the main lobe,
/// `widen` adds columns, `hop` lifts everything, `tilt` moves the head (or
/// the face, on a body of one lobe) sideways, and the carriages say how ears,
/// arms, tail and wings are held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pose {
    /// Rows added to the body (negative: taken away).
    pub stretch: i32,
    /// Columns added to each side of the body, 0 or 1.
    pub widen: i32,
    /// Whether the creature leaves the ground, 0 or 1. The drawing lifts it
    /// by this many rows and one more for the hopping kind
    /// ([`crate::Temper::hop`]).
    pub hop: i32,
    /// Which way the head leans (on a body of one lobe, the face moves),
    /// -1, 0 or 1, before it is turned to the creature's own side
    /// ([`crate::Temper::side`]).
    pub tilt: i32,
    /// How the ears, horns or antennae are held.
    pub ears: Car,
    /// How the arms are held.
    pub arms: Car,
    /// How the tail is held.
    pub tail: Car,
    /// How the wings are held.
    pub wings: Car,
    /// Where the face glances, as cells (across, down) before the across
    /// part is turned to the creature's own side; `None` looks ahead.
    pub look: Option<(i32, i32)>,
}

pub(crate) fn pose_of(mood: Mood, blocked_waits: bool) -> Pose {
    let rest = Pose {
        stretch: 0,
        widen: 0,
        hop: 0,
        tilt: 0,
        ears: Car::Rest,
        arms: Car::Rest,
        tail: Car::Rest,
        wings: Car::Rest,
        look: None,
    };
    match mood {
        Mood::Neutral => rest,
        Mood::Working => Pose {
            arms: Car::Front,
            look: Some((0, 1)),
            ..rest
        },
        Mood::Happy => Pose {
            stretch: 1,
            hop: 1,
            ears: Car::Up,
            arms: Car::Up,
            tail: Car::Up,
            wings: Car::Up,
            ..rest
        },
        Mood::Waiting => Pose {
            tilt: 1,
            ears: Car::Cocked,
            arms: Car::One,
            tail: Car::Flick,
            ..rest
        },
        // Version 3's Blocked waits, standing at rest with its arms
        // hanging, where the others puff up with arms crossed.
        Mood::Blocked if blocked_waits => Pose {
            arms: Car::Limp,
            ..rest
        },
        Mood::Blocked => Pose {
            widen: 1,
            ears: Car::Back,
            arms: Car::Crossed,
            tail: Car::Bristle,
            wings: Car::Spread,
            ..rest
        },
        Mood::Sad => Pose {
            stretch: -1,
            ears: Car::Droop,
            arms: Car::Limp,
            tail: Car::Down,
            wings: Car::Fold,
            look: Some((0, 1)),
            ..rest
        },
        Mood::Sleepy => Pose {
            stretch: -1,
            widen: 1,
            tilt: -1,
            ears: Car::Droop,
            arms: Car::Limp,
            tail: Car::Down,
            wings: Car::Fold,
            ..rest
        },
    }
}

/// How many cells the fit has taken from each part of the creature. A limb
/// at 9 or more is left off.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Lim {
    pub(crate) body: i32,
    pub(crate) tall: i32,
    pub(crate) top: i32,
    pub(crate) torso: i32,
    pub(crate) leg: i32,
    pub(crate) wing: i32,
    pub(crate) tail: i32,
    pub(crate) arm: i32,
}

/// Where the lobes sit: the head lobe, which carries the face, and a second
/// lobe under it. In a chibi the second lobe is a small torso behind the
/// head (`split`); in a pear it is a belly wider than the head, welded to it
/// into one body (`welded`).
#[derive(Clone, Debug)]
pub(crate) struct Layout {
    pub(crate) split: bool,
    pub(crate) welded: bool,
    pub(crate) torso: Option<Lobe>,
    pub(crate) head: Lobe,
    pub(crate) bottom: i32,
}

impl Layout {
    /// The lowest row of the lobe that stands on the ground.
    pub(crate) fn trunk_bottom(&self) -> i32 {
        self.torso.as_ref().unwrap_or(&self.head).bottom
    }

    /// The body's half-width in row `y`, whichever lobe is wider there.
    pub(crate) fn widest_at(&self, y: i32) -> i32 {
        let torso = self.torso.as_ref().map_or(0, |t| t.width_at(y));
        self.head.width_at(y).max(torso)
    }
}

/// The least half-width of the head lobe: a face needs a head twelve cells
/// wide, one eye can do with ten, and a head on a torso is kept larger.
pub(crate) fn least_head(g: &Genes) -> i32 {
    if g.face.plan == EyePlan::Cyclops {
        5
    } else if g.body.plan == Plan::Chibi {
        7
    } else {
        6
    }
}

fn layout(g: &Genes, pose: &Pose, lim: &Lim) -> Layout {
    let b = &g.body;
    let legs = &g.legs;
    let two = b.plan == Plan::Chibi || b.plan == Plan::Pear;
    let least = least_head(g);
    let share = if two { b.head_share } else { 1.0 };
    let a0 = clamp(
        rndi((f64::from(b.area) * share / b.aspect).sqrt() / 2.0) - lim.body,
        least,
        10,
    );
    // A head is eight rows tall at least; with one eye alone, nine.
    let h0 = clamp(
        rndi(2.0 * f64::from(a0) * b.aspect) - lim.tall,
        if g.face.plan == EyePlan::Cyclops {
            9
        } else {
            8
        },
        if two { 12 } else { 19 },
    );
    let hh = clamp(h0 + if two { 0 } else { pose.stretch }, 7, 20);
    let mut ha = a0;
    // A squashed body spreads, unless it is already as wide as it may be.
    if pose.widen != 0 && ha < 10 && !two {
        ha += 1;
    }
    let cut_rows = if b.plan == Plan::Mound {
        1.max(rndi(f64::from(hh) * b.cut_share / (1.0 - b.cut_share)))
    } else {
        0
    };
    // A small head with a pointed top has too few wide rows for a face.
    let mut top = if b.top == Corner::Pointed && ha <= 6 && hh <= 12 {
        Corner::Round
    } else {
        b.top
    };
    // A limbless head welded to a belly, square on top, is a box on a ball.
    let limbless = (g.side.kind == SideKind::None || lim.arm >= 9)
        && (legs.kind == LegKind::None || lim.leg >= 9);
    if b.plan == Plan::Pear && limbless && (top == Corner::Square || top == Corner::Boxy) {
        top = Corner::Round;
    }
    let rows = lobe(
        ha,
        hh,
        b.peak,
        top,
        if two { Corner::Round } else { b.bot },
        cut_rows,
    );
    // How far the body is held above the ground.
    let leg_kind = if lim.leg >= 9 {
        LegKind::None
    } else {
        legs.kind
    };
    let len = if leg_kind == LegKind::None {
        0
    } else {
        0.max(legs.len - lim.leg)
    };
    let lift = match leg_kind {
        LegKind::Feet | LegKind::Crab => 1,
        LegKind::Legs | LegKind::Quad | LegKind::Tentacles => 2 + (len >> 1),
        LegKind::Bird => 2 + i32::from(len == 3),
        LegKind::Wisp => 3 + (len >> 1),
        LegKind::None => 0,
    };
    let bottom = GY - 1 - lift;
    let split = b.plan == Plan::Chibi;
    let welded = b.plan == Plan::Pear;
    let (torso, head) = if split {
        let ta = clamp(rndi(f64::from(a0) * b.torso_ratio), 3, 10);
        let vis = 2.max(b.torso_rows - lim.torso + pose.stretch);
        let t_full = vis + b.overlap;
        let trows = lobe(ta, t_full, 0.5, Corner::Round, b.torso_shape, 0);
        let torso_top = bottom - t_full + 1;
        let head = Lobe {
            a: ha,
            rows,
            kind_rows: None,
            top: torso_top + b.overlap - hh,
            bottom: torso_top + b.overlap - 1,
        };
        (
            Some(Lobe {
                a: ta,
                rows: trows,
                kind_rows: None,
                top: torso_top,
                bottom,
            }),
            head,
        )
    } else if welded {
        // The belly is one to three cells wider than the head each side and
        // reaches up into its lower part.
        let ta = 10.min(a0 + 1 + [0, 1, 1, 2][b.torso_ix as usize])
            + i32::from(pose.widen != 0 && a0 < 8);
        let vis = 3.max(b.torso_rows - lim.torso + pose.stretch);
        let into = 3.max(rndi(f64::from(hh) * 0.42));
        let t_full = vis + into;
        let trows = lobe(ta, t_full, 0.55, Corner::Round, b.torso_shape, 0);
        let torso_top = bottom - t_full + 1;
        let head = Lobe {
            a: ha,
            rows,
            kind_rows: None,
            top: torso_top + into - hh,
            bottom: torso_top + into - 1,
        };
        (
            Some(Lobe {
                a: ta,
                rows: trows,
                kind_rows: None,
                top: torso_top,
                bottom,
            }),
            head,
        )
    } else {
        (
            None,
            Lobe {
                a: ha,
                rows,
                kind_rows: None,
                top: bottom - hh + 1,
                bottom,
            },
        )
    };
    Layout {
        split,
        welded,
        torso,
        head,
        bottom,
    }
}

/// One named piece of the creature: its cells, the ramp it is coloured
/// from and its depth. Parts of one depth share one outline.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    pub(crate) name: String,
    pub(crate) group: &'static str,
    pub(crate) z: i32,
    pub(crate) mask: Mask,
    pub(crate) ramp: u8,
    /// Cells that take another ramp.
    pub(crate) over: Option<BTreeMap<i32, u8>>,
    /// The cells of `over` a coat marking (a spot or a patch, dark or pale)
    /// paints, which covers the coat all round; the others are patches on
    /// the front, such as a belly, a muzzle or the inside of an ear.
    pub(crate) coat: Option<BTreeSet<i32>>,
    /// Cells drawn one step lighter than their shading gives.
    pub(crate) lift: Option<BTreeSet<i32>>,
    /// Cells of a grown creature's coat drawn a step darker than their
    /// shading gives.
    pub(crate) mottle: Option<BTreeSet<i32>>,
    /// No shading of its own.
    pub(crate) flat: bool,
    /// A thin part drawn in the outline colour alone.
    pub(crate) line_only: bool,
    /// May keep a single cell of colour (a knob, a tip).
    pub(crate) single: bool,
    /// Steps into the shade for the whole part: a leg further back.
    pub(crate) darker: u8,
    /// How the part is shaded: the creature's coat sets it.
    pub(crate) style: CoatKind,
    pub(crate) on_head: bool,
    pub(crate) ord: i32,
}

/// The options a part is made with.
#[derive(Clone, Copy, Default)]
pub(crate) struct PartOpts {
    pub(crate) ramp: Option<u8>,
    pub(crate) flat: bool,
    pub(crate) line_only: bool,
    pub(crate) single: bool,
    pub(crate) darker: u8,
}

pub(crate) fn overlay(part: &mut Part, cells: &[i32], ramp: u8) {
    let over = part.over.get_or_insert_with(BTreeMap::new);
    for &c in cells {
        if part.mask.at(c) {
            over.insert(c, ramp);
        }
    }
}

/// [`overlay`] for a coat marking: the cells also go into the part's
/// [`Part::coat`]. It paints exactly what [`overlay`] paints.
pub(crate) fn overlay_coat(part: &mut Part, cells: &[i32], ramp: u8) {
    overlay(part, cells, ramp);
    let coat = part.coat.get_or_insert_with(BTreeSet::new);
    for &c in cells {
        if part.mask.at(c) {
            coat.insert(c);
        }
    }
}

/// A cell of the face or a mood mark, drawn over the body.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) col: u8,
    pub(crate) group: &'static str,
    pub(crate) name: String,
}

/// The frame the finished sprite is cut from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Win {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
}

/// Which lobe a marking was placed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LobeId {
    Head,
    Torso,
}

/// A spot or patch, remembered by where it lies on its lobe: a mood moves
/// the creature, not its markings.
#[derive(Clone, Debug)]
pub(crate) struct Marking {
    pub(crate) lobe: LobeId,
    /// The ramp it is painted from, or `None` for a darker place in the coat.
    pub(crate) ramp: Option<u8>,
    pub(crate) cells: Vec<(i32, i32)>,
}

/// What the neutral sprite settles that the moods carry over, and the fit's
/// place for the anger mark.
pub(crate) struct Memo<'a> {
    pub(crate) genes: &'a Genes,
    pub(crate) palette: &'a Palette,
    pub(crate) bytes: &'a [u8],
    /// Whether Blocked is drawn as worried waiting (version 3) rather than
    /// as anger.
    pub(crate) blocked_waits: bool,
    pub(crate) f0: Option<Face>,
    pub(crate) l0: Option<Layout>,
    pub(crate) marks0: Vec<Marking>,
    pub(crate) anger: Option<(i32, i32)>,
    /// What version 4 grows, `None` in every other version, and what it
    /// gives back to fit the frame.
    pub(crate) grown: Option<&'a Grown>,
    pub(crate) calm: Calm,
}

/// What the builders share while one sprite is made.
#[derive(Clone)]
pub(crate) struct Ctx<'a> {
    pub(crate) g: &'a Genes,
    pub(crate) p: &'a Palette,
    pub(crate) bytes: &'a [u8],
    pub(crate) mood: Mood,
    /// As [`Memo::blocked_waits`].
    pub(crate) blocked_waits: bool,
    pub(crate) pose: Pose,
    pub(crate) lim: Lim,
    pub(crate) l: Layout,
    pub(crate) f: Face,
    pub(crate) parts: Vec<Part>,
    pub(crate) face: Vec<Entry>,
    pub(crate) marks: Vec<Entry>,
    pub(crate) head: usize,
    pub(crate) torso: Option<usize>,
    pub(crate) trunk_part: usize,
    pub(crate) fdx: i32,
    pub(crate) fdy: i32,
    pub(crate) head_dx: i32,
    pub(crate) win: Option<Win>,
    /// As [`Memo::grown`] and [`Memo::calm`].
    pub(crate) grown: Option<&'a Grown>,
    pub(crate) calm: Calm,
    /// On a grown creature in any mood but Neutral, the same creature at rest
    /// with nothing built on it yet: its limbs have the sizes and the shapes
    /// they have there, and a mood only moves them.
    pub(crate) rest: Option<Box<Ctx<'a>>>,
    /// How many columns a lopsided body moves the eyes, and the nose and
    /// the mouth.
    pub(crate) face_dx: (i32, i32),
    /// How the body was bent.
    #[cfg(test)]
    pub(crate) bend: Option<crate::grow::lopsided::Bend>,
}

impl Ctx<'_> {
    /// The lobe the limbs hang from, which also stands on the ground.
    pub(crate) fn trunk(&self) -> &Lobe {
        self.l.torso.as_ref().unwrap_or(&self.l.head)
    }

    pub(crate) fn add(
        &mut self,
        name: &str,
        group: &'static str,
        z: i32,
        mask: Mask,
        o: PartOpts,
        on_head: bool,
    ) -> usize {
        let ord = self.parts.len() as i32;
        self.parts.push(Part {
            name: name.to_owned(),
            group,
            z,
            mask,
            ramp: o.ramp.unwrap_or(BODY),
            over: None,
            coat: None,
            lift: None,
            mottle: None,
            flat: o.flat,
            line_only: o.line_only,
            single: o.single,
            darker: o.darker,
            style: self.g.coat.kind,
            on_head,
            ord,
        });
        self.parts.len() - 1
    }

    /// A pair of parts: the right one as built, the left one its mirror
    /// image unless `left` gives it its own (already mirrored) mask.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add_pair(
        &mut self,
        name: &str,
        group: &'static str,
        z: i32,
        right: Mask,
        o: PartOpts,
        on_head: bool,
        left: Option<Mask>,
    ) -> [usize; 2] {
        let left = left.unwrap_or_else(|| right.mirrored());
        let a = self.add(&format!("{name}-r"), group, z, right, o, on_head);
        let b = self.add(&format!("{name}-l"), group, z, left, o, on_head);
        [a, b]
    }
}

/// A sprite built on the working canvas, before it is cut from its frame.
pub(crate) struct Built<'a> {
    pub(crate) ctx: Ctx<'a>,
    pub(crate) comp: Comp,
    pub(crate) bounds: Box4,
}

impl Built<'_> {
    /// Whether cell `c` shows a spot or a patch.
    fn marked(&self, c: usize) -> bool {
        let (own, line) = (self.comp.own[c], self.comp.line[c]);
        let coat = |p: &Part| {
            p.coat
                .as_ref()
                .is_some_and(|coat| coat.contains(&(c as i32)))
        };
        own >= 0
            && line == 0
            && coat(&self.ctx.parts[own as usize])
            && self.comp.ramp[c] != self.ctx.parts[own as usize].ramp
    }

    /// The cells of its spots and patches that show: those in a two by two
    /// block of them, because the drawing takes smaller bits away.
    pub(crate) fn markings(&self) -> Vec<i32> {
        let cw = CW as usize;
        let whole = |c: usize| [c, c + 1, c + cw, c + cw + 1];
        let mut cells: Vec<usize> = (0..self.comp.own.len() - cw - 1)
            .filter(|&c| whole(c).iter().all(|&c| self.marked(c)))
            .flat_map(whole)
            .collect();
        cells.sort_unstable();
        cells.dedup();
        cells.into_iter().map(|c| c as i32).collect()
    }
}

/// The creature's bounding box on the working canvas.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Box4 {
    pub(crate) x0: i32,
    pub(crate) y0: i32,
    pub(crate) x1: i32,
    pub(crate) y1: i32,
    pub(crate) w: i32,
    pub(crate) h: i32,
}

fn build_body(ctx: &mut Ctx) {
    let o = PartOpts::default();
    if ctx.l.split {
        let torso = ctx.l.torso.as_ref().expect("a split body has a torso");
        let mut m = Mask::new();
        m.sym_rows(torso.top, &torso.rows);
        ctx.torso = Some(ctx.add("torso", "body", Z_TORSO, m, o, false));
    }
    let mut m = Mask::new();
    m.sym_rows(ctx.l.head.top, &ctx.l.head.rows);
    if ctx.l.welded {
        let torso = ctx.l.torso.as_ref().expect("a welded body has a belly");
        m.sym_rows(torso.top, &torso.rows);
    }
    let name = if ctx.l.split { "head" } else { "body" };
    ctx.head = ctx.add(name, "body", Z_HEAD, m, o, true);
    if ctx.l.welded {
        ctx.torso = Some(ctx.head);
    }
    ctx.trunk_part = if ctx.l.split {
        ctx.torso.expect("a split body has a torso part")
    } else {
        ctx.head
    };
}

/// Moves a part sideways, with the cells that take other ramps.
fn shift_part(p: &mut Part, dx: i32) {
    p.mask = p.mask.shifted(dx, 0);
    if let Some(over) = &p.over {
        p.over = Some(over.iter().map(|(&c, &r)| (c + dx, r)).collect());
    }
    if let Some(coat) = &p.coat {
        p.coat = Some(coat.iter().map(|&c| c + dx).collect());
    }
    if let Some(lift) = &p.lift {
        p.lift = Some(lift.iter().map(|&c| c + dx).collect());
    }
    if let Some(mottle) = &p.mottle {
        p.mottle = Some(mottle.iter().map(|&c| c + dx).collect());
    }
}

/// The pose a mood takes with the fit's `ease` bits applied: 1 puts arms,
/// wings and tail back at rest; 2 gives up the stretch, the hop and the
/// spread; 4 rests the ears and the head. `blocked_waits` picks version
/// 3's Blocked pose.
pub(crate) fn eased_pose(mood: Mood, ease: u32, blocked_waits: bool) -> Pose {
    let mut pose = pose_of(mood, blocked_waits);
    if ease & 1 != 0 {
        pose.arms = Car::Rest;
        pose.wings = Car::Rest;
        pose.tail = Car::Rest;
    }
    if ease & 2 != 0 {
        pose.stretch = 0;
        pose.widen = 0;
        pose.hop = 0;
    }
    if ease & 4 != 0 {
        pose.ears = Car::Rest;
        pose.tilt = 0;
    }
    pose
}

/// One creature in one mood, on the working canvas. With a frame the mood
/// marks are placed too; the fit builds without one. `ease` is the set of
/// bits [`eased_pose`] reads.
pub(crate) fn build_sprite<'a>(
    memo: &mut Memo<'a>,
    mood: Mood,
    lim: Lim,
    win: Option<Win>,
    ease: u32,
) -> Built<'a> {
    let pose = eased_pose(mood, ease, memo.blocked_waits);
    let mut l = layout(memo.genes, &pose, &lim);
    if let Some(grown) = memo.grown.filter(|_| !memo.calm.kind) {
        grown.outline.shape(&mut l, memo.calm.body, !memo.calm.tall);
    }
    let mut ctx = Ctx {
        g: memo.genes,
        p: memo.palette,
        bytes: memo.bytes,
        mood,
        blocked_waits: memo.blocked_waits,
        pose,
        lim,
        l,
        f: Face::empty(memo.genes),
        parts: Vec::new(),
        face: Vec::new(),
        marks: Vec::new(),
        head: 0,
        torso: None,
        trunk_part: 0,
        fdx: 0,
        fdy: 0,
        head_dx: 0,
        win,
        grown: memo.grown,
        calm: memo.calm,
        rest: None,
        face_dx: (0, 0),
        #[cfg(test)]
        bend: None,
    };
    build_body(&mut ctx);
    if mood == Mood::Neutral {
        match memo.grown {
            // A grown creature wears the face version 3 settled on, where
            // version 3 put it on the head.
            Some(grown) => {
                face_carry(&mut ctx, &grown.picks.face, &grown.picks.layout);
                if !ctx.calm.kind {
                    grown.outline.lift(&mut ctx.f, &ctx.l, !ctx.calm.tall);
                    let higher = !ctx.calm.top;
                    grown.look.settle(&mut ctx.f, &ctx.l, ctx.p.dark, higher);
                }
            }
            None => face_layout(&mut ctx),
        }
    } else {
        face_carry(
            &mut ctx,
            memo.f0.as_ref().expect("the neutral sprite is built first"),
            memo.l0.as_ref().expect("the neutral sprite is built first"),
        );
    }
    if let (Some(_), Some(l), Some(f)) = (memo.grown, &memo.l0, &memo.f0) {
        if mood != Mood::Neutral {
            ctx.rest = Some(Box::new(Ctx {
                mood: Mood::Neutral,
                pose: pose_of(Mood::Neutral, memo.blocked_waits),
                l: l.clone(),
                f: f.clone(),
                parts: Vec::new(),
                ..ctx.clone()
            }));
        }
    }
    face_shift(&mut ctx);
    build_eye_mounts(&mut ctx);
    if ctx.f.bumps.is_none() {
        body::build_top(&mut ctx);
    }
    body::build_side(&mut ctx);
    body::build_legs(&mut ctx);
    body::build_tail(&mut ctx);
    body::build_coat(&mut ctx);
    build_pattern(&mut ctx, &mut memo.marks0);
    // A head on a torso leans over; a body of one lobe only turns its face.
    ctx.head_dx = if ctx.l.split {
        ctx.pose.tilt * ctx.g.temper.side
    } else {
        0
    };
    if ctx.head_dx != 0 {
        let dx = ctx.head_dx;
        for p in ctx.parts.iter_mut().filter(|p| p.on_head) {
            shift_part(p, dx);
        }
    }
    // The parts that are the lobes of the body.
    let body: Vec<usize> = std::iter::once(ctx.head).chain(ctx.torso).collect();
    if ctx.grown.is_some() {
        crate::grow::tidy(&mut ctx.parts, &body);
    }
    // A creature that gives up its whole pose to fit is bent as at rest, so
    // that it covers no more than it does there.
    let glance = if ease == 7 {
        (0, 0)
    } else {
        (ctx.fdx, ctx.fdy)
    };
    let bend = ctx.grown.and_then(|g| g.lopsided.as_ref()).and_then(|lop| {
        // The column a wisp ends in.
        let point = ctx.parts.iter().find(|p| p.name == "wisp").and_then(|p| {
            let end = p.mask.bounds()?.y1;
            let ends = (0..CW).filter(|&x| p.mask.has(x, end));
            ends.clone()
                .min()
                .zip(ends.max())
                .map(|(a, b)| (a + b) >> 1)
        });
        lop.bend(&ctx.l, &ctx.f, glance, ctx.head_dx, ctx.calm.bend, point)
    });
    if let Some(bend) = bend {
        bend.parts(&mut ctx.parts, &body);
        ctx.face_dx = (bend.eyes, bend.mouth);
        #[cfg(test)]
        {
            ctx.bend = Some(bend);
        }
    }
    // While a grown creature is only fitted, no one looks at its shading or
    // its face, which was settled before it was drawn.
    let fitted_only = ctx.grown.is_some() && win.is_none();
    let shade = ctx.grown.map(|g| Shading {
        shade: (!fitted_only).then_some(&g.shade),
    });
    let comp = compose(&ctx.parts, shade);
    if !fitted_only {
        let how = FaceDraw {
            settled: ctx.grown.is_some(),
            ..FaceDraw::default()
        };
        draw_face(&mut ctx, &comp, how);
    }
    if win.is_some() {
        draw_marks(&mut ctx, &comp, memo.anger);
    }
    if mood == Mood::Neutral {
        // The moods carry over the face as the neutral sprite finished it,
        // after its dark eyes took their final width.
        memo.f0 = Some(ctx.f.clone());
        memo.l0 = Some(ctx.l.clone());
    }
    let (mut x0, mut y0, mut x1, mut y1) = (CW, CH, -1, -1);
    for y in 0..CH {
        for x in 0..CW {
            if comp.own[(y * CW + x) as usize] >= 0 {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    Built {
        ctx,
        comp,
        bounds: Box4 {
            x0,
            y0,
            x1,
            y1,
            w: x1 - x0 + 1,
            h: y1 - y0 + 1,
        },
    }
}

/// The column of a flat index, as the reference's `%` gives it.
pub(crate) fn col_of(c: i32) -> i32 {
    c % CW
}

/// The row of a flat index.
pub(crate) fn row_of(c: i32) -> i32 {
    (c - c % CW) / CW
}
