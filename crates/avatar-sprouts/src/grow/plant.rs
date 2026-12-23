//! What grows on the body: every stem, leaf, flower, fruit, thorn and
//! tendril of a plant has a shape of its own.
//!
//! The plant keeps version 3's growth, stretch by stretch and organ by
//! organ, and its kinds of leaf, flower and fruit. Its own shapes move away
//! from what the plant's genes describe by about a third, so that the parts
//! of one plant stay related.
//!
//! The arms carry most of a sprout's gesture. Held out level, both alike,
//! with every leaf at the end, they read as a cheerleader's pompoms. So a
//! pair of arms is raised, held out or left hanging, each arm bends twice
//! and starts at a height of its own, and leaves grow from anywhere along
//! the stretch of stem below their node. The two arms of a pair share most
//! of how they are held and differ a little.

use super::{genes, step, Grow};
use crate::body::{outline_at, Body};
use crate::creature::Creature;
use crate::face::Face;
use crate::growth::{interpret, ShootOwn, Site, SiteName, StemOwn};
use crate::limits::{head_gap, head_has};
use crate::maths::{clamp, lerp, max, min, UP};
use crate::mood::NEUTRAL;
use crate::organs::{organ_item, FlowerOwn, FruitOwn, LeafOwn, TendrilOwn, ThornOwn};

/// How many bytes one organ and one stem have.
const BYTES: usize = 8;

/// How many organs the genome has bytes for: six for the top shoot, eight
/// for each side of the pair and four for the tail. The places are fixed, so
/// that a gene for the top shoot never turns into one for an arm when the
/// top shoot grows a leaf more.
const ORGANS: usize = 26;

/// The most the lower half of a trunk bends, in radians: a short, broad
/// trunk that bends further rolls up into a bun.
pub(crate) const TRUNK: f64 = 0.5;

/// Where a shoot's own shapes start in the plant's lists.
struct Slots {
    /// The first organ on its right and on its left side.
    organs: [usize; 2],
    /// The first stem on either side, and how many a side has.
    stems: [usize; 2],
    count: usize,
}

fn slots(name: SiteName) -> Slots {
    let (organs, stems, count) = match name {
        SiteName::Apex | SiteName::Stalk => ([0, 0], [0, 0], 2),
        SiteName::Ear | SiteName::Arm => ([6, 14], [2, 6], 4),
        SiteName::Tail => ([22, 22], [10, 10], 2),
    };
    Slots {
        organs,
        stems,
        count,
    }
}

/// The shapes of a plant's organs: one of each kind for every place in the
/// list of organs, of which the organ that grows there uses its own kind's.
#[derive(Clone, Debug)]
pub(crate) struct Plant {
    pub(crate) leaves: Vec<LeafOwn>,
    pub(crate) fruit: Vec<FruitOwn>,
    pub(crate) thorns: Vec<ThornOwn>,
    pub(crate) tendrils: Vec<TendrilOwn>,
    /// The flowers of the top shoot, the right side, the left side and the
    /// tail: no shoot has two.
    flowers: Vec<FlowerOwn>,
}

impl Plant {
    pub(crate) fn read(gr: &Grow) -> Self {
        let at = |i: usize| genes::ORGANS + BYTES * i;
        Self {
            leaves: (0..ORGANS)
                .map(|i| {
                    // A short leaf on the top shoot would vanish behind the
                    // flower there.
                    let shortest = if i < 6 { 0.86 } else { 0.68 };
                    leaf(gr, at(i), shortest)
                })
                .collect(),
            fruit: (0..ORGANS).map(|i| fruit(gr, at(i))).collect(),
            thorns: (0..ORGANS).map(|i| thorn(gr, at(i))).collect(),
            tendrils: (0..ORGANS).map(|i| tendril(gr, at(i))).collect(),
            flowers: (0..4)
                .map(|i| flower(gr, genes::FLOWERS + 24 * i))
                .collect(),
        }
    }

    /// The shape of the flower at a place in the list of organs.
    pub(crate) fn flower(&self, slot: usize) -> &FlowerOwn {
        let shoot = match slot {
            0..=5 => 0,
            6..=13 => 1,
            14..=21 => 2,
            _ => 3,
        };
        &self.flowers[shoot]
    }
}

