//! Fitting a grown critter into its frame.
//!
//! The critter version 3 draws from the same genome (the crate's docs list
//! the versions) fits, so a grown one that does not has grown out of the
//! frame somewhere. That part gives back what it grew, then a limb gives a
//! cell or two, and last the lopsided form gives a cell.
//! No part is left off that version 3 draws, and the body, which carries the
//! face, never shrinks. The few creatures that still don't fit keep version
//! 3's outline whole.

use avatar_svg::Mood;

use crate::body::Limb;
use crate::fit::{fit_moods, frame_of, tallest_group, widest_group, Fit};
use crate::genes::TopKind;
use crate::grid::{Bounds, Mask, AX, CELLS, CH, CW};
use crate::grow::lopsided::Form;
use crate::sprite::{build_sprite, Box4, Built, Lim, Memo, Win};

/// What a grown creature has given back to fit its frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Calm {
    /// How many cells short of the widest a body may be its rows stop
    /// moving out.
    pub(crate) body: i32,
    /// What stands on the head is no taller than its kind's own.
    pub(crate) top: bool,
    /// The body is no taller than its kind's own.
    pub(crate) tall: bool,
    /// Cells taken off every lopsided form.
    pub(crate) bend: i32,
    /// How much of its own genes each limb wears, by [`Limb`].
    pub(crate) tame: [Tame; 4],
    /// The body, the limbs and the coat all have the outline their kinds
    /// give.
    pub(crate) kind: bool,
    /// How often its markings were put somewhere else, because none of them
    /// showed.
    pub(crate) moved: i32,
}

/// How often markings that don't show are put somewhere else.
const MOVES: i32 = 5;

impl Calm {
    /// Everything given back: the outline version 3 draws, which fits.
    const ALL: Calm = Calm {
        body: NARROWEST,
        top: true,
        tall: true,
        bend: i32::MAX,
        tame: [Tame::Plain; 4],
        kind: true,
        moved: 0,
    };
}

/// How much of its own genes a limb wears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tame {
    /// All of them.
    #[default]
    Free,
    /// Those that take it further out or up, not those that take it in.
    Reaching,
    /// None: it goes the way its kind gives.
    Plain,
}

/// The most cells a limb gives beyond what version 3's gave: at first, and
/// where a lopsided body needs the room.
const GIVES: [i32; 2] = [1, 4];

/// The most cells the body's own widest gives: no row moves out past the
/// narrowest of heads then.
const NARROWEST: i32 = 6;

/// How a grown creature fits its frame at rest: what it gave back, how much
/// each limb gave way, the frame, and the box it covers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settled {
    pub(crate) calm: Calm,
    lim: Lim,
    win: Win,
    covers: Box4,
}

/// Fits a grown creature at rest.
pub(crate) fn settle(memo: &mut Memo) -> Settled {
    let grown = memo.grown.expect("a grown creature");
    let first = grown.picks.lim;
    let mut lim = first;
    memo.calm = Calm::default();
    let mut next = keep_reach(memo, lim);
    loop {
        let neutral = next
            .take()
            .unwrap_or_else(|| build_sprite(memo, Mood::Neutral, lim, None, 0));
        let (win, wide, tall) = frame_of(&neutral.bounds);
        if !wide && !tall || memo.calm.kind {
            // A limb, the bend of a lopsided body or the seam under a head may
            // cover the only markings of a creature that has some.
            if grown.picks.marks.is_some()
                && memo.calm.moved < MOVES
                && neutral.markings().is_empty()
            {
                memo.calm.moved += 1;
                continue;
            }
            return Settled {
                calm: memo.calm,
                lim,
                win,
                covers: neutral.bounds,
            };
        }
        if !give(memo, &neutral, wide, first, &mut lim) {
            // About one creature in five hundred is a cell too large even so.
            (memo.calm, lim) = (Calm::ALL, first);
        }
    }
}

/// The fit of a grown creature that has settled, in the poses `only` asks
/// for.
pub(crate) fn fit(memo: &mut Memo, only: Option<Mood>) -> Fit {
    let grown = memo.grown.expect("a grown creature");
    let at = grown.settled.expect("a decoded creature has settled");
    memo.calm = at.calm;
    if only != Some(Mood::Neutral) {
        // The moods carry on what the creature at rest leaves in the memo.
        build_sprite(memo, Mood::Neutral, at.lim, None, 0);
    }
    fit_moods(memo, only, at.lim, at.win, at.covers)
}

/// The limb a part of the group `group` belongs to.
pub(crate) fn limb_of(group: &str) -> Option<Limb> {
    Some(match group {
        "ears" | "horns" | "antlers" | "antennae" | "frills" => Limb::Top,
        "arms" | "wings" => Limb::Arm,
        "legs" => Limb::Leg,
        "tail" => Limb::Tail,
        _ => return None,
    })
}

/// A limb this long outside the body, in cells either way, is one of the
/// things a creature is recognised by.
const LARGE: i32 = 4;

