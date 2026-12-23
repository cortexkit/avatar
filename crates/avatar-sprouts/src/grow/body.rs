//! The grown body: version 3's outline, stretched to a width and a height
//! of its own at every height, and everything on it stretched along.
//!
//! The stretch is one smooth map of the whole plane ([`Warp`]), so whatever
//! version 3 lays on the body (its lumps, its skin's marks, its coat) keeps
//! its place on the grown one. Broad genes make the top, the middle and the
//! base wider or narrower, the body taller or squatter, and move its belly
//! up or down; a knot at each of twelve heights adds a shoulder, a waist or
//! a bulge.
//!
//! The face decides how far a body may go. A grown body must hold a face as
//! large as version 3's, with the same features; one that does not is grown
//! again with the band of heights round the face kept from narrowing
//! ([`Hold`]).

use super::{genes, step, Grow};
use crate::body::{Body, Kind, Weld};
use crate::creature::Creature;
use crate::face::{build_face, Face, Kept};
use crate::geometry::Pt;
use crate::maths::{clamp, lerp, max, min, rot, V};
use crate::organs::{lobe_quads, LobeOwn, Lobes};
use crate::reader::Reader;

/// How many knots run down the side.
const KNOTS: usize = 12;
/// The height over the width of a squat body: none gets squatter than this
/// by growing.
const SQUAT: f64 = 0.72;
/// How far a body's height over its width may move from version 3's, as a
/// factor either way.
const SAME: f64 = 1.15;
/// How many heights the stretch across is tabled at.
const ROWS: usize = 64;

/// How far each body kind may be grown from version 3's outline: the broad
/// widths, the height over width, and the knots, each as a share.
struct Reach {
    broad: f64,
    tall: f64,
    knot: f64,
}

fn reach(kind: Kind) -> Reach {
    let (broad, tall, knot) = match kind {
        Kind::Bulb => (0.2, 0.2, 0.13),
        Kind::Seed | Kind::Tuber => (0.22, 0.2, 0.15),
        // Two round lobes and a waist already make a busy outline.
        Kind::Gourd => (0.17, 0.18, 0.1),
        // Round things stay round: deep knots make a ball a pebble.
        Kind::Pumpkin => (0.17, 0.2, 0.07),
        Kind::Berry | Kind::Bush => (0.17, 0.18, 0.05),
        Kind::Rosette => (0.1, 0.12, 0.03),
        Kind::Cone => (0.17, 0.18, 0.08),
        Kind::Column => (0.2, 0.2, 0.17),
        Kind::Taproot => (0.2, 0.2, 0.13),
        Kind::Pod => (0.16, 0.16, 0.08),
    };
    Reach { broad, tall, knot }
}

/// How much of its freedom a body is grown with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// As its genes say.
    Free,
    /// The band of heights round the face may widen but not narrow, and the
    /// body may not get lower.
    Face,
    /// As version 3 draws it: for the rare face that fits nothing else.
    Still,
}

/// The map from version 3's body to the grown one, in the body's own
/// coordinates.
#[derive(Clone, Debug)]
pub(crate) struct Warp {
    /// Version 3's top, bottom, height and half-width.
    top: f64,
    bottom: f64,
    h: f64,
    w: f64,
    /// How much taller the body gets.
    tall: f64,
    /// How far the belly moves down (positive) or up, as a share of the
    /// height.
    belly: f64,
    /// How far the middle of the top rises, as a share of the height.
    crown: f64,
    /// How much wider the body gets at each height, from the top down.
    across: Vec<f64>,
}

