//! Fitting a grown critter into its frame.
//!
//! Version 3's critter of the same genome fits, so a grown one that does not
//! has grown out of the frame somewhere. That part gives back what it grew,
//! then a limb gives a cell or two, and last the lopsided form gives a cell.
//! No part is left off that version 3 draws, and the body, which carries the
//! face, never shrinks.

use avatar_svg::Mood;

use crate::body::Limb;
use crate::fit::{fit_moods, frame_of, tallest_group, widest_group, Fit};
use crate::grow::lopsided::Form;
use crate::sprite::{build_sprite, Built, Lim, Memo};

/// What a grown creature has given back to fit its frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Calm {
    /// How many cells short of the widest a body may be its rows stop
    /// moving out.
    pub(crate) body: i32,
    /// What stands on the head is no taller than its kind's own.
    pub(crate) top: bool,
    /// Cells taken off every lopsided form.
    pub(crate) bend: i32,
    /// The limbs that go the way their kinds give, without genes of their
    /// own, by [`Limb`].
    pub(crate) plain: [bool; 4],
}

/// The most cells a limb gives beyond what version 3's gave: at first, and
/// where a lopsided body needs the room.
const GIVES: [i32; 2] = [2, 4];

/// The most cells the body's own widest gives: no row moves out past the
/// narrowest of heads then.
const NARROWEST: i32 = 6;

pub(crate) fn fit(memo: &mut Memo, only: Option<Mood>) -> Fit {
    let picks = &memo.grown.expect("a grown creature").picks;
    let first = picks.lim;
    let mut lim = first;
    memo.calm = Calm::default();
    loop {
        let neutral = build_sprite(memo, Mood::Neutral, lim, None, 0);
        let (win, wide, tall) = frame_of(&neutral.bounds);
        if !wide && !tall || !give(memo, &neutral, wide, first, &mut lim) {
            return fit_moods(memo, only, lim, win, neutral.bounds);
        }
    }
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
    let mut last = None;
    if let Some((limb, now, was)) = part {
        if limb == Limb::Top && !std::mem::replace(&mut calm.top, true) {
            return true;
        }
        // A limb version 3 left off stays off, and 9 would leave one off.
        if *now < was + GIVES[0] && *now < 8 {
            *now += 1;
            return true;
        }
        if !std::mem::replace(&mut calm.plain[limb as usize], true) {
            return true;
        }
        last = Some((now, was));
    }
    if wide && calm.body < NARROWEST {
        calm.body += 1;
        return true;
    }
    if calm.plain != [true; 4] {
        calm.plain = [true; 4];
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