/// One leaf's shape: how it differs from the leaf the plant's own genes
/// describe.
fn leaf(gr: &Grow, o: usize, shortest: f64) -> LeafOwn {
    LeafOwn {
        len: gr.lin(o, shortest, 1.32),
        wide: gr.lin(o + 1, 0.7, 1.3),
        peak: gr.lin(o + 2, 0.62, 1.5),
        bend: 0.55 * gr.signed(o + 3),
        twist: 0.6 * gr.signed(o + 4),
        depth: gr.lin(o + 5, 0.55, 1.5),
        turn: 0.34 * gr.signed(o + 6),
        lop: 0.24 * gr.signed(o + 7),
    }
}

/// One fruit's: its size, its stalk, how it hangs and five knots round it.
fn fruit(gr: &Grow, o: usize) -> FruitOwn {
    FruitOwn {
        size: gr.lin(o, 0.82, 1.24),
        stalk: gr.lin(o + 1, 0.6, 3.0),
        turn: 0.5 * gr.signed(o + 2),
        edge: Some(std::array::from_fn(|i| 0.13 * gr.signed(o + 3 + i))),
    }
}

fn thorn(gr: &Grow, o: usize) -> ThornOwn {
    ThornOwn {
        len: gr.lin(o, 0.7, 1.45),
        wide: gr.lin(o + 1, 0.8, 1.35),
        hook: 0.35 * gr.signed(o + 2),
        turn: 0.4 * gr.signed(o + 3),
    }
}

fn tendril(gr: &Grow, o: usize) -> TendrilOwn {
    TendrilOwn {
        size: gr.lin(o, 0.72, 1.4),
        coil: gr.lin(o + 1, 0.6, 1.3),
        early: 0.5 * gr.signed(o + 2),
        sway: 0.22 * gr.signed(o + 3),
        turn: 0.45 * gr.signed(o + 4),
    }
}

fn flower(gr: &Grow, o: usize) -> FlowerOwn {
    FlowerOwn {
        size: gr.lin(o, 0.86, 1.18),
        centre: gr.lin(o + 1, 0.8, 1.22),
        phase: gr.lin(o + 2, 0.0, 1.0),
        flare: gr.lin(o + 3, 0.8, 1.25),
        turn: 0.3 * gr.signed(o + 4),
        petals: (0..19)
            .map(|i| {
                let b = gr.byte(o + 5 + i);
                let half = |v: u8| f64::from(v) / 7.5 - 1.0;
                [1.0 + 0.17 * half(b >> 4), 1.0 + 0.2 * half(b & 15)]
            })
            .collect(),
    }
}

/// How far a stem of each shoot may go from what its genes describe.
struct StemReach {
    raise: f64,
    len: [f64; 2],
    bend: [f64; 2],
    foot: [f64; 2],
    middle: [f64; 2],
    tip: [f64; 2],
}

fn stem_reach(s: &Site, main: bool) -> StemReach {
    let arm = StemReach {
        raise: 0.4,
        len: [0.8, 1.35],
        bend: [0.95, 1.15],
        foot: [0.8, 1.2],
        middle: [0.75, 1.5],
        tip: [0.8, 1.7],
    };
    if !main {
        return StemReach {
            raise: 0.4,
            len: [0.75, 1.35],
            bend: [0.7, 0.8],
            ..arm
        };
    }
    match s.name {
        // A cactus arm is as thick as a leg: it bends little.
        SiteName::Arm if s.cactus => StemReach {
            raise: 0.22,
            len: [0.86, 1.22],
            bend: [0.3, 0.3],
            foot: [0.85, 1.1],
            middle: [0.85, 1.16],
            tip: [0.8, 1.15],
        },
        SiteName::Arm => arm,
        SiteName::Ear => StemReach {
            raise: 0.25,
            len: [0.8, 1.4],
            bend: [0.5, 0.8],
            ..arm
        },
        // The trunk flows out of the body's own top.
        SiteName::Apex => StemReach {
            raise: 0.12,
            len: [0.8, 1.3],
            bend: [0.4, 0.6],
            foot: [0.95, 1.1],
            ..arm
        },
        SiteName::Stalk => StemReach {
            raise: 0.3,
            len: [0.8, 1.6],
            bend: [0.6, 0.9],
            foot: [0.8, 1.15],
            middle: [0.75, 1.2],
            tip: [0.8, 1.5],
        },
        SiteName::Tail => StemReach {
            raise: 0.35,
            len: [0.8, 1.4],
            bend: [0.9, 1.1],
            ..arm
        },
    }
}

