//! The finished geometry of a version 4 robot's parts, for a builder that
//! makes solids of them.
//!
//! Everything is at rest, in the neutral mood, in pre-fit robot units and in
//! the frame of the part it belongs to: the head's for what stands on it or
//! at its sides, the upper body's for the arms, the neck and a nozzle, the
//! ground's for the rest of the running gear and the cable.

use crate::arms::ArmPose;
use crate::body::neck_parts;
use crate::gear::{ankle_of, multi_parts, pogo_spring, to_g, under, Shape};
use crate::grow::limbs::{arm_parts, hand_parts, ArmParts, HandParts, Limbs};
use crate::grow::running::GearShape as Grown;
use crate::grow::shapes::{curve, outline, Bolt, Disc, Spring, Stem, Turned};
use crate::grow::stand::{self, foot_parts, FootParts, LegParts, Rod};
use crate::kit::{max, P2};
use crate::parts::{
    arrow_pts, cable_geom, ear_parts, fork_ends, mast_collar, mast_geom, mast_halves, pipe_parts,
    plug_parts, stand, winding, wound_pts, EarParts, Stand, COIL_W, DISH_LAMP, FORK_W, MAST_W,
    PRONG_W,
};
use crate::robot::{PartKind, Robot};
use crate::Mood;

/// The finished geometry of every grown part of a version 4 robot, beside
/// the placements and kinds the rest of the layout gives.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownLayout {
    /// The neck, absent on a pod and on a neck that is flush.
    pub neck: Option<GrownNeck>,
    /// The arms, left then right.
    pub arms: [Option<GrownArm>; 2],
    /// The running gear.
    pub gear: GrownGear,
    /// The masts on the head, in the order of
    /// [`TopLayout::masts`](super::TopLayout::masts).
    pub masts: Vec<GrownMast>,
    /// The fittings at the head's sides, in the order of
    /// [`SideLayout::fittings`](super::SideLayout::fittings).
    pub sides: Vec<GrownSide>,
    /// The cable or pipe behind.
    pub back: Option<GrownBack>,
}

/// A neck: only what its kind is made of is there.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownNeck {
    /// Its turned stages, their axes pointing up.
    pub stages: Vec<Turned>,
    /// Whether the stages are rubber rather than metal.
    pub rubber: bool,
    /// The heights of the seams turned into it, as places along the axis of
    /// its first stage.
    pub grooves: Vec<f64>,
    /// Its balls, from the lowest up.
    pub balls: Vec<Disc>,
    /// Its spring.
    pub spring: Option<Spring>,
}

/// An arm and its hand.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownArm {
    /// The part from the shoulder to the elbow; all of a stub or a hose.
    pub upper: Stem,
    /// The part from the elbow to the wrist, absent on a stub and a hose.
    pub lower: Option<Stem>,
    /// Whether the lower part is bare metal that slides in the upper one.
    pub sliding: bool,
    /// How many ribs divide a hose, evenly along its points; 0 for an arm
    /// that is no hose.
    pub ribs: u32,
    /// The bands round the upper part and round the lower part: each a
    /// short line along the arm with the half-width it stands out to.
    pub bands: [Vec<Stem>; 2],
    /// The joint at the shoulder.
    pub shoulder: Bolt,
    /// The joint at the elbow, or the collar a telescope slides out of.
    pub elbow: Option<Bolt>,
    /// The ball at the wrist.
    pub wrist: Option<Disc>,
    /// The hand.
    pub hand: GrownHand,
}

/// A hand: only what its kind is made of is there.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct GrownHand {
    /// A mitt's outline, or the outline of the plate a clamp's fingers come
    /// out of.
    pub palm: Option<Vec<[f64; 2]>>,
    /// Where the seam round a mitt's cuff starts and ends.
    pub cuff: Option<[[f64; 2]; 2]>,
    /// The fingers or prongs.
    pub fingers: Vec<GrownFinger>,
    /// The rod a fork or a sucker stands on.
    pub handle: Option<Stem>,
    /// A sucker's cup, its axis pointing away from the wrist.
    pub cup: Option<Turned>,
    /// A ball hand.
    pub ball: Option<Disc>,
    /// A magnet's horseshoe, and the bare tips at its two ends.
    pub magnet: Option<(Stem, [Stem; 2])>,
}

