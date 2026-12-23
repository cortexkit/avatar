//! The grown forms of everything sewn on as a tube, and of the feet: which
//! genes each kind reads and how far they reach.

use super::genes::{self, Genes};
use super::tubes::{Blob, Reach, TubeForm, TUBE};
use crate::decode::Traits;

const fn reach(len: [f64; 2], width: f64, bend: f64, tip: [f64; 2]) -> Reach {
    Reach {
        len,
        width,
        bend,
        tip,
    }
}

fn ear_reach(kind: &str) -> Reach {
    match kind {
        // An ear never ends in a ball: a pair of balls on a head reads as
        // earmuffs.
        // A round ear closes in a curve of its own, which any other tip would
        // turn into a nub, and one much wider than it is long has corners.
        "round" => reach([0.88, 1.5], 0.2, 0.3, [0.0, 0.0]),
        "cat" => reach([0.7, 1.5], 0.3, 0.5, [-0.3, 0.35]),
        "bunny" => reach([0.6, 1.35], 0.38, 0.7, [-0.8, 0.45]),
        "floppy" => reach([0.65, 1.45], 0.38, 0.5, [-0.6, 0.5]),
        "leaf" => reach([0.7, 1.45], 0.38, 0.55, [0.0, 0.2]),
        "gills" => reach([0.6, 1.6], 0.38, 0.7, [0.0, 0.9]),
        "tentacles" => reach([0.6, 1.4], 0.38, 0.8, [0.0, 0.8]),
        "frill" => reach([0.65, 1.5], 0.35, 0.45, [0.0, 0.25]),
        _ => reach([0.75, 1.25], 0.3, 0.55, [0.0, 0.5]),
    }
}

fn top_reach(kind: &str) -> Reach {
    match kind {
        "nubs" => reach([0.7, 1.7], 0.35, 0.35, [-0.4, 0.35]),
        "horns" => reach([0.65, 1.5], 0.35, 0.6, [0.0, 0.22]),
        // One horn stands on the axis and stays nearly straight.
        "unicorn" => reach([0.8, 1.35], 0.25, 0.14, [0.0, 0.12]),
        "antlers" => reach([0.7, 1.35], 0.3, 0.5, [0.0, 0.3]),
        "antennae" => reach([0.6, 1.5], 0.3, 0.7, [0.0, 0.0]),
        "sprout" => reach([0.6, 1.6], 0.3, 0.5, [0.0, 0.0]),
        _ => reach([0.72, 1.35], 0.3, 0.3, [0.0, 0.3]),
    }
}

fn arm_reach(kind: &str) -> Reach {
    match kind {
        "nub" | "four" => reach([0.6, 1.75], 0.4, 0.75, [-0.75, 1.0]),
        "long" => reach([0.6, 1.35], 0.42, 0.6, [-0.6, 1.0]),
        "wing" => reach([0.7, 1.5], 0.36, 0.5, [0.0, 0.3]),
        _ => reach([0.6, 1.4], 0.38, 0.9, [0.0, 0.8]),
    }
}

fn leg_reach(kind: &str) -> Reach {
    match kind {
        "legs" => reach([0.55, 1.5], 0.38, 0.55, [0.0, 0.8]),
        _ => reach([0.65, 1.4], 0.38, 0.75, [0.0, 0.7]),
    }
}

fn tail_reach(kind: &str) -> Reach {
    match kind {
        "curly" => reach([0.75, 1.35], 0.32, 0.6, [-0.4, 0.9]),
        "long" => reach([0.6, 1.35], 0.36, 0.8, [-0.5, 1.0]),
        // A bushy tail lies back and ends in a soft point. One that stands
        // up long and blunt reads as a finger or worse.
        "bushy" => reach([0.7, 1.12], 0.24, 0.35, [-0.7, 0.0]),
        _ => reach([0.6, 1.5], 0.35, 0.6, [0.0, 0.3]),
    }
}

/// What grows at the head's sides.
#[derive(Clone, Debug)]
pub struct EarForm {
    /// One form for each tube of a side.
    pub tubes: [TubeForm; 3],
    /// How far the ears lean out (positive) or in, in radians.
    pub lean: f64,
    /// How far down the side of the head they are sewn on: added to the
    /// place gene, which runs from 0 to 1.
    pub place: f64,
    /// The lining's length, its width and how far up the ear it starts, as
    /// multiples of the kind's.
    pub inner: [f64; 3],
}

/// What grows on the crown.
#[derive(Clone, Debug)]
pub struct TopForm {
    pub tubes: [TubeForm; 3],
    /// How far apart a pair stands: added to the spread gene, which runs
    /// from 0 to 1.
    pub spread: f64,
    /// Four numbers from -1 to 1 for each tine, loop, leaf or ball.
    pub small: [[f64; 4]; 3],
}

/// One pair of arms.
#[derive(Clone, Copy, Debug)]
pub struct ArmForm {
    pub tube: TubeForm,
    /// How far the arm is turned down (positive) or up from its kind's
    /// rest, in radians.
    pub turn: f64,
    /// Where on its kind's stretch of the body the arm starts: added to the
    /// place gene, which runs from 0 to 1.
    pub place: f64,
}

/// The legs or tentacles a toy stands on.
#[derive(Clone, Debug)]
pub struct LegForm {
    pub tubes: [TubeForm; 3],
    /// How far apart they stand: added to the spread gene.
    pub spread: f64,
    /// How far each pair of tentacles fans out, in radians.
    pub fan: [f64; 3],
}

