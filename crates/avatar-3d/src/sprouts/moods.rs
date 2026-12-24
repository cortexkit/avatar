//! A Sprout's mood postures: the bone offsets that carry the rest creature
//! to the 2D drawing of each mood, and the breeze its idle sends through
//! its stems and leaves.
//!
//! # The body
//!
//! The 2D moves the body as a whole ([`avatar_sprouts::layout::MoodPose`]):
//! it squashes it by `(sx, sy)` and tips it by `tilt` degrees clockwise on
//! the page about its bottom on the axis (the pivot), then shifts it
//! sideways and raises it. `body`, whose joint lies on the floor under the
//! axis, takes all four: its scale is `(sx, sy, sx)` (depth as width), its
//! turn `tilt` about −z, and its offset `P + d − R·S·P`, `P` the pivot and
//! `d` the shift and lift, so the pivot lands where the 2D puts it. `root`
//! never moves in a mood, so the support spans it carries stay on the
//! floor; the legs, skinned from `body` at the hip to `root` at the ankle,
//! stretch to follow, as the 2D's knees bend.
//!
//! The 2D turns no head: the face's attitude is the gaze its eyes are drawn
//! with and the body's tilt, so `head` keeps its rest.
//!
//! # The plant
//!
//! The 2D grows the plant again for every mood, in the rest frame (where
//! the neutral mood draws the body), and then moves it with the body. Each
//! bone of the plant is given a target in the rest frame: a point its joint
//! goes to, a turn in the plane and a uniform scale. Its offset is the
//! difference between that target and where its parent's own target
//! carries it, so every bone's joint lands on its target exactly (up to
//! the floor rule) and the body's move carries the lot:
//!
//! - a stem's, welded axis's or flower stalk's bone goes to the same share
//!   of the mood's axis as of the rest axis, turned as the axis turns from
//!   it to the next bone;
//! - a leaf's base bone goes to the mood's leaf base and turns as the leaf's
//!   heading does; on a simple blade it is scaled uniformly by the mood's
//!   blade length over the rest length (the 2D's perk), and a hand leaf's
//!   second bone goes to 45% along the mood's midrib and turns as the
//!   chord from there to the tip does;
//! - a simple blade's midrib is cut into spans
//!   ([`super::organs::blade_splits`]), each carried by a pair of fold
//!   bones, so the blade bends as the 2D bends its midrib by mood: each
//!   bone lays its span of the rest midrib along the same span of the
//!   mood's, turned as the span's chord turns, scaled as it lengthens and
//!   placed so the two spans share their middle; then it flattens its half
//!   of the span ([`flattened`]) and turns it forward about the span's rest
//!   chord, toward the other half, until the span's widest point (whose
//!   cup has already brought its edge toward the viewer) shows the mood's
//!   half-width (the 2D's shut). A blade whose fold bones a reduction
//!   merged turns on its base bone as its midrib's chord does. The halves of
//!   a grown blade have an edge each, and its midrib bows: each half folds
//!   along the lines its own edge is drawn with, and turns and moves by what
//!   brings its edge and its midrib nearest to the mood's ([`fitted_fold`]);
//! - a pinnate leaf's rachis bones go to the same shares of the mood's
//!   rachis as of the rest one, each turned as the rachis turns from it to
//!   the next, as a stem's do;
//! - a leaflet's or a needle's bone goes to its mood base, turns with it and
//!   is scaled by its mood length, so the leaflets open and the needles
//!   spread as the 2D draws them; a leaflet the mood draws narrower (the 2D
//!   folds leaflets shut for the night) is also flattened and rolls about
//!   its own heading until its front view is that narrow ([`rolled`]), as a
//!   fan leaf the mood closes does; a crozier's four bones go to the same
//!   shares of the mood's coil, each turned as the coil turns there;
//! - a petal hinge, where the mood draws petals, sets its petal where the
//!   mood draws it: at its base, turned to the mood's petal heading and
//!   scaled by the mood's petal length, so the ring opens and closes about
//!   the flower's own centre, and flattened and rolled about its own
//!   heading where the mood draws it narrower than that. The
//!   flower's centre disc has no bone and follows its stem, so the ring is
//!   drawn toward it until it lies within half the ring's hole of it: the
//!   flower holds together where the 2D lifts a flower from its node more
//!   or less than at rest. Where the mood draws the flower as a bud, the petals close along the flower's
//!   heading: each turns to lie along the bud, its base on the line across
//!   the bud's base and its tip on the bud's tip, scaled to reach it, so
//!   the closed petals, seen from the front, fill the bud the 2D draws (a
//!   petal is about half as wide for its length as the bud, so their bases
//!   spread across the bud's base by [`BUD_SPREAD`] times the difference).
//!   A bud continues its stem where an open flower turns its face to the
//!   viewer, so the petals close along the heading rather than toward the
//!   viewer about the face's own axis; the turn and the closing are one
//!   offset, so they blend together. The flower's centre, which has no
//!   bone, stays where its stem carries it, and the 2D bud's two sepals
//!   have no 3D counterpart on a flower open at rest;
//! - a grown flower has a bone where it sits, which its heads' centres and
//!   petal hinges hang on: it goes to where the mood's flower sits and turns
//!   as the flower's heading does. The stalk between the stem and the flower
//!   stretches from one's bone to the other's, because some moods hang a
//!   flower on the other side of its stem or lift it clear of the ground.
//!   Where the mood draws a bud, the flower's round centre goes inside it;
//! - a fruit's bone goes to the mood's fruit base and turns as the fruit
//!   hangs; a tendril's turns as its first stroke does;
//! - a coat site's bone is scaled uniformly about the site by the mood's
//!   coat length over the rest length, except for fuzz, which keeps its
//!   rest length.
//!
//! A shoot whose mood growth does not match its rest growth axis for axis
//! and organ for organ keeps its rest posture in that mood.
//!
//! # The breeze
//!
//! The idle sways every stem chain the same way about z, each bone 0.06 of
//! a cycle after the one below it: [`MAIN_SWAY`] degrees on a shoot's own
//! axis, [`BRANCH_SWAY`] on a branch, [`STALK_SWAY`] on a stem that holds a
//! flower and [`WELDED_SWAY`] on a welded axis, whose weld a larger sway
//! would tear. Leaves flutter on their base bones, fruit swings and
//! tendrils sway.

use avatar_small_robots::MOODS;
use avatar_sprouts::layout::{
    Blade, Coat, Layout, Lens, Organ, OrganKind, OrganShape, Point, Shoot, Version,
};
use avatar_svg::wild::math::{atan2, cos, sin};
use avatar_svg::Mood;

use super::organs::{along, blade_splits, flower_seat, CROZIER_AT, HAND_BONE_AT, RACHIS_AT};
use super::plan::{BoneReq, Class, Parent};
use super::rig::{nearest_fraction, span_at, Fate};
use super::shoots::{arclengths, bone_at, ShootReqs};
use super::SCALE;
use crate::motion::math::{q_from_axis_angle, q_to_euler, DEG, V3};
use crate::motion::{BoneOffset, IdleExtra, TrackPath};

/// How far across a bud's base the closed petals' bases spread, as a share
/// of how much narrower than the bud one petal scaled to its length is: the
/// spread that best fills the bud's outline with the petals' own.
pub const BUD_SPREAD: f64 = 1.35;

/// Where along a closed bud the round centre of its flower goes, over the
/// bud's length, and how much of the bud's width there it takes up at most.
const BUD_MIDDLE: f64 = 0.45;
const BUD_ROOM: f64 = 0.8;