/// A finger of a hand.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownFinger {
    /// Its line from the root to the tip.
    pub line: Stem,
    /// The knob at its tip.
    pub knob: Option<Disc>,
    /// Whether it closes when the hand grips.
    pub closes: bool,
}

/// The running gear.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum GrownGear {
    /// Legs, in the order of
    /// [`GearLayout::supports`](super::GearLayout::supports).
    Legs(Vec<GrownLeg>),
    /// Two track pods seen from their ends, left then right.
    #[non_exhaustive]
    Treads {
        /// What joins the pods to the hull.
        carriage: GrownCarriage,
        /// The pods' closed outlines.
        pods: [Vec<[f64; 2]>; 2],
        /// How far apart their lugs are.
        lug_gap: f64,
    },
    /// One track seen from the side.
    #[non_exhaustive]
    Track {
        /// What joins the track to the hull.
        carriage: GrownCarriage,
        /// The belt's outer outline.
        belt: Vec<[f64; 2]>,
        /// The belt's inner outline, whose points match the outer one's.
        inner: Vec<[f64; 2]>,
        /// The wheels it runs round, in the order of the wheels among
        /// [`GearLayout::supports`](super::GearLayout::supports).
        wheels: Vec<Disc>,
        /// How far apart its lugs are.
        lug_gap: f64,
    },
    /// Two wheels seen from their treads, left then right.
    #[non_exhaustive]
    Wheels {
        /// The axle and the post up to the hull.
        carriage: GrownCarriage,
        /// The tyres, their axes pointing away from the robot and starting
        /// at the wheels' middles.
        tyres: [Turned; 2],
        /// The radius of a hub. The drawing sees these wheels from their
        /// treads, so what is on their faces is only here.
        hub: f64,
        /// How many spokes a hub has, and half their thickness.
        spokes: (u32, f64),
        /// How far apart their lugs are, along the tread.
        lug_gap: f64,
    },
    /// Two wheels turned to face the front, left then right.
    #[non_exhaustive]
    Discs {
        /// The axle and the post up to the hull.
        carriage: GrownCarriage,
        /// The tyres.
        tyres: [Disc; 2],
        /// The radius of a hub.
        hub: f64,
        /// The holes round each hub.
        holes: [Vec<Disc>; 2],
        /// How wide the tyres are, which the drawing cannot show: a multiple
        /// of a plain wheel's width.
        tyre_width: f64,
    },
    /// One wheel in a fork, turned to face the front.
    #[non_exhaustive]
    Mono {
        /// The tyre.
        tyre: Disc,
        /// The radius of the hub.
        hub: f64,
        /// The two prongs of the fork, from the hull to the axle.
        fork: [Stem; 2],
        /// The radius of the bolt on the axle.
        bolt: f64,
        /// How wide the tyre is, as for [`GrownGear::Discs`].
        tyre_width: f64,
    },
    /// One ball under a bar.
    #[non_exhaustive]
    Ball {
        /// The ball.
        ball: Disc,
        /// The line of the band round it: a painted one, or a narrow groove.
        band: Stem,
        /// Whether the band is painted.
        painted: bool,
        /// The bar across its top, under the hull.
        bar: Stem,
    },
    /// A nozzle or an emitter the robot hovers on, in the upper body's
    /// frame.
    #[non_exhaustive]
    Hover {
        /// The nozzle, its axis pointing down.
        nozzle: Turned,
        /// The lip round its outlet.
        lip: Option<Turned>,
        /// A jet's flame, its axis pointing down.
        flame: Option<Turned>,
        /// An emitter's rings of light: each one's height, half-width and
        /// half-height.
        rings: Vec<[f64; 3]>,
    },
}

/// What joins wheels or tracks to the hull.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownCarriage {
    /// The axle or beam between the two sides.
    pub axle: Option<Stem>,
    /// The post from the axle or the track up to the hull.
    pub post: Option<Stem>,
    /// The outline of the plate that lies over a track.
    pub plate: Option<Vec<[f64; 2]>>,
}