fn stem(gr: &Grow, o: usize, r: &StemReach) -> StemOwn {
    StemOwn {
        raise: r.raise * gr.signed(o),
        len: gr.lin(o + 1, r.len[0], r.len[1]),
        bend: [r.bend[0] * gr.signed(o + 2), r.bend[1] * gr.signed(o + 3)],
        wide: [
            gr.lin(o + 4, r.foot[0], r.foot[1]),
            gr.lin(o + 5, r.middle[0], r.middle[1]),
            gr.lin(o + 6, r.tip[0], r.tip[1]),
        ],
    }
}

/// How far below its node each organ of the string `s` grows, for organs
/// whose genes start at `first`. A flower or a fruit, and the branch that
/// bears one, stays at its node, held out from the body as version 3 holds
/// it.
fn below(gr: &Grow, s: &str, first: usize) -> Vec<f64> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut stretches = 0;
    let mut depth = 0;
    for (i, &c) in bytes.iter().enumerate() {
        match c {
            b'I' if depth == 0 => stretches += 1,
            b'[' => depth += 1,
            b']' => depth -= 1,
            b'L' | b'U' | b'K' | b'T' | b'C' => {
                let slot = (first + out.len()) % ORGANS;
                // The first stretch starts inside the body.
                let most = if stretches < 2 { 0.35 } else { 0.95 };
                let alone = i >= 2 && bytes[i - 2] == b'[' && matches!(c, b'L' | b'T' | b'C');
                out.push(if alone {
                    most * gr.unit(genes::BELOW + slot)
                } else {
                    0.0
                });
            }
            _ => {}
        }
    }
    out
}

/// Gives every shoot the shapes of its stems and the place of its organs in
/// the plant's list, and holds the arms.
pub(crate) fn shape_shoots(gr: &Grow, sites: &mut [Site], b: &Body, f: &Face) {
    for s in sites.iter_mut() {
        let slots = slots(s.name);
        let mut stems = slots.stems.map(|first| {
            (0..slots.count)
                .map(|i| {
                    stem(
                        gr,
                        genes::STEMS + BYTES * (first + i),
                        &stem_reach(s, i == 0),
                    )
                })
                .collect::<Vec<_>>()
        });
        if s.name == SiteName::Arm && !s.cactus {
            hold_arms(gr, s, &mut stems, b, f);
        }
        if s.name == SiteName::Apex {
            // A trunk leaves the body straight up and bends to where it
            // leans only above it: tipped at its very foot, one corner of
            // the foot would stick out of the body as a spike.
            let lean = asin_of(s.dir[0]);
            s.dir = UP;
            s.lead += b.apex_deep - 5.0;
            let foot = max(stems[0][0].wide[0], stems[1][0].wide[0]);
            s.w0 = min(s.w0, 1.8 * b.hw(s.root[1]) / foot);
            for stems in stems.iter_mut() {
                let trunk = &mut stems[0];
                trunk.bend[0] = clamp(trunk.bend[0] + lean - trunk.raise, -TRUNK, TRUNK);
                trunk.raise = 0.0;
            }
        }
        s.own = Some(ShootOwn {
            stems,
            organs: slots.organs,
            below: slots.organs.map(|first| below(gr, &s.string, first)),
        });
    }
}

/// The angle whose sine is `x`, for the small angles a trunk leans at.
fn asin_of(x: f64) -> f64 {
    x + x * x * x / 6.0
}