/// The breeze's sway of a shoot's own axis, in degrees.
pub const MAIN_SWAY: f64 = 1.6;
/// The breeze's sway of a branch, in degrees.
pub const BRANCH_SWAY: f64 = 2.2;
/// The breeze's sway of a stem holding a flower, in degrees.
pub const STALK_SWAY: f64 = 3.0;
/// The breeze's sway of a welded axis, in degrees.
pub const WELDED_SWAY: f64 = 0.5;
/// The breeze's period, in seconds.
pub const BREEZE_PERIOD: f64 = 3.6;
/// How much of a cycle each stem bone sways after the one below it.
pub const BREEZE_LAG: f64 = 0.06;

/// What a requested bone stands for, for its mood targets.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    /// Moves only with its parent.
    Rigid,
    /// A stem chain's bone at share `at` of its axis, the next bone (or the
    /// tip) at `next`.
    Stem {
        shoot: usize,
        axis: usize,
        at: f64,
        next: f64,
    },
    Leaf {
        shoot: usize,
        organ: usize,
    },
    /// The bone 45% along a hand leaf.
    Hand {
        shoot: usize,
        organ: usize,
    },
    Fold {
        shoot: usize,
        organ: usize,
        right: bool,
        /// The span of the midrib its pair carries.
        segment: usize,
    },
    Leaflet {
        shoot: usize,
        organ: usize,
        k: usize,
    },
    /// Bone `k` along a pinnate leaf's rachis.
    Rachis {
        shoot: usize,
        organ: usize,
        k: usize,
    },
    Needle {
        shoot: usize,
        organ: usize,
        k: usize,
    },
    Coil {
        shoot: usize,
        organ: usize,
        k: usize,
    },
    Petal {
        shoot: usize,
        organ: usize,
        head: usize,
        k: usize,
    },
    /// A grown flower.
    Flower {
        shoot: usize,
        organ: usize,
    },
    Fruit {
        shoot: usize,
        organ: usize,
    },
    Tendril {
        shoot: usize,
        organ: usize,
    },
    Coat,
}

/// What the mood postures are worked out from.
pub(super) struct Input<'a> {
    pub layout: &'a Layout,
    pub reqs: &'a [BoneReq],
    pub fate: &'a [Fate],
    pub bone_of: &'a [usize],
    pub shoot_reqs: &'a [ShootReqs],
    pub rest_shoots: &'a [Shoot],
    /// Each coat site's bone request.
    pub coat_reqs: &'a [usize],
    pub rest_coat: Option<&'a Coat>,
    /// The body's bone.
    pub body: usize,
    /// The canvas x of the mirror axis and y of the floor.
    pub axis: f64,
    pub ground: f64,
    /// How far a blade's cup brings its edge toward the viewer, as a share
    /// of its half-width.
    pub leaf_cup: f64,
    /// How far a petal's cup brings its edge toward the viewer, as a share
    /// of its half-width.
    pub petal_cup: f64,
    /// A thin sheet's depth either side of its middle, as a share of its
    /// half-width.
    pub sheet: f64,
    /// The leaves, by shoot and organ, that serve as hands and so have a
    /// second bone 45% along.
    pub hands: Vec<(usize, usize)>,
}

/// A similarity of the plane in canvas units (y down): the point `j` goes
/// to `p`, and everything turns by `d` radians clockwise on the page and
/// scales by `k` about it.
#[derive(Clone, Copy, Debug)]
struct Similar {
    j: [f64; 2],
    p: [f64; 2],
    d: f64,
    k: f64,
}

const IDENTITY: Similar = Similar {
    j: [0.0, 0.0],
    p: [0.0, 0.0],
    d: 0.0,
    k: 1.0,
};