/// One leg and its foot. Only what its kind is made of is there.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownLeg {
    /// Its straight parts, each with whether it is painted rather than bare
    /// metal.
    pub parts: Vec<(Stem, bool)>,
    /// The bolt at its knee.
    pub knee: Option<Bolt>,
    /// Its spring.
    pub spring: Option<Spring>,
    /// A hose, and how many ribs divide it, evenly along its points.
    pub hose: Option<(Stem, u32)>,
    /// Its foot.
    pub foot: GrownFoot,
}

/// A foot standing on the ground, in the ground's frame.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum GrownFoot {
    /// A metal dome: its closed outline, flat on the ground.
    Dome(Vec<[f64; 2]>),
    /// A painted block.
    Block(Vec<[f64; 2]>),
    /// A metal pad and, on a deep one, the line of its rubber sole.
    Pad(Vec<[f64; 2]>, Option<Stem>),
    /// A rubber cup.
    Sucker(Vec<[f64; 2]>),
    /// Metal toes and the ball they come out of.
    Toes(Vec<Stem>, Disc),
    /// A metal ball.
    Ball(Disc),
    /// A rubber roller and the radius of its metal hub.
    Roller(Disc, f64),
}

/// A mast, a zigzag, a coil or a fitting on a stem.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct GrownMast {
    /// The collar it stands in.
    pub collar: Option<Vec<[f64; 2]>>,
    /// Its line from the head up; absent on a coil, a bulb and a beacon.
    pub line: Option<Stem>,
    /// A coil.
    pub coil: Option<Spring>,
    /// What it ends in or carries.
    pub end: GrownEnd,
}

/// What a mast ends in or carries.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum GrownEnd {
    /// Nothing.
    Bare,
    /// A lamp.
    Ball(Disc),
    /// The two prongs of a fork.
    Fork([Stem; 2]),
    /// The three corners of an arrow head: one side, the point, the other
    /// side.
    Arrow([[f64; 2]; 3]),
    /// A ring, and half the thickness of its wire.
    Ring(Disc, f64),
    /// A dish: its bowl, whose axis points from its back to the way it
    /// looks, the stem of its lamp and the lamp.
    Dish(Turned, Stem, Disc),
    /// A bulb in a socket.
    Bulb {
        /// The socket, its axis pointing up the mast.
        socket: Turned,
        /// The glass.
        glass: Disc,
    },
    /// A beacon's dome on its base plate, both with their axes pointing up
    /// the mast.
    Beacon {
        /// The dome.
        dome: Turned,
        /// The plate.
        plate: Turned,
    },
}

/// A fitting bolted to one side of the head.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum GrownSide {
    /// A bolt: its stages from the head outwards, their axes pointing out.
    Bolts(Vec<Turned>),
    /// A rod with a ball on its end.
    Rod(Stem, Disc),
    /// A horn, its axis pointing out, and the half-width and half-height of
    /// the glass in its mouth.
    Horn(Turned, [f64; 2]),
    /// A knob, its axis pointing out, and how many slots are cut along it
    /// on the side one sees.
    Knob(Turned, u32),
    /// A flat, painted fin.
    Fin(Vec<[f64; 2]>),
}

/// What trails behind.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum GrownBack {
    /// A cable, in the ground's frame.
    #[non_exhaustive]
    Cable {
        /// Its line from the hull to the plug.
        line: Stem,
        /// The plug, its axis pointing along the cable.
        plug: Turned,
        /// The plug's two prongs.
        prongs: [Stem; 2],
    },
    /// An exhaust pipe, in the head's frame.
    #[non_exhaustive]
    Pipe {
        /// Its bent line from the head to the outlet.
        line: Stem,
        /// The cap across its outlet, from edge to edge.
        cap: Stem,
    },
}

fn rod_stem((ends, w): Rod) -> Stem {
    Stem::even(&ends, w)
}

/// A turned part whose axis points up from (0, `y`) or down from it.
fn upright(y: f64, up: bool, corners: &[crate::geom::Cp]) -> Turned {
    Turned::of([0.0, y], [0.0, if up { -1.0 } else { 1.0 }], corners)
}