/// Tames the limbs whose own genes took away what their kind is recognised
/// by, measured against the limb without them: a large one may lose a cell
/// of its reach and no more, and what stands on the head stands two rows
/// over the crown between the pair, or it lies on the head like a brim.
/// A limb a cell wide inside its outline that crosses the body at a slant
/// draws a checkerboard on it, and goes the way its kind gives. Returns the
/// creature that comes out, where it was built on the way.
fn keep_reach<'a>(memo: &mut Memo<'a>, lim: Lim) -> Option<Built<'a>> {
    // The bend moves both alike and is left out.
    memo.calm.bend = i32::MAX;
    let free = memo.calm;
    memo.calm.tame = [Tame::Plain; 4];
    let plain = build_sprite(memo, Mood::Neutral, lim, None, 0);
    memo.calm = free;
    for _ in 0..2 {
        let grown = build_sprite(memo, Mood::Neutral, lim, None, 0);
        let mut settled = true;
        for limb in [Limb::Top, Limb::Arm, Limb::Leg, Limb::Tail] {
            let now = &mut memo.calm.tame[limb as usize];
            let (Some(was), Some(is)) = (outside(&plain, limb), outside(&grown, limb)) else {
                continue;
            };
            if *now == Tame::Plain {
                continue;
            }
            let large = was.w >= LARGE || was.h >= LARGE;
            let lost = match limb {
                Limb::Top => is.x1 < was.x1 - 1 || is.y0 > was.y0 + 1,
                _ => is.w < was.w - 1 || is.h < was.h - 1,
            };
            let (few, many) = (checks(&plain, limb), checks(&grown, limb));
            let checked = many > few + 1 || (many > few && many > 3);
            if checked || (limb == Limb::Top && lies_flat(&grown, is)) {
                *now = Tame::Plain;
            } else if large && lost {
                *now = match *now {
                    Tame::Free => Tame::Reaching,
                    _ => Tame::Plain,
                };
            } else {
                continue;
            }
            settled = false;
        }
        if settled {
            memo.calm.bend = 0;
            let bent = memo.grown.is_some_and(|g| g.lopsided.is_some());
            return (!bent).then_some(grown);
        }
    }
    memo.calm.bend = 0;
    None
}

/// The box of what a limb shows beside the body: the right-hand one of a
/// pair, a tail or a wisp whole.
fn outside(b: &Built, limb: Limb) -> Option<Bounds> {
    let parts = &b.ctx.parts;
    let mut m = Mask::new();
    for p in parts.iter().filter(|p| limb_of(p.group) == Some(limb)) {
        if !p.name.ends_with("-l") {
            m.union(&p.mask);
        }
    }
    for i in std::iter::once(b.ctx.head).chain(b.ctx.torso) {
        for c in parts[i].mask.cells() {
            m.unput(c % CW, c / CW);
        }
    }
    m.bounds()
}

/// How often a limb takes part in two by two cells coloured like a
/// checkerboard: two colours, each at two opposite corners.
fn checks(b: &Built, limb: Limb) -> usize {
    let (col, own) = (&b.comp.col, &b.comp.own);
    let mine = |c: usize| {
        let part = b.ctx.parts.get(own[c] as usize);
        part.is_some_and(|p| limb_of(p.group) == Some(limb))
    };
    let cw = CW as usize;
    (0..CELLS - cw - 1)
        .filter(|&c| {
            let four = [c, c + 1, c + cw, c + cw + 1];
            four.iter().all(|&c| own[c] >= 0)
                && col[c] == col[c + cw + 1]
                && col[c + 1] == col[c + cw]
                && col[c] != col[c + 1]
                && four.iter().any(|&c| mine(c))
        })
        .count()
}

/// Whether a pair on top of the head, whose box is `is`, stands less than two
/// rows over the crown between them. Frills run down the sides of a head and
/// are not meant to stand, and a horn on the axis is no pair.
fn lies_flat(b: &Built, is: Bounds) -> bool {
    let kind = b.ctx.g.top.kind;
    if matches!(kind, TopKind::Frills | TopKind::Unicorn | TopKind::None) {
        return false;
    }
    let head = &b.ctx.parts[b.ctx.head].mask;
    let crown = (0..CH).find(|&y| head.has(AX, y)).unwrap_or(0);
    is.y0 > crown - 2
}

/// Takes one step to a smaller creature; false when there is none left.
fn give(memo: &mut Memo, built: &Built, wide: bool, first: Lim, lim: &mut Lim) -> bool {
    let group = if wide {
        widest_group(built)
    } else {
        tallest_group(built)
    };
    let part = match group {
        "body" | "coat" | "eye-mounts" => None,
        "tail" => Some((Limb::Tail, &mut lim.tail, first.tail)),
        "wings" => Some((Limb::Arm, &mut lim.wing, first.wing)),
        "arms" => Some((Limb::Arm, &mut lim.arm, first.arm)),
        "legs" => Some((Limb::Leg, &mut lim.leg, first.leg)),
        _ => Some((Limb::Top, &mut lim.top, first.top)),
    };
    let calm = &mut memo.calm;
    if !wide && !std::mem::replace(&mut calm.tall, true) {
        return true;
    }
    if group == "eye-mounts" && !std::mem::replace(&mut calm.top, true) {
        return true;
    }
    let mut last = None;
    if let Some((limb, now, was)) = part {
        if limb == Limb::Top && !std::mem::replace(&mut calm.top, true) {
            return true;
        }
        // A limb version 3 left off stays off, and one that gives 9 cells is
        // left off ([`Lim`]), so it stops at 8.
        if *now < was + GIVES[0] && *now < 8 {
            *now += 1;
            return true;
        }
        if calm.tame[limb as usize] != Tame::Plain {
            calm.tame[limb as usize] = Tame::Plain;
            return true;
        }
        last = Some((now, was));
    }
    if wide && calm.body < NARROWEST {
        calm.body += 1;
        return true;
    }
    if calm.tame != [Tame::Plain; 4] {
        calm.tame = [Tame::Plain; 4];
        return true;
    }
    if let Some((now, was)) = last {
        if *now < was + GIVES[1] && *now < 8 {
            *now += 1;
            return true;
        }
    }
    let lopsided = memo.grown.and_then(|g| g.lopsided.as_ref());
    let bent = lopsided.is_some_and(|l| {
        let left = |f: &Form| f.amount() - f64::from(calm.bend) >= 0.5;
        l.forms.iter().any(left)
    });
    calm.bend += i32::from(bent);
    bent
}