/// `v` turned by `a` radians clockwise on the page (y down).
fn turned(v: [f64; 2], a: f64) -> [f64; 2] {
    let (s, c) = (sin(a), cos(a));
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

impl Similar {
    fn apply(&self, x: [f64; 2]) -> [f64; 2] {
        let v = turned([x[0] - self.j[0], x[1] - self.j[1]], self.d);
        [self.p[0] + self.k * v[0], self.p[1] + self.k * v[1]]
    }

    /// The point that this similarity carries to `x`.
    fn invert(&self, x: [f64; 2]) -> [f64; 2] {
        let v = turned([x[0] - self.p[0], x[1] - self.p[1]], -self.d);
        [self.j[0] + v[0] / self.k, self.j[1] + v[1] / self.k]
    }
}

fn pt(p: Point) -> [f64; 2] {
    [p.0, p.1]
}

/// The heading of a vector, in radians clockwise on the page.
fn angle(v: [f64; 2]) -> f64 {
    atan2(v[1], v[0])
}

/// `a − b` brought within a half turn either way.
fn turn_between(a: f64, b: f64) -> f64 {
    let tau = 2.0 * std::f64::consts::PI;
    let mut d = a - b;
    while d > std::f64::consts::PI {
        d -= tau;
    }
    while d <= -std::f64::consts::PI {
        d += tau;
    }
    d
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn norm(v: [f64; 2]) -> f64 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

/// The arccosine of `x`, through the portable arctangent.
fn acos(x: f64) -> f64 {
    let x = x.clamp(-1.0, 1.0);
    atan2((1.0 - x * x).sqrt(), x)
}

/// The points of a polyline from its tube.
fn spine(points: &[Point]) -> Vec<[f64; 2]> {
    points.iter().map(|p| pt(*p)).collect()
}

/// The point at share `f` of a polyline and its heading from there to
/// share `next`.
fn at_share(points: &[[f64; 2]], f: f64, next: f64) -> ([f64; 2], f64) {
    let a = along(points, f);
    let b = along(points, next.max(f + 1e-3).min(1.0));
    let d = sub(b, a);
    let heading = if norm(d) > 0.0 {
        angle(d)
    } else if points.len() >= 2 {
        angle(sub(points[points.len() - 1], points[0]))
    } else {
        0.0
    };
    (a, heading)
}

/// A crozier's coil as one polyline: its runs joined.
fn coil_spine(shape: &OrganShape, base: Point) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    if let OrganShape::Crozier(c) = shape {
        for run in &c.runs {
            for p in &run.points {
                if out.last() != Some(&pt(*p)) {
                    out.push(pt(*p));
                }
            }
        }
    }
    if out.is_empty() {
        out.push(pt(base));
    }
    out
}

/// The heading an organ grows along, as its shape gives it.
fn direction(o: &Organ) -> [f64; 2] {
    let d = match &o.shape {
        OrganShape::Blade(b) => b.direction,
        OrganShape::Leaflets(l) => l.direction,
        OrganShape::Fan(f) => f.direction,
        OrganShape::Needles(n) => n.direction,
        OrganShape::Crozier(c) => c.direction,
        OrganShape::Flower(f) => f.direction,
        OrganShape::Fruit(f) => f.direction,
        OrganShape::Tendril(line) if line.points.len() >= 2 => {
            return sub(pt(line.points[1]), pt(line.points[0]));
        }
        _ => o.heading,
    };
    pt(d)
}

/// Whether a mood grew a shoot as its rest growth is: the same axes and
/// the same organs in the same kinds and shapes.
fn same_growth(rest: &Shoot, mood: &Shoot) -> bool {
    rest.axes.len() == mood.axes.len()
        && rest.organs.len() == mood.organs.len()
        && rest.axes.iter().zip(&mood.axes).all(|(a, b)| {
            a.tube.points.len() >= 2 && b.tube.points.len() >= 2 && a.parent == b.parent
        })
        && rest.organs.iter().zip(&mood.organs).all(|(a, b)| {
            a.kind == b.kind && std::mem::discriminant(&a.shape) == std::mem::discriminant(&b.shape)
        })
}

/// Each request's role.
fn roles(input: &Input) -> Vec<Role> {
    let mut roles = vec![Role::Rigid; input.reqs.len()];
    for (si, sr) in input.shoot_reqs.iter().enumerate() {
        let shoot = &input.rest_shoots[si];
        for (ai, chain) in sr.axes.iter().enumerate() {
            let points = spine(&shoot.axes[ai].tube.points);
            let length = arclengths(&points).last().copied().unwrap_or(0.0);
            let at = bone_at(length);
            for (k, &r) in chain.iter().enumerate() {
                roles[r] = Role::Stem {
                    shoot: si,
                    axis: ai,
                    at: at[k.min(at.len() - 1)],
                    next: at.get(k + 1).copied().unwrap_or(1.0),
                };
            }
        }
        for (oi, list) in sr.organs.iter().enumerate() {
            let organ = &shoot.organs[oi];
            let (mut leaflet, mut heads) = (0, Vec::new());
            for &r in list {
                roles[r] = match input.reqs[r].class {
                    Class::Leaf => Role::Leaf {
                        shoot: si,
                        organ: oi,
                    },
                    Class::LeafHand => Role::Hand {
                        shoot: si,
                        organ: oi,
                    },
                    Class::Fold { segment } => Role::Fold {
                        shoot: si,
                        organ: oi,
                        right: input.reqs[r].name.ends_with(".R"),
                        segment,
                    },
                    Class::Leaflet { .. } => {
                        leaflet += 1;
                        match organ.shape {
                            OrganShape::Needles(_) => Role::Needle {
                                shoot: si,
                                organ: oi,
                                k: leaflet - 1,
                            },
                            _ => Role::Leaflet {
                                shoot: si,
                                organ: oi,
                                k: leaflet - 1,
                            },
                        }
                    }
                    Class::Rachis { k, .. } => Role::Rachis {
                        shoot: si,
                        organ: oi,
                        k,
                    },
                    Class::Crozier { k, .. } => Role::Coil {
                        shoot: si,
                        organ: oi,
                        k,
                    },
                    Class::Petal { head, k } => {
                        if !heads.contains(&head) {
                            heads.push(head);
                        }
                        Role::Petal {
                            shoot: si,
                            organ: oi,
                            head: heads.iter().position(|h| *h == head).unwrap_or(0),
                            k,
                        }
                    }
                    Class::Base if organ.kind == OrganKind::Fruit => Role::Fruit {
                        shoot: si,
                        organ: oi,
                    },
                    Class::Base if organ.kind == OrganKind::Flower => Role::Flower {
                        shoot: si,
                        organ: oi,
                    },
                    Class::Base => Role::Tendril {
                        shoot: si,
                        organ: oi,
                    },
                    _ => Role::Rigid,
                };
            }
        }
    }
    for &r in input.coat_reqs {
        roles[r] = Role::Coat;
    }
    roles
}

/// A model-space vector of a canvas one.
fn model_vector(v: [f64; 2]) -> V3 {
    [SCALE * v[0], -SCALE * v[1], 0.0]
}

/// A unit model-space vector along a canvas one.
fn model_unit(v: [f64; 2]) -> V3 {
    let l = norm(v);
    if l > 0.0 {
        [v[0] / l, -v[1] / l, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// Euler angles of a turn by `angle` radians about the unit `axis`.
fn axis_turn(axis: V3, angle: f64) -> V3 {
    q_to_euler(q_from_axis_angle(axis, angle))
}

/// The body's offset in a mood; see the module documentation.
fn body_offset(input: &Input, mood: Mood) -> Option<BoneOffset> {
    let pose = input.layout.pose(mood);
    let (sx, sy) = pose.squash;
    if pose.shift == 0.0 && pose.lift == 0.0 && pose.tilt == 0.0 && sx == 1.0 && sy == 1.0 {
        return None;
    }
    let p = [
        SCALE * (pose.pivot.0 - input.axis),
        SCALE * (input.ground - pose.pivot.1),
    ];
    // A turn clockwise on the page is one about −z in model space.
    let a = -pose.tilt * DEG;
    let (s, c) = (sin(a), cos(a));
    let scaled = [sx * p[0], sy * p[1]];
    let rs = [c * scaled[0] - s * scaled[1], s * scaled[0] + c * scaled[1]];
    let t = [
        p[0] + SCALE * pose.shift - rs[0],
        p[1] + SCALE * pose.lift - rs[1],
    ];
    Some(BoneOffset {
        bone: input.body,
        rotation: [0.0, 0.0, a],
        translation: [t[0] + 0.0, t[1] + 0.0, 0.0],
        scale: [sx - 1.0, sy - 1.0, sx - 1.0],
    })
}

/// The fold of one half of a blade: the turn, in radians, about the rest
/// midrib that brings its widest point to `share` of its rest half-width
/// in the front view, its edge having come `cup` half-widths toward the
/// viewer: `cos θ − cup · sin θ = share`.
fn fold_turn(share: f64, cup: f64) -> f64 {
    if share >= 1.0 {
        return 0.0;
    }
    let r = (1.0 + cup * cup).sqrt();
    (acos(share.max(0.0) / r) - atan2(cup, 1.0)).max(0.0)
}

/// One span of a simple blade's midrib, at rest and in a mood.
struct Spans<'a> {
    rest_blade: &'a Blade,
    mood_blade: &'a Blade,
    /// The span's start and end, as shares of the midrib's length.
    from: f64,
    to: f64,
    /// Its start and end on the rest midrib and on the mood's.
    rest: [[f64; 2]; 2],
    mood: [[f64; 2]; 2],
}

/// The farthest the 2D edges of `blade` reach from the midrib points they
/// are drawn from, between shares `from` and `to` of its length; its
/// half-width where no edge point lies there.
fn span_reach(blade: &Blade, from: f64, to: f64) -> f64 {
    let n = blade.midrib.len().saturating_sub(1).max(1);
    let mut most: f64 = 0.0;
    for (i, (r, l)) in blade.right_edge.iter().zip(&blade.left_edge).enumerate() {
        let share = (i + 1) as f64 / n as f64;
        let Some(m) = blade.midrib.get(i + 1) else {
            continue;
        };
        if share < from || share > to {
            continue;
        }
        let m = pt(*m);
        most = most.max(norm(sub(pt(*r), m))).max(norm(sub(pt(*l), m)));
    }
    if most > 0.0 {
        most
    } else {
        blade.half_width
    }
}

/// A point of one half of a span of a blade, at rest: where it is, how far
/// it is raised, where it would have to go for the mood to have it where it
/// does once the span is laid along the mood's, and how much it counts: by
/// how much of it the span carries.
struct Carried {
    at: [f64; 2],
    raised: f64,
    to: [f64; 2],
    weight: f64,
}

/// The fold of one half of a span of a grown blade about a line through
/// `joint` across the unit direction `across`: the turn, in radians, and the
/// way the half then moves, that bring its `points` nearest to where they
/// have to go.
fn fitted_fold(points: &[Carried], joint: [f64; 2], across: [f64; 2]) -> (f64, [f64; 2]) {
    /// Turns tried at first, and how often the best one's neighbourhood is
    /// halved.
    const TRIED: u32 = 45;
    const HALVINGS: usize = 20;
    let most = std::f64::consts::FRAC_PI_2;
    let all: f64 = points.iter().map(|p| p.weight).sum();
    // How far off the points are with a turn, squared and added up, and the
    // move that makes that least.
    let miss = |theta: f64| -> (f64, [f64; 2]) {
        let (s, c) = (sin(theta), cos(theta));
        let off = |p: &Carried| {
            let v = sub(p.at, joint);
            let y = v[0] * across[0] + v[1] * across[1];
            let gone = y * c - p.raised * s - y;
            let at = [p.at[0] + gone * across[0], p.at[1] + gone * across[1]];
            sub(p.to, at)
        };
        let mean = points.iter().fold([0.0, 0.0], |m, p| {
            let o = off(p);
            [
                m[0] + p.weight * o[0] / all.max(1e-9),
                m[1] + p.weight * o[1] / all.max(1e-9),
            ]
        });
        let rest = points.iter().map(|p| {
            let o = sub(off(p), mean);
            p.weight * (o[0] * o[0] + o[1] * o[1])
        });
        (rest.sum(), mean)
    };
    let better = |a: &f64, b: &f64| miss(*a).0.total_cmp(&miss(*b).0);
    let mut step = most / f64::from(TRIED);
    let tried = (0..=TRIED).map(|k| f64::from(k) * step);
    let mut best = tried.min_by(better).unwrap_or(0.0);
    for _ in 0..HALVINGS {
        step *= 0.5;
        let near = [best, best - step, best + step].into_iter();
        let near = near.filter(|t| (0.0..=most).contains(t));
        best = near.min_by(better).unwrap_or(best);
    }
    (best, miss(best).1)
}

/// The middle of the points of a polyline between shares `from` and `to` of
/// its length.
fn middle_of(line: &[[f64; 2]], from: f64, to: f64) -> [f64; 2] {
    let mut sum = [0.0, 0.0];
    for i in 0..=SPAN_SAMPLES {
        let f = from + (to - from) * i as f64 / SPAN_SAMPLES as f64;
        let p = along(line, f);
        sum = [sum[0] + p[0], sum[1] + p[1]];
    }
    let n = (SPAN_SAMPLES + 1) as f64;
    [sum[0] / n, sum[1] / n]
}

/// How many pieces a span of a blade's midrib is cut into when its middle
/// is found.
const SPAN_SAMPLES: usize = 8;

/// A roll of a lens about its own rest heading, in radians, after its depth
/// is flattened to `flat` of itself; see [`narrowing`].
#[derive(Clone, Copy, Debug)]
struct Roll {
    /// The lens's rest heading on the canvas.
    heading: [f64; 2],
    angle: f64,
    flat: f64,
    /// How far the middle of what one sees moves aside when the lens rolls,
    /// because its edges are raised, in canvas units.
    aside: f64,
}

impl Roll {
    /// The way that brings the middle of the view back, in model units of
    /// the rest creature.
    fn back(&self) -> V3 {
        let u = model_unit(self.heading);
        // Across the heading, on the side that the roll raises.
        let across = [-u[1], u[0]];
        let far = -SCALE * self.aside;
        [far * across[0], far * across[1], 0.0]
    }

    fn offset(self, bone: usize) -> BoneOffset {
        BoneOffset {
            bone,
            rotation: axis_turn(model_unit(self.heading), self.angle),
            translation: [0.0; 3],
            scale: [0.0, 0.0, self.flat - 1.0],
        }
    }
}

/// How much of its depth, cup and thickness both, a sheet the mood turns
/// to show `share` of its width keeps: the square of the share, but never
/// less than [`FLATTEST`]. A cup turned toward the viewer swings its edges
/// in by more than its middle, so the sheet is flattened first, and every
/// width along it then shows closer to `share` of itself rather than its
/// widest alone.
fn flattened(share: f64) -> f64 {
    (share * share).max(FLATTEST)
}

/// The least share of its depth a turned sheet keeps: a bone's scale is
/// kept well away from zero, so the box that bounds a creature's reach
/// without posing it ([`crate::model::Model::bound`]) stays tight.
pub const FLATTEST: f64 = 0.4;

/// Points round a lens's section that [`rolled`] measures its front view
/// by.
const ROLL_SAMPLES: usize = 48;

/// Halvings that find a roll's angle in [`rolled`].
const ROLL_HALVINGS: usize = 40;

/// The roll about a lens's heading that brings its front view to `share` of
/// its rest width: the lens's widest section is an ellipse `depth` of its
/// half-width deep either side, its edges raised toward the viewer by
/// `cup` of it, so the roll that shows `share` of the width is not simply
/// the arccosine of `share`.
fn rolled(share: f64, depth: f64, cup: f64) -> [f64; 2] {
    let section: Vec<[f64; 2]> = (0..ROLL_SAMPLES)
        .map(|i| {
            let phi = 2.0 * std::f64::consts::PI * i as f64 / ROLL_SAMPLES as f64;
            let (s, c) = (sin(phi), cos(phi));
            [c, depth * s + cup * c * c]
        })
        .collect();
    // The front view's half-width and its middle, rolled by `theta`.
    let seen = |theta: f64| {
        let (s, c) = (sin(theta), cos(theta));
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &section {
            let x = p[0] * c - p[1] * s;
            lo = lo.min(x);
            hi = hi.max(x);
        }
        [0.5 * (hi - lo), 0.5 * (hi + lo)]
    };
    let view = |theta: f64| seen(theta)[0];
    let (mut a, mut b) = (0.0, std::f64::consts::FRAC_PI_2);
    if view(b) >= share {
        return [b, seen(b)[1]];
    }
    for _ in 0..ROLL_HALVINGS {
        let m = 0.5 * (a + b);
        if view(m) > share {
            a = m;
        } else {
            b = m;
        }
    }
    let theta = 0.5 * (a + b);
    [theta, seen(theta)[1]]
}

/// The roll about a lens's own rest heading that makes `from`, scaled by
/// `k`, show the half-width of `to` in the front view, its section `depth`
/// of its half-width deep either side and its edges raised by `cup` of it,
/// both flattened first ([`flattened`], [`rolled`]). `None` where `to` is
/// no narrower.
fn narrowing(from: &Lens, to: &Lens, k: f64, depth: f64, cup: f64) -> Option<Roll> {
    let share = to.half_width / (k * from.half_width);
    // A share that is NaN (a lens with no length) rolls nothing either.
    if from.half_width <= 0.0 || share.is_nan() || share >= 1.0 {
        return None;
    }
    let flat = flattened(share);
    let [angle, aside] = rolled(share, depth * flat, cup * flat);
    Some(Roll {
        heading: pt(from.direction),
        angle,
        flat,
        aside: aside * from.half_width,
    })
}

/// The offset of `bone` that turns one half of a blade by `theta` toward the
/// viewer, its depth flattened to `flat`: the half reaches out in the
/// direction `across`, and the blade runs along `chord`, about square to it.
fn folded(bone: usize, chord: [f64; 2], across: [f64; 2], theta: f64, flat: f64) -> BoneOffset {
    // The line it turns about: square to where it reaches, along the blade.
    let ahead = -chord[0] * across[1] + chord[1] * across[0];
    let u = if ahead >= 0.0 {
        model_unit([-across[1], across[0]])
    } else {
        model_unit([across[1], -across[0]])
    };
    let d = model_unit(across);
    // The turn that brings the half's edge toward the viewer: u × d points
    // along ±z.
    let z = u[0] * d[1] - u[1] * d[0];
    let sign = if z >= 0.0 { 1.0 } else { -1.0 };
    BoneOffset {
        bone,
        rotation: axis_turn(u, sign * theta),
        translation: [0.0; 3],
        scale: [0.0, 0.0, flat - 1.0],
    }
}

/// The bone offsets of each mood, in `MOODS` order; see the module
/// documentation.
pub(super) fn offsets(input: &Input) -> Vec<Vec<BoneOffset>> {
    let roles = roles(input);
    let rest_coat_length = input.rest_coat.map_or(0.0, |c| c.length);
    MOODS
        .iter()
        .map(|&mood| {
            let shoots = input.layout.shoots(mood);
            let coat = input.layout.coat(mood);
            let matched: Vec<bool> = input
                .rest_shoots
                .iter()
                .enumerate()
                .map(|(i, rest)| shoots.get(i).is_some_and(|m| same_growth(rest, m)))
                .collect();
            let mut out: Vec<BoneOffset> = body_offset(input, mood).into_iter().collect();
            let mut targets: Vec<Option<Similar>> = vec![None; input.reqs.len()];
            for (r, req) in input.reqs.iter().enumerate() {
                if input.fate[r] != Fate::Keep {
                    continue;
                }
                let parent = parent_of(input, &targets, req.parent);
                let j = [req.joint[0], req.joint[1]];
                let follow = Similar {
                    j,
                    p: parent.apply(j),
                    d: parent.d,
                    k: parent.k,
                };
                let bone = input.bone_of[r];
                let cx = Mooded {
                    input,
                    shoots: &shoots,
                    matched: &matched,
                    parent,
                    j,
                };
                // A turn of the bone about its own rest heading, after its
                // offset: a leaflet or petal the mood draws narrower rolls
                // until it shows that width, and a blade's half folds.
                let mut roll: Option<Roll> = None;
                let mut fold: Option<(BoneOffset, V3)> = None;
                let target = match roles[r] {
                    Role::Fold {
                        shoot,
                        organ,
                        right,
                        segment,
                    } => {
                        fold = cx.fold(shoot, organ, right, segment, bone);
                        cx.span(shoot, organ, segment).unwrap_or(follow)
                    }
                    Role::Petal {
                        shoot,
                        organ,
                        head,
                        k,
                    } => match cx.petal(shoot, organ, head, k, bone) {
                        Ok((target, narrower)) => {
                            roll = narrower;
                            target
                        }
                        Err(offset) => {
                            out.extend(offset);
                            follow
                        }
                    },
                    Role::Coat => {
                        let k = match (&coat, input.rest_coat) {
                            (Some(m), Some(rest))
                                if rest.kind != "fuzz" && rest_coat_length > 0.0 =>
                            {
                                m.length / rest_coat_length
                            }
                            _ => 1.0,
                        };
                        Similar { j, p: j, d: 0.0, k }
                    }
                    Role::Leaflet { shoot, organ, k } => {
                        roll = cx.leaflet_roll(shoot, organ, k);
                        cx.target(roles[r]).unwrap_or(follow)
                    }
                    Role::Leaf { shoot, organ } => {
                        roll = cx.fan_roll(shoot, organ);
                        cx.target(roles[r]).unwrap_or(follow)
                    }
                    role => cx.target(role).unwrap_or(follow),
                };
                let d = target.d - parent.d;
                let k = target.k / parent.k;
                let t = sub(parent.invert(target.p), j);
                let still = d.abs() < 1e-12 && (k - 1.0).abs() < 1e-12 && norm(t) < 1e-9;
                if !still {
                    let t = model_vector(t);
                    out.push(BoneOffset {
                        bone,
                        rotation: [0.0, 0.0, -d],
                        translation: t.map(|v| v + 0.0),
                        scale: [k - 1.0; 3],
                    });
                }
                // A way across the rest creature, as its target turns and
                // scales it.
                let turned_with = |v: V3| {
                    let [x, y] = turned([v[0], v[1]], -d);
                    [k * x, k * y, k * v[2]].map(|v| v + 0.0)
                };
                if let Some(roll) = roll {
                    let mut offset = roll.offset(bone);
                    if input.layout.version() == Version::V4 {
                        offset.translation = turned_with(roll.back());
                    }
                    out.push(offset);
                }
                if let Some((mut offset, back)) = fold {
                    if input.layout.version() == Version::V4 {
                        offset.translation = turned_with(back);
                    }
                    out.push(offset);
                }
                targets[r] = Some(target);
            }
            out
        })
        .collect()
}

/// The target of what a request hangs on: the identity for the trunk.
fn parent_of(input: &Input, targets: &[Option<Similar>], parent: Parent) -> Similar {
    let mut p = parent;
    loop {
        match p {
            Parent::Req(r) => match input.fate[r] {
                Fate::Keep => return targets[r].unwrap_or(IDENTITY),
                Fate::Into(t) => p = Parent::Req(t),
                Fate::Body => return IDENTITY,
            },
            _ => return IDENTITY,
        }
    }
}

/// One mood's growth, for one request.
struct Mooded<'a> {
    input: &'a Input<'a>,
    shoots: &'a [Shoot],
    matched: &'a [bool],
    parent: Similar,
    j: [f64; 2],
}

impl Mooded<'_> {
    /// The rest and mood organ, where the mood grew its shoot as at rest.
    fn organs(&self, shoot: usize, organ: usize) -> Option<(&Organ, &Organ)> {
        if !self.matched.get(shoot).copied().unwrap_or(false) {
            return None;
        }
        Some((
            &self.input.rest_shoots[shoot].organs[organ],
            &self.shoots[shoot].organs[organ],
        ))
    }

    fn at(&self, p: [f64; 2], d: f64, k: f64) -> Similar {
        Similar { j: self.j, p, d, k }
    }

    /// Whether the organ keeps a fold bone, which no reduction merged into
    /// its base bone.
    fn folded(&self, shoot: usize, organ: usize) -> bool {
        self.input
            .shoot_reqs
            .get(shoot)
            .and_then(|s| s.organs.get(organ))
            .is_some_and(|list| {
                list.iter().any(|&q| {
                    matches!(self.input.reqs[q].class, Class::Fold { .. })
                        && self.input.fate[q] == Fate::Keep
                })
            })
    }

    /// The target of a bone at share `at` of a chain along the polyline
    /// `rest`, the next bone (or the tip) at `next`: at the same share of
    /// the mood's polyline `mood`, turned as it turns from there to the
    /// next. The last bone carries the tip, where a flower or fruit often
    /// sits: it is set so the tip lands on the mood's.
    fn chained(&self, rest: &[[f64; 2]], mood: &[[f64; 2]], at: f64, next: f64) -> Similar {
        let (_, h0) = at_share(rest, at, next);
        let (p, h1) = at_share(mood, at, next);
        let d = turn_between(h1, h0);
        if next < 1.0 {
            return self.at(p, d, 1.0);
        }
        let (tip_r, tip_m) = (rest[rest.len() - 1], mood[mood.len() - 1]);
        let v = turned(sub(tip_r, self.j), d);
        self.at([tip_m[0] - v[0], tip_m[1] - v[1]], d, 1.0)
    }

    /// The target of a stem, leaf, leaflet, rachis, needle, coil, fruit or
    /// tendril bone; `None` where the mood's growth does not match.
    fn target(&self, role: Role) -> Option<Similar> {
        match role {
            Role::Stem {
                shoot,
                axis,
                at,
                next,
            } => {
                if !self.matched.get(shoot).copied().unwrap_or(false) {
                    return None;
                }
                let rest = spine(&self.input.rest_shoots[shoot].axes[axis].tube.points);
                let mood = spine(&self.shoots[shoot].axes[axis].tube.points);
                Some(self.chained(&rest, &mood, at, next))
            }
            Role::Rachis { shoot, organ, k } => {
                let (r, m) = self.organs(shoot, organ)?;
                let (OrganShape::Leaflets(a), OrganShape::Leaflets(b)) = (&r.shape, &m.shape)
                else {
                    return None;
                };
                let (rest, mood) = (spine(&a.stalk.points), spine(&b.stalk.points));
                if rest.len() < 2 || mood.len() < 2 {
                    return None;
                }
                let at = *RACHIS_AT.get(k)?;
                let next = RACHIS_AT.get(k + 1).copied().unwrap_or(1.0);
                Some(self.chained(&rest, &mood, at, next))
            }
            Role::Leaf { shoot, organ } => {
                let (r, m) = self.organs(shoot, organ)?;
                if let (OrganShape::Blade(a), OrganShape::Blade(b)) = (&r.shape, &m.shape) {
                    if a.length > 0.0 && a.midrib.len() >= 2 && b.midrib.len() >= 2 {
                        // A blade on its fold bones leaves its base bone the
                        // stalk alone, which turns as the blade's heading
                        // does. One whose fold bones a reduction merged turns
                        // as its midrib's chord does, from its base to its
                        // tip, or to the hand bone on a hand leaf: the 2D
                        // bends the midrib by the mood.
                        let d = if self.folded(shoot, organ) {
                            turn_between(angle(pt(b.direction)), angle(pt(a.direction)))
                        } else {
                            let reach = if self.input.hands.contains(&(shoot, organ)) {
                                HAND_BONE_AT
                            } else {
                                1.0
                            };
                            let (ra, rb) = (spine(&a.midrib), spine(&b.midrib));
                            let (_, h0) = at_share(&ra, 0.0, reach);
                            let (_, h1) = at_share(&rb, 0.0, reach);
                            turn_between(h1, h0)
                        };
                        return Some(self.at(pt(m.base), d, b.length / a.length));
                    }
                }
                let d = turn_between(angle(direction(m)), angle(direction(r)));
                Some(self.at(pt(m.base), d, 1.0))
            }
            Role::Hand { shoot, organ } => {
                let (r, m) = self.organs(shoot, organ)?;
                let (OrganShape::Blade(a), OrganShape::Blade(b)) = (&r.shape, &m.shape) else {
                    return None;
                };
                if a.midrib.len() < 2 || b.midrib.len() < 2 {
                    return None;
                }
                let (ra, rb) = (spine(&a.midrib), spine(&b.midrib));
                let (_, h0) = at_share(&ra, HAND_BONE_AT, 1.0);
                let (p, h1) = at_share(&rb, HAND_BONE_AT, 1.0);
                Some(self.at(p, turn_between(h1, h0), b.length / a.length))
            }
            Role::Leaflet { shoot, organ, k } => {
                let (r, m) = self.organs(shoot, organ)?;
                let (OrganShape::Leaflets(a), OrganShape::Leaflets(b)) = (&r.shape, &m.shape)
                else {
                    return None;
                };
                let (a, b) = (&a.leaflets.get(k)?.lens, &b.leaflets.get(k)?.lens);
                if a.length <= 0.0 {
                    return None;
                }
                let d = turn_between(angle(pt(b.direction)), angle(pt(a.direction)));
                Some(self.at(pt(b.base), d, b.length / a.length))
            }
            Role::Needle { shoot, organ, k } => {
                let (r, m) = self.organs(shoot, organ)?;
                let (OrganShape::Needles(a), OrganShape::Needles(b)) = (&r.shape, &m.shape) else {
                    return None;
                };
                let (a, b) = (a.needles.get(k)?, b.needles.get(k)?);
                let (va, vb) = (sub(pt(a[1]), pt(a[0])), sub(pt(b[1]), pt(b[0])));
                if norm(va) <= 0.0 {
                    return None;
                }
                let d = turn_between(angle(vb), angle(va));
                Some(self.at(pt(b[0]), d, norm(vb) / norm(va)))
            }
            Role::Coil { shoot, organ, k } => {
                let (r, m) = self.organs(shoot, organ)?;
                let rest = coil_spine(&r.shape, r.base);
                let mood = coil_spine(&m.shape, m.base);
                let at = CROZIER_AT[k.min(CROZIER_AT.len() - 1)];
                let next = CROZIER_AT.get(k + 1).copied().unwrap_or(1.0);
                let (_, h0) = at_share(&rest, at, next);
                let (p, h1) = at_share(&mood, at, next);
                let p = if k == 0 { pt(m.base) } else { p };
                Some(self.at(p, turn_between(h1, h0), 1.0))
            }
            Role::Flower { shoot, organ } => {
                let (r, m) = self.organs(shoot, organ)?;
                let (OrganShape::Flower(a), OrganShape::Flower(b)) = (&r.shape, &m.shape) else {
                    return None;
                };
                let d = turn_between(angle(pt(b.direction)), angle(pt(a.direction)));
                let centre = a.heads.iter().filter_map(|h| h.disc).map(|c| c.radius);
                let centre = centre.fold(0.0, f64::max);
                match &b.bud {
                    // The round centre goes into the closed bud, where it is
                    // widest, and shrinks to fit there.
                    Some(bud) if centre > 0.0 => {
                        let (from, along) = (pt(bud.bud.base), pt(bud.bud.direction));
                        let far = BUD_MIDDLE * bud.bud.length;
                        let inside = [from[0] + far * along[0], from[1] + far * along[1]];
                        let k = (BUD_ROOM * bud.bud.half_width / centre).min(1.0);
                        Some(self.at(inside, d, k))
                    }
                    _ => Some(self.at(flower_seat(b), d, 1.0)),
                }
            }
            Role::Fruit { shoot, organ } => {
                let (r, m) = self.organs(shoot, organ)?;
                let (OrganShape::Fruit(a), OrganShape::Fruit(b)) = (&r.shape, &m.shape) else {
                    return None;
                };
                let d = turn_between(angle(pt(b.direction)), angle(pt(a.direction)));
                Some(self.at(pt(b.base), d, 1.0))
            }
            Role::Tendril { shoot, organ } => {
                let (r, m) = self.organs(shoot, organ)?;
                let d = turn_between(angle(direction(m)), angle(direction(r)));
                Some(self.at(pt(m.base), d, 1.0))
            }
            _ => None,
        }
    }

    /// Where the simple blade `rest` is cut into spans.
    fn splits(&self, shoot: usize, organ: usize, rest: &Blade) -> Vec<f64> {
        let hand = self.input.hands.contains(&(shoot, organ));
        let grown = self.input.layout.version() == Version::V4;
        blade_splits(hand, rest, grown)
    }

    /// A simple blade's span of the midrib, from its start to its end, at
    /// rest and in the mood, as shares of the midrib's length between the
    /// splits its fold bones carry.
    fn spans(&self, shoot: usize, organ: usize, segment: usize) -> Option<Spans<'_>> {
        let (r, m) = self.organs(shoot, organ)?;
        let (OrganShape::Blade(a), OrganShape::Blade(b)) = (&r.shape, &m.shape) else {
            return None;
        };
        if a.midrib.len() < 2 || b.midrib.len() < 2 {
            return None;
        }
        let splits = self.splits(shoot, organ, a);
        let (from, to) = (*splits.get(segment)?, *splits.get(segment + 1)?);
        let (ra, rb) = (spine(&a.midrib), spine(&b.midrib));
        let rest = [along(&ra, from), along(&ra, to)];
        let mood = [along(&rb, from), along(&rb, to)];
        (norm(sub(rest[1], rest[0])) > 0.0).then_some(Spans {
            rest_blade: a,
            mood_blade: b,
            from,
            to,
            rest,
            mood,
        })
    }

    /// The target of a simple blade's fold bone: its span of the rest
    /// midrib laid along the same span of the mood's, turned as the span's
    /// chord turns and scaled as it lengthens, and placed so that the
    /// span's points, at rest and in the mood, share their middle: the
    /// mood's bend within the span, which a span cannot follow, then lies
    /// as much to one side of it as to the other.
    fn span(&self, shoot: usize, organ: usize, segment: usize) -> Option<Similar> {
        let s = self.spans(shoot, organ, segment)?;
        let (cr, cm) = (sub(s.rest[1], s.rest[0]), sub(s.mood[1], s.mood[0]));
        let (d, k) = (turn_between(angle(cm), angle(cr)), norm(cm) / norm(cr));
        let (a, b) = (s.rest_blade, s.mood_blade);
        let (ra, rb) = (spine(&a.midrib), spine(&b.midrib));
        let middle = |line: &[[f64; 2]]| middle_of(line, s.from, s.to);
        let (mr, mm) = (middle(&ra), middle(&rb));
        let v = turned(sub(s.rest[0], mr), d);
        Some(self.at([mm[0] + k * v[0], mm[1] + k * v[1]], d, k))
    }

    /// The points of one half of a span of a blade that the span carries, its
    /// midrib's and its edge's, the cup flattened to `flat`, and the direction
    /// the half reaches out in: that of the lines the 2D draws its edge along,
    /// which need not be square to the chord of a blade that bends. The span
    /// is number `segment` of those cut at `splits`.
    fn half(
        &self,
        s: &Spans,
        (splits, segment): (&[f64], usize),
        right: bool,
        flat: f64,
    ) -> (Vec<Carried>, [f64; 2]) {
        /// How much an edge point counts in the fit, over a point of the
        /// midrib: the edge is the outline one sees.
        const EDGE: f64 = 3.0;
        let (rest, mood) = (s.rest_blade, s.mood_blade);
        let (from, to) = (sub(s.rest[1], s.rest[0]), sub(s.mood[1], s.mood[0]));
        let laid = Similar {
            j: middle_of(&spine(&rest.midrib), s.from, s.to),
            p: middle_of(&spine(&mood.midrib), s.from, s.to),
            d: turn_between(angle(to), angle(from)),
            k: norm(to) / norm(from),
        };
        let edges = [rest, mood].map(|b| if right { &b.right_edge } else { &b.left_edge });
        let raised = self.input.leaf_cup * flat / rest.half_width;
        let midrib = spine(&rest.midrib);
        let lengths = arclengths(&midrib);
        let mut points = Vec::new();
        let mut out = [0.0, 0.0];
        let mut add = |at: [f64; 2], to: Point, raised: f64, weight: f64| -> f64 {
            // As the builder hands the blade from span to span.
            let (first, next) = span_at(splits, nearest_fraction(&midrib, &lengths, at));
            let share = match segment {
                n if n == first => 1.0 - next,
                n if n == first + 1 => next,
                _ => 0.0,
            };
            if share > 0.0 {
                points.push(Carried {
                    at,
                    raised,
                    to: laid.invert(pt(to)),
                    weight: weight * share,
                });
            }
            share
        };
        for (i, (p, q)) in midrib.iter().zip(&mood.midrib).enumerate() {
            add(*p, *q, 0.0, 1.0);
            let at = |edge: &[Point]| i.checked_sub(1).and_then(|i| edge.get(i)).copied();
            if let (Some(e), Some(f)) = (at(edges[0]), at(edges[1])) {
                let reach = sub(pt(e), *p);
                let far = norm(reach);
                let share = add(pt(e), f, raised * far * far, EDGE);
                out = [out[0] + share * reach[0], out[1] + share * reach[1]];
            }
        }
        // A half with no edge point of its own reaches out square to the
        // chord.
        if norm(out) <= 1e-6 {
            out = if right {
                [-from[1], from[0]]
            } else {
                [from[1], -from[0]]
            };
        }
        let l = norm(out);
        (points, [out[0] / l, out[1] / l])
    }

    /// A simple blade's fold bone's offset after its target: its half of
    /// its span turned forward about the span's rest chord; see the module
    /// documentation. With it comes how far that carries the half off its
    /// place, to be taken back, in model units of the rest creature.
    fn fold(
        &self,
        shoot: usize,
        organ: usize,
        right: bool,
        segment: usize,
        bone: usize,
    ) -> Option<(BoneOffset, V3)> {
        let s = self.spans(shoot, organ, segment)?;
        let (a, b) = (s.rest_blade, s.mood_blade);
        if a.half_width <= 0.0 {
            return None;
        }
        let chord = sub(s.rest[1], s.rest[0]);
        let k = norm(sub(s.mood[1], s.mood[0])) / norm(chord);
        let share = b.half_width / (k * a.half_width);
        // The half is flattened before it folds ([`flattened`]). The cup
        // rises with the square of the distance from the midrib, so at the
        // span's own widest, where the built rim lies on the 2D outline, it
        // has brought the edge toward the viewer by the span's reach over
        // the blade's half-width of its own reach.
        let grown = self.input.layout.version() == Version::V4;
        let flat = flattened(share.min(1.0));
        if grown {
            let splits = self.splits(shoot, organ, a);
            let (points, across) = self.half(&s, (&splits, segment), right, flat);
            let (theta, moved) = fitted_fold(&points, s.rest[0], across);
            if theta == 0.0 && norm(moved) == 0.0 {
                return None;
            }
            // Where the midrib bows away from the line it folds about the
            // turn raises it, for each half to the other side: the two would
            // come apart there.
            let bow = sub(middle_of(&spine(&a.midrib), s.from, s.to), s.rest[0]);
            let bow = bow[0] * across[0] + bow[1] * across[1];
            let [x, y, _] = model_vector(moved);
            let offset = folded(bone, chord, across, theta, flat);
            return Some((offset, [x, y, -SCALE * bow * sin(theta)]));
        }
        let reach = span_reach(a, s.from, s.to) / a.half_width;
        let theta = fold_turn(share, self.input.leaf_cup * reach * flat);
        if theta == 0.0 {
            return None;
        }
        // The half on the right of the midrib (clockwise from its heading
        // on the page) or on its left.
        let across = if right {
            [-chord[1], chord[0]]
        } else {
            [chord[1], -chord[0]]
        };
        Some((folded(bone, chord, across, theta, flat), [0.0; 3]))
    }

    /// A petal hinge's target where the mood draws petals, or its offset
    /// where it draws a bud (`Err`, `None` where the hinge stays with its
    /// stem); see the module documentation.
    fn petal(
        &self,
        shoot: usize,
        organ: usize,
        head: usize,
        k: usize,
        bone: usize,
    ) -> Result<(Similar, Option<Roll>), Option<BoneOffset>> {
        let Some((r, m)) = self.organs(shoot, organ) else {
            return Err(None);
        };
        let (OrganShape::Flower(a), OrganShape::Flower(b)) = (&r.shape, &m.shape) else {
            return Err(None);
        };
        let Some((rest_head, petal)) = a.heads.get(head).and_then(|h| Some((h, h.petals.get(k)?)))
        else {
            return Err(None);
        };
        if let Some(bud) = &b.bud {
            return Err(self.closed(petal, k, rest_head.petals.len(), &bud.bud, bone));
        }
        let Some(mood_head) = b.heads.get(head) else {
            return Err(None);
        };
        if mood_head.petals.len() != rest_head.petals.len() || petal.length <= 0.0 {
            return Err(None);
        }
        let to = &mood_head.petals[k];
        // The ring goes where the 2D draws it, but never further than half
        // its hole from the centre its stem carries, so the flower holds
        // together where the 2D lifts it from its node differently.
        let drawn = pt(mood_head.centre);
        let carried = self.parent.apply(pt(rest_head.centre));
        let off = sub(carried, drawn);
        let most = 0.5 * norm(sub(pt(petal.base), pt(rest_head.centre)));
        let pull = if norm(off) > most {
            1.0 - most / norm(off)
        } else {
            0.0
        };
        let centre = [drawn[0] + pull * off[0], drawn[1] + pull * off[1]];
        let p = [
            centre[0] + to.base.0 - drawn[0],
            centre[1] + to.base.1 - drawn[1],
        ];
        let d = turn_between(angle(pt(to.direction)), angle(pt(petal.direction)));
        let k = to.length / petal.length;
        Ok((
            self.at(p, d, k),
            narrowing(petal, to, k, self.input.sheet, self.input.petal_cup),
        ))
    }

    /// A petal hinge's offset where the mood draws the flower as a bud: the
    /// `k`th of `n` petals turned to lie along the bud's heading, its base
    /// on the line across the bud's base and its tip on the bud's tip, and
    /// scaled to reach it; see the module documentation.
    fn closed(
        &self,
        petal: &Lens,
        k: usize,
        n: usize,
        bud: &Lens,
        bone: usize,
    ) -> Option<BoneOffset> {
        if petal.length <= 0.0 || petal.half_width <= 0.0 || bud.length <= 0.0 {
            return None;
        }
        let along = pt(bud.direction);
        let across = [-along[1], along[0]];
        // A petal scaled to the bud's length is as much narrower than the
        // bud as its own width over length is; the petals' bases spread
        // across the bud's base to make the difference up, their tips
        // meeting at the bud's tip, so the closed petals come to a point
        // at both ends as the bud does.
        let narrow = bud.half_width - petal.half_width * bud.length / petal.length;
        let spread = (BUD_SPREAD * narrow).clamp(0.0, bud.half_width);
        let x = spread * (2.0 * (k as f64 + 0.5) / n.max(1) as f64 - 1.0);
        let base = [bud.base.0 + x * across[0], bud.base.1 + x * across[1]];
        let tip = pt(bud.tip());
        let reach = sub(tip, base);
        let parent = self.parent;
        let flat = turn_between(angle(reach) - parent.d, angle(pt(petal.direction)));
        let t = sub(parent.invert(base), self.j);
        Some(BoneOffset {
            bone,
            rotation: [0.0, 0.0, -flat],
            translation: model_vector(t).map(|v| v + 0.0),
            scale: [norm(reach) / petal.length / parent.k - 1.0; 3],
        })
    }

    /// A fan leaf's roll about its own heading, where the mood closes the
    /// fan: it shows about `cos θ` of its width rolled by θ, and the 2D's
    /// fan is as wide as the sine of its opening.
    fn fan_roll(&self, shoot: usize, organ: usize) -> Option<Roll> {
        let (r, m) = self.organs(shoot, organ)?;
        let (OrganShape::Fan(a), OrganShape::Fan(b)) = (&r.shape, &m.shape) else {
            return None;
        };
        let (wa, wb) = (sin(a.opening.min(1.5)), sin(b.opening.min(1.5)));
        let share = wb / wa * a.length / b.length.max(1e-9);
        (wa > 0.0 && share < 1.0).then(|| Roll {
            heading: pt(a.direction),
            angle: acos(share),
            flat: flattened(share),
            aside: 0.0,
        })
    }

    /// A leaflet's roll about its own heading, where the mood draws it
    /// narrower than its length scales it (the 2D folds leaflets shut for
    /// the night).
    fn leaflet_roll(&self, shoot: usize, organ: usize, k: usize) -> Option<Roll> {
        let (r, m) = self.organs(shoot, organ)?;
        let (OrganShape::Leaflets(a), OrganShape::Leaflets(b)) = (&r.shape, &m.shape) else {
            return None;
        };
        let (a, b) = (&a.leaflets.get(k)?.lens, &b.leaflets.get(k)?.lens);
        if a.length <= 0.0 {
            return None;
        }
        narrowing(
            a,
            b,
            b.length / a.length,
            self.input.sheet,
            self.input.leaf_cup,
        )
    }
}