impl Warp {
    /// Reads the outline's genes: from the start of the region, the widths
    /// of the top, the middle and the base, the height over width, the
    /// height of the belly and the rise of the crown.
    fn read(gr: &Grow, old: &Body, face: &Face, hold: Hold) -> Self {
        let o = genes::BODY;
        let reach = reach(old.kind);
        let free = if hold == Hold::Still { 0.0 } else { 1.0 };
        // A squat body gets no squatter: its face would fill it, and its
        // arms would reach further than it is wide.
        let squat = old.h / (2.0 * old.w);
        let mut ratio = 1.0 + free * reach.tall * gr.signed(o + 3);
        if squat < SQUAT {
            ratio = max(ratio, 1.0);
        } else {
            ratio = max(ratio, SQUAT / squat);
        }
        let wide = 1.0 / ratio.sqrt();
        let mut tall = ratio.sqrt();
        let mut belly = free * 0.1 * gr.signed(o + 4);
        // Nor does it get a flat top, which makes a bowl of it.
        let mut crown = free * 0.05 * gr.signed(o + 5);
        if squat < 1.1 * SQUAT {
            crown = max(crown, 0.0);
        }
        let broad: [f64; 3] = std::array::from_fn(|i| free * reach.broad * gr.signed(o + i));
        let knots = gr.knots(o + 8, KNOTS);
        let t_of = |y: f64| (y - old.top) / old.h;
        // The band of heights the face takes up, from its brows down.
        let band = [
            t_of(face.ey - face.ry - face.r * 0.9),
            t_of(face.my + face.r * 0.8),
        ];
        if hold == Hold::Face {
            belly = 0.0;
            crown = max(crown, 0.0);
        }
        let mut across: Vec<f64> = (0..=ROWS)
            .map(|i| {
                let t = i as f64 / ROWS as f64;
                let top = 1.0 - step(0.0, 0.55, t);
                let base = step(0.45, 1.0, t);
                let middle = 1.0 - top - base;
                let s = 1.0 + top * broad[0] + middle * broad[1] + base * broad[2];
                // Between two knots the outline eases from one to the next.
                let at = clamp(t * KNOTS as f64 - 0.5, 0.0, KNOTS as f64 - 1.0);
                let k = min(at.floor(), KNOTS as f64 - 2.0);
                let i = k as usize;
                let knot = lerp(knots[i], knots[i + 1], step(0.0, 1.0, at - k));
                wide * s * (1.0 + free * reach.knot * knot)
            })
            .collect();
        // A top wider than anything below it reads as a hat's brim or a
        // mushroom's cap.
        let split = ROWS / 4;
        let below = across[split..ROWS * 4 / 5]
            .iter()
            .fold(0.0, |m: f64, &s| max(m, s));
        for s in &mut across[..split] {
            *s = min(*s, below * 1.05);
        }
        // However the genes add up, the whole body stays about as tall for
        // its width as version 3 draws it: one much narrower or squatter
        // would be another sprout.
        let widest = across
            .iter()
            .enumerate()
            .map(|(i, s)| s * old.hw(old.top + old.h * i as f64 / ROWS as f64))
            .fold(0.0, max);
        let change = tall * old.w / widest;
        let excess = (change / clamp(change, 1.0 / SAME, SAME)).sqrt();
        tall /= excess;
        for s in across.iter_mut() {
            *s *= excess;
        }
        if hold == Hold::Face {
            tall = max(tall, 1.0);
            for (i, s) in across.iter_mut().enumerate() {
                let t = i as f64 / ROWS as f64;
                let near = step(band[0] - 0.14, band[0] - 0.02, t)
                    * (1.0 - step(band[1] + 0.02, band[1] + 0.14, t));
                *s += near * max(0.0, 1.0 - *s);
            }
        }
        Self {
            top: old.top,
            bottom: old.bottom,
            h: old.h,
            w: old.w,
            tall,
            belly,
            crown,
            across,
        }
    }

    /// How much wider the body gets at `t`, from its top (0) to its bottom
    /// (1).
    fn across(&self, t: f64) -> f64 {
        let at = clamp(t, 0.0, 1.0) * ROWS as f64;
        let k = min(at.floor(), ROWS as f64 - 1.0);
        let i = k as usize;
        lerp(self.across[i], self.across[i + 1], at - k)
    }