/// The tail.
#[derive(Clone, Copy, Debug)]
pub struct TailForm {
    pub tube: TubeForm,
    /// How far up (positive) or down the body it is sewn on, as a share of
    /// the body's height, and how far it is turned, in radians.
    pub high: f64,
    pub turn: f64,
    /// A pompom tail's size, as a multiple of the size its traits give it,
    /// and where its cut yarn stands out farther or less far.
    pub ball: f64,
    pub clumps: Blob,
}

/// The feet and their pads. The left foot is the right one's mirror image.
#[derive(Clone, Debug)]
pub struct FootForm {
    pub edge: Blob,
    /// The size, and the height over the width, as multiples of the kind's.
    pub size: f64,
    pub tall: f64,
    /// How far apart the feet are: added to the spread gene.
    pub spread: f64,
    pub pad: Blob,
    /// The pad's width, height, and shift to the side and down, the last two
    /// as shares of the foot.
    pub pad_at: [f64; 4],
    /// Each toe bean's size, and its shift to the side and down.
    pub beans: [[f64; 3]; 3],
}

/// Every form of what is sewn on as a tube or a foot.
#[derive(Clone, Debug)]
pub struct Limbs {
    pub ears: EarForm,
    pub top: TopForm,
    pub stalks: TubeForm,
    pub arms: [ArmForm; 2],
    pub legs: LegForm,
    pub tail: TailForm,
    pub feet: FootForm,
}

/// `v` from -1 to 1 as a factor from 1 - `r` to 1 + `r`.
fn about_1(v: f64, r: f64) -> f64 {
    1.0 + r * v
}

/// Reads the limbs' regions for a toy of the kinds `t` names.
pub fn read(bytes: &[u8; avatar_svg::wild::GENOME_LEN], t: &Traits) -> Limbs {
    let at = |region: usize| Genes::new(bytes, region);
    let three =
        |region: usize, r: Reach| [0, 1, 2].map(|k| TubeForm::read(at(region), k * TUBE, r));
    let ears = at(genes::EARS);
    let top = at(genes::TOP);
    let arms = at(genes::ARMS);
    let legs = at(genes::LEGS);
    let tail = at(genes::TAIL);
    let feet = at(genes::FEET);
    let arm = arm_reach(t.arms.kind);
    let mut leg_tubes = three(genes::LEGS, leg_reach(t.legs.kind));
    if t.legs.kind == "legs" {
        // A leg bends at the knee and its lower half comes back, so that it
        // still stands under the body.
        for f in &mut leg_tubes {
            f.bends = [f.bends[0], 0.3 * f.bends[1] - 0.85 * f.bends[0]];
        }
    }
    let mut ear_tubes = three(genes::EARS, ear_reach(t.ears.kind));
    for f in &mut ear_tubes {
        // An ear much wider at its base than above it reads as a party hat.
        f.widths[0] = 1.0 + 0.3 * (f.widths[0] - 1.0);
        // A hanging ear may curl out at its end but not lift itself up.
        if t.ears.kind == "floppy" {
            f.bends = f.bends.map(|b| b.max(-0.15));
        }
    }
    Limbs {
        ears: EarForm {
            tubes: ear_tubes,
            lean: 0.32 * ears.signed(24),
            place: 0.4 * ears.signed(28),
            inner: [
                about_1(ears.signed(25), 0.2),
                about_1(ears.signed(26), 0.28),
                about_1(ears.signed(27), 0.8),
            ],
        },
        top: TopForm {
            tubes: three(genes::TOP, top_reach(t.top.kind)),
            spread: 0.6 * top.signed(36),
            small: [0, 1, 2].map(|k| [0, 1, 2, 3].map(|j| top.signed(24 + 4 * k + j))),
        },
        stalks: TubeForm::read(
            at(genes::STALKS),
            0,
            reach([0.65, 1.45], 0.32, 0.4, [0.0, 0.0]),
        ),
        arms: [0, 1].map(|k| ArmForm {
            tube: TubeForm::read(arms, k * TUBE, arm),
            turn: match t.arms.kind {
                // What hangs from the shoulder can only be raised.
                "long" | "tentacle" => arms.lin(16 + 2 * k, -0.75, 0.05),
                _ => arms.lin(16 + 2 * k, -0.75, 0.45),
            },
            place: 0.45 * arms.signed(17 + 2 * k),
        }),
        legs: LegForm {
            tubes: leg_tubes,
            spread: 0.5 * legs.signed(24),
            fan: [25, 26, 27].map(|i| 0.28 * legs.signed(i)),
        },
        tail: TailForm {
            tube: TubeForm::read(tail, 0, tail_reach(t.tail.kind)),
            high: 0.1 * tail.signed(8),
            turn: match t.tail.kind {
                "bushy" => tail.lin(9, -0.12, 0.45),
                "curly" => 0.25 * tail.signed(9),
                _ => 0.45 * tail.signed(9),
            },
            ball: about_1(tail.signed(10), 0.3),
            // Bytes 0 to 7 are a tail tube's form; a pompom is no tube.
            clumps: Blob::read(tail, 0, 0.17),
        },
        feet: FootForm {
            edge: Blob::read(feet, 0, 0.2),
            size: about_1(feet.signed(8), 0.24),
            tall: about_1(feet.signed(9), 0.2),
            spread: 0.5 * feet.signed(10),
            pad: Blob::read(feet, 11, 0.24),
            pad_at: [
                about_1(feet.signed(19), 0.22),
                about_1(feet.signed(20), 0.25),
                0.1 * feet.signed(21),
                0.12 * feet.signed(22),
            ],
            beans: [0, 1, 2].map(|k| {
                let i = 23 + 3 * k;
                [
                    about_1(feet.signed(i), 0.3),
                    0.08 * feet.signed(i + 1),
                    0.1 * feet.signed(i + 2),
                ]
            }),
        },
    }
}