/// The turned part whose outline is one cubic and the straight line that
/// closes it.
fn turned_cubic(base: P2, axis: P2, [a, c1, c2, b]: [P2; 4]) -> Turned {
    Turned::of(base, axis, &sharp(&cubic([a, c1, c2, b], 16)))
}

/// Points along a cubic, ends included.
fn cubic([a, c1, c2, b]: [P2; 4], n: u32) -> Vec<P2> {
    (0..=n)
        .map(|i| {
            let t = f64::from(i) / f64::from(n);
            let u = 1.0 - t;
            [0, 1].map(|k| {
                u * u * u * a[k]
                    + 3.0 * u * u * t * c1[k]
                    + 3.0 * u * t * t * c2[k]
                    + t * t * t * b[k]
            })
        })
        .collect()
}

/// Corners that are not rounded.
fn sharp(points: &[P2]) -> Vec<crate::geom::Cp> {
    points
        .iter()
        .map(|p| crate::geom::cp(p[0], p[1], 0.0))
        .collect()
}

impl GrownLayout {
    /// The finished geometry of robot `c`, or `None` when it is not grown.
    pub(super) fn new(c: &Robot) -> Option<Self> {
        let limbs = c.arms.grown.as_deref();
        let shape = c.gear.grown.as_deref()?;
        let pose = c.pose(Mood::Neutral);
        let mut arms = [None, None];
        let mut back = None;
        let md = c.mood(Mood::Neutral);
        for part in &c.parts {
            match part.kind {
                PartKind::Arm(side) => {
                    arms[usize::from(side > 0.0)] =
                        limbs.map(|g| arm(c, side, g, pose.arm(side), md.grip));
                }
                PartKind::Cable => {
                    let g = cable_geom(c, md, pose);
                    let parts = plug_parts(c, &g);
                    back = Some(GrownBack::Cable {
                        line: curve(g.a, g.ctl, g.tip, parts.cable_w, 12),
                        plug: Turned::of(g.tip, g.u, &parts.body),
                        prongs: parts.prongs.map(|p| Stem::even(&p, PRONG_W)),
                    });
                }
                PartKind::Pipe => {
                    back = c.pipe.as_ref().map(|pipe| {
                        let parts = pipe_parts(pipe);
                        GrownBack::Pipe {
                            line: Stem::even(&parts.line, parts.w),
                            cap: Stem::even(&parts.cap, parts.cap_w),
                        }
                    });
                }
                _ => {}
            }
        }
        let sides = c
            .parts
            .iter()
            .filter_map(|part| {
                let PartKind::Ear(side) = part.kind else {
                    return None;
                };
                let (s, g) = (c.sides.as_ref()?, c.side_shape.as_ref()?);
                Some(fitting(
                    side,
                    [side * s.x_on(side), s.y],
                    ear_parts(side, s, g),
                ))
            })
            .collect();
        Some(Self {
            neck: neck(c),
            arms,
            gear: gear(c, shape),
            masts: (0..c.masts.len()).map(|i| mast(c, i)).collect(),
            sides,
            back,
        })
    }
}

fn neck(c: &Robot) -> Option<GrownNeck> {
    let n = c.neck.as_ref().filter(|n| n.kind != "flush")?;
    let shape = n.shape.as_ref()?;
    let y = [c.body_top + 3.0, c.head_y - 3.0];
    let mut parts = neck_parts(n.kind, y, n.w, shape);
    // The neck stands under the middle of the head.
    let x = c.head_x;
    if let Some(s) = &mut parts.spring {
        for end in &mut s.ends {
            end[0] += x;
        }
    }
    Some(GrownNeck {
        stages: parts
            .stages
            .iter()
            .map(|pts| {
                let mut stage = upright(y[0], true, pts);
                stage.base[0] += x;
                stage
            })
            .collect(),
        rubber: parts.rubber,
        grooves: parts.rings.iter().map(|r| y[0] - r[0][1]).collect(),
        balls: parts
            .balls
            .iter()
            .map(|&([bx, by], r)| Disc::new(([bx + x, by], r)))
            .collect(),
        spring: parts.spring,
    })
}