    /// Where the height `y` goes on the body's axis, below its crown.
    fn height(&self, y: f64) -> f64 {
        let t = (y - self.top) / self.h;
        let moved = if (0.0..=1.0).contains(&t) {
            t + self.belly * 4.0 * t * (1.0 - t)
        } else {
            t
        };
        self.bottom - (1.0 - moved) * self.h * self.tall
    }

    /// Where a point of version 3's body goes.
    pub(crate) fn map(&self, p: V) -> V {
        let t = (p[1] - self.top) / self.h;
        let u = p[0] / (0.8 * self.w);
        let cap = if u.abs() < 1.0 {
            (1.0 - u * u) * (1.0 - u * u)
        } else {
            0.0
        };
        let lift = self.crown * self.h * cap * (1.0 - step(0.0, 0.4, t));
        [p[0] * self.across(t), self.height(p[1]) - lift]
    }
}

/// The grown body, its face and a rosette's lobes, with the map that made
/// them.
pub(crate) struct Grown {
    pub(crate) b: Body,
    pub(crate) f: Face,
    pub(crate) lobes: Option<Lobes>,
    pub(crate) warp: Warp,
}

/// Grows the body of `old`, the sprout version 3 draws, as freely as the
/// face allows.
pub(crate) fn grow_body(r: &Reader<'_>, gr: &Grow, old: &Creature) -> Grown {
    let kept = Kept {
        plan: old.f.plan,
        brow: old.f.brow,
        r: old.f.r,
        cheek: old.f.cheek.is_some(),
        own: super::face::read(gr),
        sure: false,
    };
    let build = |hold: Hold| {
        let warp = Warp::read(gr, &old.b, &old.f, hold);
        let b = warped(gr, &old.b, &warp);
        let lobes = old.lobes.as_ref().map(|x| grow_lobes(gr, x, &warp, &b));
        let quads = lobes.as_ref().map_or(&[][..], |x| x.quads.as_slice());
        let kept = Kept {
            sure: hold == Hold::Still,
            ..kept
        };
        let f = build_face(r, &b, quads, Some(&kept));
        Grown { b, f, lobes, warp }
    };
    let holds = |g: &Grown| {
        g.f.r >= 0.96 * kept.r
            && g.f.plan == kept.plan
            && g.f.brow == kept.brow
            && g.f.cheek.is_some() == kept.cheek
    };
    for hold in [Hold::Free, Hold::Face] {
        let grown = build(hold);
        if holds(&grown) {
            return grown;
        }
    }
    build(Hold::Still)
}

/// Version 3's body `old` taken through `warp`, with what is welded to it.
fn warped(gr: &Grow, old: &Body, warp: &Warp) -> Body {
    let mut b = old.clone();
    // Every third measured point of version 3's outline becomes a control
    // point: closely enough spaced for each knot to show. Its own control
    // points are among them, and keep how sharp they are.
    let pieces = old.half.len() - 1;
    let mut half = Vec::with_capacity(pieces * 2 + 1);
    for i in (0..pieces * old.per).step_by(old.per / 2) {
        let q = warp.map(old.poly[i]);
        // The rim of a bulb's neck stays inside the trunk that grows out of
        // it: once the trunk bends, a wider rim sticks out as a spike.
        let t = (old.poly[i][1] - old.top) / old.h;
        let slim = if old.kind == Kind::Bulb {
            lerp(0.72, 1.0, step(0.0, 0.13, t))
        } else {
            1.0
        };
        half.push(Pt {
            x: q[0] * slim,
            y: q[1],
            t: if i % old.per == 0 {
                old.half[i / old.per].t
            } else {
                None
            },
        });
    }
    let last = old.half[pieces];
    let q = warp.map(last.v());
    half.push(Pt {
        x: q[0],
        y: q[1],
        t: last.t,
    });
    b.reshape(half, 3);
    b.eye = old.eye.map(|y| warp.height(y));
    let band = |b: Option<[f64; 2]>| b.map(|b| b.map(|y| warp.height(y)));
    b.ear = band(old.ear);
    b.arm = band(old.arm);
    b.apex_w = old.apex_w * warp.across(0.06);
    // Deep enough for the body to hide the square foot of the trunk even
    // where its top slopes away.
    b.apex_deep = 0.08 * b.h;
    b.welds = grow_welds(gr, old, warp, b.bottom);
    b.lobes = b
        .welds
        .iter()
        .filter_map(|w| match w {
            Weld::Disc(d) if !old.lobes.is_empty() => Some(*d),
            _ => None,
        })
        .collect();
    b
}