/// How a pair of arms is held: raised, held out or hanging, each a little
/// its own way and from a height of its own on the flank. Raised arms may
/// reach as high as the head.
fn hold_arms(gr: &Grow, s: &mut Site, stems: &mut [Vec<StemOwn>; 2], b: &Body, f: &Face) {
    let o = genes::ARMS;
    // Arms hang less steeply than they rise, and less still from low on the
    // body: straight down they would lie on the legs.
    let raise = gr.signed(o);
    let room = clamp((b.bottom - s.root[1]) / (0.7 * b.w), 0.2, 1.0);
    // Where broad arms run out of the foot of a squat body, the three
    // together make a hat with its brim. There the arms are slimmer, start
    // higher and do not hang.
    let slim = step(0.68, 0.98, b.h / (2.0 * b.w));
    let raise = if raise < 0.0 { 0.6 * room * slim } else { 1.0 } * raise;
    for stems in stems.iter_mut() {
        stems[0].raise += raise;
    }
    s.w0 *= lerp(0.66, 1.0, slim);
    let depth = 0.5 * s.w0;
    let y = s.root[1];
    let root = |gene: usize| {
        let y = min(
            max(y + 0.07 * b.h * gr.signed(gene), f.ey + 0.5 * f.ry),
            b.bottom - lerp(0.36, 0.2, slim) * b.h,
        );
        let at = outline_at(b, y);
        [at.p[0] - at.n[0] * depth, at.p[1] - at.n[1] * depth]
    };
    s.root = root(o + 1);
    let left = root(o + 2);
    s.root_l = Some([-left[0], left[1]]);
    let up = step(-0.1, 0.8, raise);
    s.ceil = lerp(s.ceil, b.top - 0.1 * b.h, up);
    s.stem_ceil = s.stem_ceil.map(|y| lerp(y, b.top + 0.1 * b.h, up));
    s.reach += 0.08 * b.w;
}

/// Turns each arm that runs over the body or close along it back outwards
/// until all of it shows and its end stands clear: a stem drawn over a body
/// of its own colour is lost, and its leaves hang on nothing. A cactus arm
/// is held out further before it turns up instead.
pub(crate) fn free_arms(c: &mut Creature) {
    let m = c.mood(NEUTRAL);
    for index in 0..c.s.len() {
        if !c.s[index].pair {
            continue;
        }
        if c.s[index].cactus {
            // The gap between each arm and the body, from where it turns up.
            let gap = |c: &Creature| {
                [1.0, -1.0]
                    .into_iter()
                    .flat_map(|sign| interpret(&c.hb, &c.s[index], sign, &m).axes.remove(0).pts)
                    .filter(|p| p[1] < c.s[index].root[1] - 0.9 * p[2])
                    .map(|p| head_gap(c, p[0], p[1]) - p[2] / 2.0)
                    .fold(f64::INFINITY, min)
            };
            for _ in 0..8 {
                if gap(c) > 0.13 * c.b.w {
                    break;
                }
                // It sets out further, and more level, before it turns up.
                c.s[index].lead += 0.05 * c.b.w;
                let own = c.s[index].own.as_mut().expect("a grown shoot");
                for stem in own.stems.iter_mut().filter_map(|s| s.first_mut()) {
                    stem.raise = 0.7 * stem.raise - 0.05;
                }
            }
            continue;
        }
        for (side, sign) in [(0, 1.0), (1, -1.0)] {
            for attempt in 0..9 {
                let grown = interpret(&c.hb, &c.s[index], sign, &m);
                let pts = &grown.axes[0].pts;
                // Once an arm is out of the body it stays out.
                let hidden = pts
                    .iter()
                    .skip_while(|p| head_has(c, p[0], p[1]))
                    .any(|p| head_gap(c, p[0], p[1]) < 0.3 * p[2] && p[2] < 0.8 * pts[0][2]);
                let out = pts.iter().filter(|p| !head_has(c, p[0], p[1])).count();
                let tip = pts[pts.len() - 1];
                let far = head_gap(c, tip[0], tip[1]) > 0.24 * c.b.w;
                if far && !hidden && 3 * out >= 2 * pts.len() {
                    break;
                }
                let own = c.s[index].own.as_mut().expect("a grown shoot");
                let stem = &mut own.stems[side][0];
                stem.raise *= 0.75;
                stem.bend = stem.bend.map(|b| 0.75 * b);
                if !far {
                    stem.len = min(1.18 * stem.len, 2.4);
                    // Under a head that overhangs it, an arm that is held
                    // out level still ends in its shadow: it hangs clear.
                    if attempt >= 4 {
                        stem.raise = max(stem.raise - 0.16, -0.6);
                    }
                }
            }
        }
    }
}