fn arm(c: &Robot, side: f64, g: &Limbs, q: &ArmPose, grip: f64) -> GrownArm {
    let a = &c.arms;
    let ArmParts {
        upper,
        lower,
        hose,
        bands,
        elbow,
        wrist,
        shoulder,
    } = arm_parts(a, &g.arm, q);
    let kind = if side < 0.0 { a.hand_l } else { a.hand };
    let ribs = hose.map_or(0, |h| h.ribs);
    let band = |part: usize| {
        bands
            .iter()
            .filter(|b| b.part == part)
            .map(|b| Stem::even(&b.line, b.w))
            .collect()
    };
    let hose = hose.map(|h| curve(h.from, h.bend, h.to, h.w, 2 * h.ribs));
    GrownArm {
        upper: upper
            .map(|t| t.stem())
            .or(hose)
            .expect("an arm has an upper part or a hose"),
        lower: lower.map(|t| t.stem()),
        sliding: a.style == "telescope",
        ribs,
        bands: [band(0), band(1)],
        shoulder: Bolt::new(&shoulder),
        elbow: elbow.as_ref().map(Bolt::new),
        wrist: wrist.map(Disc::new),
        hand: hand(q, hand_parts(kind, q.t, q.u, a.hs, grip, &g.hand)),
    }
}

fn hand(q: &ArmPose, h: HandParts) -> GrownHand {
    GrownHand {
        palm: h.mitt.or(h.palm).map(|pts| outline(&pts)),
        cuff: h.cuff,
        fingers: h
            .fingers
            .iter()
            .map(|f| GrownFinger {
                line: Stem::even(&f.line, f.w),
                knob: f.knob.map(Disc::new),
                closes: f.closes,
            })
            .collect(),
        handle: h.handle.map(rod_stem),
        cup: h.cup.map(|pts| Turned::of(q.t, q.u, &pts)),
        ball: h.ball.map(Disc::new),
        magnet: h.magnet.map(|m| {
            (
                Stem::even(&m.line, m.w),
                m.tips.map(|t| Stem::even(&t, m.w)),
            )
        }),
    }
}

fn mast(c: &Robot, i: usize) -> GrownMast {
    let m = &c.masts[i];
    let md = c.mood(Mood::Neutral);
    let g = mast_geom(c, m, md);
    let stem = |end: P2| Some(Stem::even(&[g.b, end], MAST_W));
    let tip = |t: P2, u: P2| match c.tip {
        "ball" => GrownEnd::Ball(Disc::new((t, c.tip_r))),
        "fork" => GrownEnd::Fork(fork_ends(c, t, u).map(|end| Stem::even(&[t, end], FORK_W))),
        "arrow" => GrownEnd::Arrow(arrow_pts(c, t, u)),
        _ => GrownEnd::Bare,
    };
    let mut coil = None;
    let (line, end) = match stand(c, m, &g, md) {
        None if m.kind == "rod" => {
            let [a, b] = mast_halves(m, &g);
            let half = |w: f64| w / 2.0;
            let line = Stem {
                points: vec![a.a, a.b, b.b],
                half_widths: vec![half(a.w[0]), half(b.w[0]), half(b.w[2])],
            };
            (Some(line), tip(g.t, g.u2))
        }
        None => {
            let wound = m.kind == "coil";
            let pts = wound_pts(c, wound, &g);
            let end = pts[pts.len() - 1];
            let line = if wound {
                let (swing, runs) = winding(c, true);
                coil = Some(Spring {
                    ends: [g.b, end],
                    swing,
                    runs,
                    half_width: COIL_W / 2.0,
                });
                None
            } else {
                Some(Stem::even(&pts, MAST_W))
            };
            (line, tip(end, g.u1))
        }
        Some(Stand::Loop { end, ring }) => {
            (stem(end), GrownEnd::Ring(Disc::new(ring), MAST_W / 2.0))
        }
        Some(Stand::Dish {
            end,
            face,
            r,
            back,
            lamp,
        }) => {
            // The bowl's outline is one quadratic from rim to rim.
            let a = crate::geom::place(end, face, -r, 0.0);
            let b = crate::geom::place(end, face, r, 0.0);
            let rim: Vec<P2> = (0..=16)
                .map(|i| crate::geom::quad_at(a, back, b, f64::from(i) / 16.0))
                .collect();
            let bowl = Turned::of(end, face, &sharp(&rim));
            let feed = crate::geom::place(end, face, 0.0, -r * 0.3);
            (
                stem(end),
                GrownEnd::Dish(
                    bowl,
                    Stem::even(&[feed, lamp], 2.0),
                    Disc::new((lamp, DISH_LAMP)),
                ),
            )
        }
        Some(Stand::Bulb { socket, glass }) => (
            None,
            GrownEnd::Bulb {
                socket: Turned::of(g.b, g.u1, &sharp(&socket)),
                glass: Disc::new(glass),
            },
        ),
        Some(Stand::Beacon { dome, plate }) => (
            None,
            GrownEnd::Beacon {
                dome: turned_cubic(g.b, g.u1, dome),
                plate: Turned::of(g.b, g.u1, &sharp(&plate)),
            },
        ),
    };
    GrownMast {
        collar: mast_collar(c, i).map(|pts| outline(&pts)),
        line,
        coil,
        end,
    }
}