/// What is welded to the body, moved along with it: each lump with a size
/// and a place of its own, the same for the two of a pair, and a curled tip
/// with its own length and curl.
fn grow_welds(gr: &Grow, old: &Body, warp: &Warp, bottom: f64) -> Vec<Weld> {
    let o = genes::LUMPS;
    let mut out: Vec<Weld> = Vec::with_capacity(old.welds.len());
    let mut before: Option<([f64; 3], [f64; 3])> = None;
    let mut lump = 0;
    for weld in &old.welds {
        match weld {
            Weld::Disc(d) => {
                if let Some((from, to)) = before {
                    if from[0] != 0.0 && d[0] == -from[0] && d[1] == from[1] {
                        out.push(Weld::Disc([-to[0], to[1], to[2]]));
                        before = None;
                        continue;
                    }
                }
                let i = o + 8 + 2 * (lump % 28);
                lump += 1;
                // A lump swells more easily than it shrinks: a small one
                // leaves a gap in a berry's edge.
                let size = gr.lin(i, 0.88, 1.24);
                let along = if d[0] == 0.0 { 0.0 } else { gr.signed(i + 1) };
                let q = warp.map([d[0], d[1] + along * d[2] * 0.16]);
                let to = [q[0], q[1], d[2] * size];
                before = Some((*d, to));
                out.push(Weld::Disc(to));
            }
            Weld::Axis(axis) => {
                let root = axis[0];
                let foot = warp.map([root[0], root[1]]);
                let long = gr.lin(o, 0.7, 1.7);
                let curl = gr.signed(o + 1);
                let thick = gr.lin(o + 2, 0.85, 1.3);
                let side = if axis[axis.len() - 1][0] < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let n = axis.len() as f64 - 1.0;
                let grown = axis.iter().enumerate().map(|(i, p)| {
                    // Curls further, or opens, the nearer the tip.
                    let t = i as f64 / n;
                    let v = rot(
                        [(p[0] - root[0]) * long, (p[1] - root[1]) * long],
                        side * curl * 0.6 * t * if old.kind == Kind::Pod { 1.0 } else { -1.0 },
                    );
                    [
                        foot[0] + v[0],
                        min(foot[1] + v[1], bottom - 1.0),
                        p[2] * lerp(1.0, thick, t),
                    ]
                });
                out.push(Weld::Axis(grown.collect()));
            }
        }
    }
    out
}

/// A rosette's lobes on the grown body: each keeps its place round the rim
/// and gets its own length, width and turn.
fn grow_lobes(gr: &Grow, old: &Lobes, warp: &Warp, b: &Body) -> Lobes {
    let o = genes::LUMPS + 8;
    let mut lobes = old.clone();
    lobes.at = old.at.iter().map(|&p| warp.map(p)).collect();
    lobes.own = (0..old.n as usize)
        .map(|j| {
            // A lobe under the body, between the legs, stays short.
            let under = old.at[j][1] > 0.0 - 0.3 * b.h && old.at[j][0].abs() < 0.35 * b.w;
            LobeOwn {
                len: if under {
                    gr.lin(o + 4 * j, 0.4, 0.55)
                } else {
                    gr.lin(o + 4 * j, 0.76, 1.24)
                },
                wide: gr.lin(o + 4 * j + 1, 0.85, 1.18),
                turn: 0.16 * gr.signed(o + 4 * j + 2),
            }
        })
        .collect();
    lobes.quads = lobe_quads(&lobes, b.w);
    lobes
}