/// Brings out each leaf of a pair that is a third or more behind the body: it
/// grows nearer its node, further out along the stem, and where that is not
/// enough it turns away from the body. An arm whose leaves are all hidden
/// is a bare stick.
pub(crate) fn show_leaves(c: &mut Creature) {
    let m = c.mood(NEUTRAL);
    let hides = |c: &Creature, index: usize, sign: f64, organ: usize| {
        let grown = interpret(&c.hb, &c.s[index], sign, &m);
        let bx = organ_item(c, &grown.organs[organ], &m)
            .bx()
            .expect("an organ has a box");
        // Of 25 points spread over the leaf's box, how many the body covers.
        let covered = (0..25)
            .filter(|k| {
                let along = |i: usize| (i as f64 + 0.5) / 5.0;
                let x = lerp(bx[0], bx[2], along(k % 5));
                let y = lerp(bx[1], bx[3], along(k / 5));
                head_has(c, x, y)
            })
            .count();
        covered > 8
    };
    for index in 0..c.s.len() {
        if !c.s[index].pair || c.s[index].cactus {
            continue;
        }
        let kinds: Vec<char> = interpret(&c.hb, &c.s[index], 1.0, &m)
            .organs
            .iter()
            .map(|o| o.kind)
            .collect();
        for (side, sign) in [(0, 1.0), (1, -1.0)] {
            for organ in (0..kinds.len()).filter(|&i| kinds[i] == 'L') {
                if !hides(c, index, sign, organ) {
                    continue;
                }
                let own = c.s[index].own.as_mut().expect("a grown shoot");
                let slot = (own.organs[side] + organ) % ORGANS;
                own.below[side][organ] *= 0.4;
                if !hides(c, index, sign, organ) {
                    continue;
                }
                let own = c.s[index].own.as_mut().expect("a grown shoot");
                own.below[side][organ] = 0.0;
                let turn = c.plant.as_ref().expect("a grown plant").leaves[slot].turn;
                for more in [0.0, 0.4, -0.4, 0.8, -0.8, 1.2, -1.2] {
                    let plant = c.plant.as_mut().expect("a grown plant");
                    plant.leaves[slot].turn = turn + more;
                    if !hides(c, index, sign, organ) {
                        break;
                    }
                    let plant = c.plant.as_mut().expect("a grown plant");
                    plant.leaves[slot].turn = turn;
                }
            }
        }
    }
}

/// Straightens a tail until everything it bears hangs outside its foot. A
/// leaf that curls in under the body shows between the legs.
pub(crate) fn free_tail(c: &mut Creature) {
    let m = c.mood(NEUTRAL);
    let Some(index) = c.s.iter().position(|s| s.name == SiteName::Tail) else {
        return;
    };
    let foot = c.s[index].root[0];
    let side = if foot < 0.0 { -1.0 } else { 1.0 };
    for _ in 0..8 {
        let grown = interpret(&c.hb, &c.s[index], 1.0, &m);
        let inside = grown.organs.iter().any(|o| {
            let bx = organ_item(c, o, &m).bx().expect("an organ has a box");
            side * ((bx[0] + bx[2]) / 2.0 - foot) < 0.1 * c.b.w
        });
        if !inside {
            return;
        }
        let own = c.s[index].own.as_mut().expect("a grown shoot");
        for stem in own.stems.iter_mut().flatten() {
            stem.raise *= 0.6;
            stem.bend = stem.bend.map(|b| 0.6 * b);
        }
        let first = own.organs[0];
        if let Some(plant) = c.plant.as_mut() {
            for leaf in plant.leaves[first..].iter_mut() {
                leaf.turn *= 0.6;
                leaf.bend *= 0.6;
            }
            for t in plant.tendrils[first..].iter_mut() {
                t.turn *= 0.6;
            }
        }
    }
}