fn fitting(side: f64, mount: P2, ear: EarParts) -> GrownSide {
    let turned = |pts: &[crate::geom::Cp]| Turned::of(mount, [side, 0.0], pts);
    match ear {
        EarParts::Bolts(stages) => GrownSide::Bolts(stages.iter().map(|s| turned(s)).collect()),
        EarParts::Rod(rod, ball) => GrownSide::Rod(rod.stem(), Disc::new(ball)),
        EarParts::Horn(pts, _, glass) => GrownSide::Horn(turned(&pts), glass),
        EarParts::Knob(pts, slots) => GrownSide::Knob(turned(&pts), slots.len() as u32),
        EarParts::Fin(pts) => GrownSide::Fin(outline(&pts)),
    }
}

fn foot(kind: &str, ankle: P2, ah: f64, fs: f64, g: &Grown) -> GrownFoot {
    match foot_parts(kind, [ankle[0], ankle[1] + ah], fs, g) {
        FootParts::Dome(edge) => GrownFoot::Dome(cubic(edge, 16)),
        FootParts::Block(pts) => GrownFoot::Block(outline(&pts)),
        FootParts::Toes { lines, w, joint } => GrownFoot::Toes(
            lines.iter().map(|l| Stem::even(l, w)).collect(),
            Disc::new(joint),
        ),
        FootParts::Ball(at, r) => GrownFoot::Ball(Disc::new((at, r))),
        FootParts::Roller(at, r, hub) => GrownFoot::Roller(Disc::new((at, r)), hub),
        FootParts::Sucker(pts) => GrownFoot::Sucker(outline(&pts)),
        FootParts::Pad(pts, sole) => {
            GrownFoot::Pad(outline(&pts), sole.map(|l| Stem::even(&l, stand::SOLE)))
        }
    }
}

/// A leg that is only its foot so far.
fn on(foot: GrownFoot) -> GrownLeg {
    GrownLeg {
        parts: Vec::new(),
        knee: None,
        spring: None,
        hose: None,
        foot,
    }
}

fn jointed(leg: &LegParts, foot: GrownFoot) -> GrownLeg {
    GrownLeg {
        parts: leg
            .parts
            .iter()
            .map(|(t, paint)| (t.stem(), *paint))
            .collect(),
        knee: Some(Bolt::new(&leg.knee)),
        ..on(foot)
    }
}