/// The breeze through the stems and leaves; see the module documentation.
pub(super) fn breeze(input: &Input) -> Vec<IdleExtra> {
    let mut out = Vec::new();
    let kept = |r: usize| (input.fate[r] == Fate::Keep).then(|| input.bone_of[r]);
    for (si, sr) in input.shoot_reqs.iter().enumerate() {
        let shoot = &input.rest_shoots[si];
        for (ai, chain) in sr.axes.iter().enumerate() {
            let axis = &shoot.axes[ai];
            let holds_flower = shoot.organs.iter().any(|o| {
                o.kind == OrganKind::Flower
                    && o.axis == Some(ai)
                    && o.node + 1 >= axis.tube.points.len()
            });
            let amp = if axis.welded {
                WELDED_SWAY
            } else if holds_flower {
                STALK_SWAY
            } else if axis.parent.is_some() {
                BRANCH_SWAY
            } else {
                MAIN_SWAY
            };
            for (k, bone) in chain.iter().filter_map(|&r| kept(r)).enumerate() {
                out.push(IdleExtra {
                    bone,
                    path: TrackPath::Rotation,
                    amp: [0.0, 0.0, amp],
                    period: BREEZE_PERIOD,
                    phase: 0.11 * si as f64 + 0.03 * ai as f64 - BREEZE_LAG * k as f64,
                    hover_only: false,
                });
            }
        }
        for (oi, list) in sr.organs.iter().enumerate() {
            let organ = &shoot.organs[oi];
            let Some(bone) = list.first().and_then(|&r| kept(r)) else {
                continue;
            };
            let (amp, period) = match (organ.kind, input.reqs[list[0]].class) {
                (OrganKind::Leaf, Class::Leaf | Class::Crozier { .. }) => {
                    (if oi % 2 == 0 { 1.5 } else { 3.5 }, 2.3)
                }
                (OrganKind::Fruit, Class::Base) => (6.0, 2.0),
                (OrganKind::Tendril, Class::Base) => (5.0, 2.9),
                _ => continue,
            };
            out.push(IdleExtra {
                bone,
                path: TrackPath::Rotation,
                amp: [0.0, 0.0, amp],
                period,
                phase: 0.17 * oi as f64 + 0.29 * si as f64,
                hover_only: false,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fold_shows_the_share_asked() {
        for (share, cup) in [(0.6, 0.0), (0.45, 0.3), (0.9, 0.12), (1.0, 0.2)] {
            let t = fold_turn(share, cup);
            let shown = cos(t) - cup * sin(t);
            assert!((shown - share).abs() < 1e-12, "{share} {cup}: {shown}");
        }
    }

    #[test]
    fn a_similarity_inverts() {
        let s = Similar {
            j: [3.0, -2.0],
            p: [10.0, 4.0],
            d: 0.7,
            k: 1.3,
        };
        let x = [5.5, 8.25];
        let back = s.invert(s.apply(x));
        assert!((back[0] - x[0]).abs() < 1e-12 && (back[1] - x[1]).abs() < 1e-12);
    }
}