/// The running gear of robot `c`, grown as `g` says. The legs are placed as
/// [`GearLayout`](super::GearLayout) places them.
fn gear(c: &Robot, g: &Grown) -> GrownGear {
    let pose = c.pose(Mood::Neutral);
    let gear = &c.gear;
    let gs = Some(g);
    let sc = c.scale;
    let hip = |x: f64| to_g(pose, under(c, x));
    let kind = gear.foot_kind;
    let carriage = || {
        let parts = gear.carriage(c, pose);
        GrownCarriage {
            axle: parts.axle.map(rod_stem),
            post: parts.post.map(rod_stem),
            plate: parts.plate.map(|pts| outline(&pts)),
        }
    };
    let both = [-1.0, 1.0];
    match &gear.shape {
        Shape::Legs {
            ah,
            hx,
            fx,
            lm,
            rest,
            l,
            amp,
        } => GrownGear::Legs(
            both.map(|side| {
                let base = hip(side * hx);
                let a = ankle_of(base, side * fx, *ah, l * 0.995);
                let foot = foot(kind, a, *ah, gear.fs, g);
                match gear.kind {
                    "biped" => {
                        let (e, t) =
                            crate::arms::joint2(base, a, l / 2.0, l / 2.0, |e| side * e[0]);
                        jointed(&stand::leg_parts(*lm, sc, base, e, t, g), foot)
                    }
                    "piston" => {
                        let [thin, cylinder] = stand::piston_parts(base, a, lm.w, *rest, gs);
                        GrownLeg {
                            parts: vec![(rod_stem(thin), false), (rod_stem(cylinder), true)],
                            ..on(foot)
                        }
                    }
                    _ => GrownLeg {
                        spring: Some(stand::leg_spring(base, a, *amp, sc, gs)),
                        ..on(foot)
                    },
                }
            })
            .into(),
        ),
        Shape::Tripod {
            ah,
            jk,
            lw,
            hx,
            fx,
            l,
        } => {
            let mut legs = both
                .map(|side| {
                    let base = hip(side * hx);
                    let a = ankle_of(base, side * fx, *ah, l * 0.995);
                    let (e, t) = crate::arms::joint2(base, a, l / 2.0, l / 2.0, |e| side * e[0]);
                    let lm = crate::gear::Limb {
                        build: "rod",
                        w: *lw,
                        joint: *jk,
                    };
                    let foot = foot(kind, a, *ah, gear.fs * 0.9, g);
                    jointed(&stand::leg_parts(lm, sc, base, e, t, g), foot)
                })
                .to_vec();
            let base = to_g(pose, [0.0, -1.0]);
            let a = ankle_of(base, base[0] * 0.5, *ah, gear.rise - ah + 6.0);
            legs.push(GrownLeg {
                parts: vec![(Stem::even(&[base, a], lw * 1.5), false)],
                ..on(foot(kind, a, *ah, gear.fs, g))
            });
            GrownGear::Legs(legs)
        }
        Shape::Multi { legs, lw, jk, tip } => GrownGear::Legs(
            legs.iter()
                .flat_map(|leg| both.map(|side| (side, leg)))
                .map(|(side, leg)| {
                    let (base, _, e, t) = multi_parts(pose, side, leg);
                    let foot = if *tip {
                        GrownFoot::Pad(outline(&stand::splayed_pad(t, sc, gs)), None)
                    } else {
                        GrownFoot::Ball(Disc::new(([t[0], t[1] + 0.5], 3.3 * sc)))
                    };
                    jointed(&stand::splayed_parts(*lw, *jk, base, e, t, g), foot)
                })
                .collect(),
        ),
        Shape::Pogo { ah, amp, n, l } => {
            let base = to_g(pose, [0.0, -1.0]);
            let a = ankle_of(base, base[0] * 0.4, *ah, *l);
            GrownGear::Legs(vec![GrownLeg {
                spring: Some(pogo_spring(base, a, *n, *amp, sc)),
                ..on(foot(kind, a, *ah, gear.fs * 1.15, g))
            }])
        }
        Shape::Hoses { w, legs, .. } => GrownGear::Legs(
            legs.iter()
                .flat_map(|leg| both.map(|side| (side, leg)))
                .map(|(side, [hx, fx])| {
                    let base = hip(side * hx);
                    let a = [side * fx, -7.0 * sc];
                    let ribs = stand::hose_ribs(gs);
                    let bend = [base[0] + side * 2.0, a[1] - 1.0];
                    GrownLeg {
                        hose: Some((curve(base, bend, a, *w, 2 * ribs), ribs)),
                        ..on(GrownFoot::Sucker(outline(&stand::hose_cup(a, sc))))
                    }
                })
                .collect(),
        ),
        Shape::Treads { th, tw, tx, gap } => GrownGear::Treads {
            carriage: carriage(),
            pods: both.map(|side| outline(&stand::pod_pts(side * tx - tw / 2.0, *th, *tw, gs))),
            lug_gap: stand::lug_gap(*gap, gs),
        },
        Shape::Track {
            th,
            tw,
            wheels,
            wr,
            gap,
        } => {
            let [belt, inner] = stand::belt_pts(*th, *tw, gs);
            GrownGear::Track {
                carriage: carriage(),
                belt: crate::geom::poly_sample(&belt, super::HULL_CORNER_STEPS),
                inner: crate::geom::poly_sample(&inner, super::HULL_CORNER_STEPS),
                wheels: stand::track_wheels(*th, *tw, *wheels, *wr, gs)
                    .into_iter()
                    .map(Disc::new)
                    .collect(),
                lug_gap: stand::lug_gap(*gap, gs),
            }
        }
        Shape::Wheels { r, tw, wx, gap } => GrownGear::Wheels {
            carriage: carriage(),
            tyres: both.map(|side| {
                let pts = stand::tyre_pts(side * wx - tw / 2.0, *r, *tw);
                Turned::of([side * wx, -r], [side, 0.0], &pts)
            }),
            hub: r * g.hub,
            spokes: stand::spokes(*r, g),
            lug_gap: stand::lug_gap(*gap, gs),
        },
        Shape::Discs { r, wx, spokes } => {
            let tyres = both.map(|side| Disc::new(([side * wx, -r], *r)));
            GrownGear::Discs {
                carriage: carriage(),
                tyres,
                hub: r * g.hub,
                holes: tyres.map(|t| {
                    stand::wheel_holes(t.centre, *r, *spokes, gs)
                        .into_iter()
                        .map(Disc::new)
                        .collect()
                }),
                tyre_width: g.tyre,
            }
        }
        Shape::Mono { r, hx, band } => {
            let fork = gear.fork(c, *r, *hx, pose);
            let round = Disc::new(([0.0, -r], *r));
            if gear.kind == "ball" {
                let ([a, bend, b], w) = stand::ball_band(*r, gs);
                GrownGear::Ball {
                    ball: round,
                    band: curve(a, bend, b, if *band { w } else { 1.6 }, 8),
                    painted: *band,
                    bar: rod_stem(fork[0]),
                }
            } else {
                GrownGear::Mono {
                    tyre: round,
                    hub: r * g.hub,
                    fork: [fork[0], fork[1]].map(rod_stem),
                    bolt: max(3.4, r * 0.2),
                    tyre_width: g.tyre,
                }
            }
        }
        Shape::Hover {
            top,
            bot,
            nh,
            rings,
        } => {
            let thrust = c.mood(Mood::Neutral).thrust;
            let jet = gear.kind == "jet";
            let mount = under(c, *top)[1];
            let corner = if jet { 1.5 } else { 2.0 };
            let [fw, fl] = g.flame;
            let len = thrust * gear.rise * 0.62 * fl;
            let flame = (jet && len > 2.0).then(|| {
                let [root, bend, tip] = stand::flame_edge(*bot, *nh, len, fw);
                let right: Vec<P2> = (0..=8)
                    .map(|i| crate::geom::quad_at(root, bend, tip, f64::from(i) / 8.0))
                    .collect();
                let left = right.iter().rev().skip(1).map(|p| [-p[0], p[1]]);
                let edge: Vec<P2> = right.iter().copied().chain(left).collect();
                upright(mount, false, &sharp(&edge))
            });
            GrownGear::Hover {
                nozzle: upright(
                    mount,
                    false,
                    &stand::nozzle_pts(*top, *bot, mount, *nh, corner),
                ),
                lip: stand::skirt_pts(*bot, *nh, gs).map(|pts| upright(mount, false, &pts)),
                flame,
                rings: stand::light_rings(*bot, *nh, thrust, *rings),
            }
        }
    }
}
