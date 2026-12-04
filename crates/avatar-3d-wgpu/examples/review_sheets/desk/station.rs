//! The workstation fitted to one robot: a desk for a robot that walks, or
//! a terminal stand for one that rolls or hovers, with a keyboard and a
//! monitor on it, built from the mesh kit in the robots' own toy language:
//! rounded, bevelled blocks in a warm grey with one muted teal accent. The
//! screen glows, and so, faintly, does a rim round the monitor that shows
//! from behind; a pool of the screen's light lies on the desk in front of
//! it, in steps of grey moving toward teal, since the renderer has no light
//! of its own to cast.
//!
//! The renderer draws robots, so the station is a `Robot` value too: a
//! copy of the robot it serves with every part, material, bone, anchor and
//! texture replaced by the station's own. Its parts are built where they
//! stand, in the robot's model space, so robot and station share one
//! origin. The root bone never moves; each key and each line of screen
//! text hangs on a bone of its own, which [`Station::pose`] moves to sink
//! the keys and scroll the screen.
//!
//! The fit, in the robot's working posture:
//!
//! - the station's front edge stands a gap in front of the robot's trunk at
//!   the heights it spans, and in front of its arms too when they cannot
//!   type;
//! - each hand's home on the keys lies a fifth of the way into the keyboard,
//!   at its shoulder's width brought a little inward, and as low as the arm
//!   reaches with the elbow bent ([`Rig::home`]); the key tops sit where the
//!   hands' lowest points land there. When no hand reaches, the key tops sit
//!   just below where the hands hang, but no lower than a natural desk;
//! - the monitor is about as wide as the head, centred just below the face's
//!   height, set a little toward −x (away from the side camera) and turned
//!   toward +x, so the side camera sees the screen at a slant and the
//!   three-quarter camera sees the face past it.

use std::f64::consts::{FRAC_PI_2, PI};

use avatar_3d::mesh::{capsule, extrude, Axis, Extrusion, Mesh, Outline};
use avatar_3d::model::{Emission, Finish, Material, Model, Part, Skin};
use avatar_3d::motion::math::{
    compose, cos, distance, hash_unit, m_apply, m_mul, q_from_axis_angle, q_from_unit_vectors,
    q_rotate, sin, smooth, DEG, V3,
};
use avatar_3d::motion::Pose;
use avatar_3d::robot::extension;
use avatar_3d_wgpu::frame;
use avatar_small_robots::Rgb;

use super::pads::{Aabb, Footing, Pad, PadSize, Search, Support};
use super::typing::Rig;

/// Gear kinds that roll, and so get a terminal stand rather than a desk.
const ROLLING: [&str; 3] = ["treads", "track", "wheels"];

/// Steps in each rounded corner of an outline.
const CORNER_STEPS: u32 = 4;
/// Steps in each bevel.
const BEVEL_STEPS: u32 = 3;
/// How far a key sinks, as a share of its height.
const KEY_TRAVEL: f64 = 0.6;
/// Degrees the monitor turns from facing the robot toward its +x side.
const MONITOR_TURN: f64 = 22.0;
/// Rows of text the screen shows.
const ROWS: usize = 7;
/// Lines of text kept, the rows shown and two more scrolling past.
const LINES: usize = ROWS + 2;
/// Seconds between two lines of screen text.
const LINE_PERIOD: f64 = 0.55;
/// Seconds a new line takes to scroll the others up.
const SCROLL: f64 = 0.1;
/// How far the screen text has run before the first frame, in seconds, so
/// the screen is already full.
const SCREEN_START: f64 = 30.0;

/// The station's colours: warm greys, one muted teal accent, and the
/// screen's glow.
const DESK: Rgb = rgb(0xbd, 0xb5, 0xaa);
const DESK_DARK: Rgb = rgb(0x8c, 0x85, 0x7c);
const KEYS: Rgb = rgb(0xe8, 0xe2, 0xd8);
const ACCENT: Rgb = rgb(0x6c, 0x98, 0x93);
const SCREEN: Rgb = rgb(0x1f, 0x3a, 0x42);
const TEXT: Rgb = rgb(0x9a, 0xe4, 0xdb);
const TEXT_DIM: Rgb = rgb(0x5a, 0xa4, 0xa0);
const HALO: Rgb = rgb(0x5f, 0xb4, 0xae);
/// The light pool's steps, from its rim to its middle: the desk's grey
/// moving toward the screen's teal.
const POOL: [Rgb; 5] = [
    rgb(0xb9, 0xb8, 0xae),
    rgb(0xb4, 0xbc, 0xb3),
    rgb(0xae, 0xc0, 0xb9),
    rgb(0xa8, 0xc4, 0xbf),
    rgb(0xa3, 0xc8, 0xc4),
];

const fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb { r, g, b }
}

/// Which kind of station the robot works at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A desk on two side panels.
    Desk,
    /// A deck on one column, for a robot that rolls or hovers.
    Stand,
}

/// How the robot's hands meet the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Every hand reaches a keyboard on the desk.
    Keyboard,
    /// A pad of keys under each hand that can have one, or one tray under
    /// both.
    Pads,
    /// No hand has keys: the desk's keyboard types by radio.
    Radio,
}

/// One hand's place on the keys.
#[derive(Clone, Copy, Debug)]
pub struct Home {
    /// Where the hand's centre rests.
    pub centre: V3,
    /// The height of the key tops under it.
    pub surface: f64,
    /// How far a tap may land from the centre, across and in depth.
    pub wander: [f64; 2],
    /// How far a key under it sinks when pressed all the way.
    pub dip: f64,
}

/// What the fit found, for the report.
#[derive(Clone, Debug)]
pub struct Fit {
    /// A desk or a stand.
    pub kind: Kind,
    /// How the hands meet the keys.
    pub input: Input,
    /// How many pads or trays the hands type on.
    pub pads: usize,
    /// What holds each pad up: `riser`, `rod` or `post`.
    pub supports: Vec<&'static str>,
    /// For each arm, left first: whether its hand rests on keys.
    pub reaches: Vec<bool>,
    /// The lowest point of the hands as they hang in the working posture.
    pub hands_hang: Option<f64>,
    /// The lowest key tops' height.
    pub key_top: f64,
    /// The desk top's height.
    pub desk_top: f64,
    /// The face anchor's height.
    pub face: f64,
    /// The screen's centre height.
    pub screen: f64,
    /// The robot's rest height.
    pub height: f64,
}

/// The screen's text, for posing its lines.
struct Screen {
    /// Monitor space (the screen facing +z, its centre at the origin) to
    /// model space, and back.
    to_model: [f64; 16],
    to_local: [f64; 16],
    /// The top row's centre height and the rows' pitch.
    top: f64,
    pitch: f64,
    /// Where every line starts, across.
    left: f64,
    /// The height of a line of text.
    thickness: f64,
    /// How far behind the screen a hidden line is tucked.
    tuck: f64,
    /// Each line's bone.
    bones: Vec<usize>,
}

/// A robot's workstation.
pub struct Station {
    /// The station as a robot, for the renderer.
    pub robot: Model,
    /// Each arm's place on the keys, or `None` where it has none; in the
    /// rig's arm order.
    pub homes: Vec<Option<Home>>,
    /// The station's bounds at rest.
    pub lo: V3,
    pub hi: V3,
    pub fit: Fit,
    /// How far, in degrees, a glance may turn the head toward the camera.
    pub glance: f64,
    /// Each key's bone, its centre across and in depth, and how far it
    /// sinks when pressed all the way.
    pub keys: Vec<(usize, [f64; 2], f64)>,
    screen: Screen,
}

/// A rounded rectangle `w` × `h` centred on the origin, with corners of
/// radius `r`.
fn rounded(w: f64, h: f64, r: f64) -> Vec<[f64; 2]> {
    let r = r.min(0.45 * w.min(h));
    let (a, b) = (0.5 * w - r, 0.5 * h - r);
    let mut points = Vec::new();
    for (q, (cx, cy)) in [(a, b), (-a, b), (-a, -b), (a, -b)].into_iter().enumerate() {
        for i in 0..=CORNER_STEPS {
            let angle = (q as f64 + f64::from(i) / f64::from(CORNER_STEPS)) * FRAC_PI_2;
            points.push([cx + r * cos(angle), cy + r * sin(angle)]);
        }
    }
    points
}

/// A block `size` (x, y, z) centred on the origin, every edge rounded by
/// about `round`.
fn block(size: V3, round: f64) -> Mesh {
    let outline = Outline::new(&rounded(size[0], size[1], round))
        .unwrap_or_else(|e| panic!("a block's outline {size:?}: {e}"));
    let bevel = round
        .min(0.45 * size[2])
        .min(0.95 * outline.max_bevel(BEVEL_STEPS));
    extrude(
        &outline,
        &Extrusion {
            depth: size[2],
            bevel,
            bevel_steps: BEVEL_STEPS,
        },
    )
    .unwrap_or_else(|e| panic!("a block {size:?}: {e}"))
}

/// A flat slab `w` across, `d` deep and `t` thick, centred on the origin,
/// its corners seen from above rounded by `r`.
fn plate(w: f64, d: f64, t: f64, r: f64) -> Mesh {
    let mut mesh = block([w, d, t], r);
    // Stand the block's depth up: (x, y, z) to (x, z, -y), a quarter turn
    // about x.
    let lay = |p: [f64; 3]| [p[0], p[2], -p[1]];
    for p in &mut mesh.positions {
        *p = lay(*p);
    }
    for n in &mut mesh.normals {
        *n = lay(*n);
    }
    mesh
}

/// `mesh` turned by `yaw` radians about +y (taking +z toward +x), then
/// moved by `at`.
fn placed(mut mesh: Mesh, yaw: f64, at: V3) -> Mesh {
    let (s, c) = (sin(yaw), cos(yaw));
    let turn = |p: [f64; 3]| [c * p[0] + s * p[2], p[1], c * p[2] - s * p[0]];
    for p in &mut mesh.positions {
        let q = turn(*p);
        *p = [q[0] + at[0], q[1] + at[1], q[2] + at[2]];
    }
    for n in &mut mesh.normals {
        *n = turn(*n);
    }
    mesh
}

/// One mesh of several.
fn merged(meshes: Vec<Mesh>) -> Mesh {
    let mut out = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        projection: Vec::new(),
        triangles: Vec::new(),
        textured_front: Vec::new(),
        pixel_finish: None,
        knit: None,
    };
    for m in meshes {
        let base = out.positions.len() as u32;
        out.positions.extend(m.positions);
        out.normals.extend(m.normals);
        out.projection.extend(m.projection);
        out.triangles
            .extend(m.triangles.iter().map(|t| t.map(|v| v + base)));
        out.textured_front.extend(m.textured_front);
    }
    out
}

/// Every part's vertices where the pose puts them.
pub fn posed_parts(robot: &Model, pose: &Pose) -> Vec<Vec<V3>> {
    let skins = frame::skin_matrices(robot, pose);
    (0..robot.parts.len())
        .map(|i| posed_part(robot, &skins, i))
        .collect()
}

/// The vertices of some of the parts, where the pose puts them.
pub fn posed_some(robot: &Model, pose: &Pose, parts: &[usize]) -> Vec<V3> {
    let skins = frame::skin_matrices(robot, pose);
    parts
        .iter()
        .flat_map(|i| posed_part(robot, &skins, *i))
        .collect()
}

/// Part `index`'s vertices carried by the bones' skin matrices `skins`.
fn posed_part(robot: &Model, skins: &[[f64; 16]], index: usize) -> Vec<V3> {
    let part = &robot.parts[index];
    part.mesh
        .positions
        .iter()
        .enumerate()
        .map(|(i, v)| match &part.skin {
            Skin::Rigid { bone } => m_apply(&skins[*bone], *v),
            Skin::Skinned { joints, weights } => {
                let mut p = [0.0; 3];
                for (j, w) in joints[i].iter().zip(&weights[i]) {
                    let q = m_apply(&skins[*j as usize], *v);
                    for k in 0..3 {
                        p[k] += w * q[k];
                    }
                }
                p
            }
            _ => *v,
        })
        .collect()
}

/// Builds the station's parts, materials and bones into a copy of the
/// robot.
struct Kit<'r> {
    robot: Model,
    template_material: &'r Material,
}

impl<'r> Kit<'r> {
    fn new(robot: &'r Model) -> Self {
        let mut copy = robot.clone();
        copy.parts.clear();
        copy.materials.clear();
        copy.textures.clear();
        copy.anchors.clear();
        copy.grounded.clear();
        // The station is no robot: it has no gear and casts the shadow of
        // something standing on the floor.
        copy.robot = None;
        let mut root = robot.bones[0].clone();
        root.name = "root".to_owned();
        root.parent = None;
        root.joint = [0.0; 3];
        root.rest = compose([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        copy.bones = vec![root];
        Self {
            robot: copy,
            template_material: &robot.materials[0],
        }
    }

    /// A material; `glows` ones show their own colour whatever the light.
    fn material(&mut self, name: &'static str, base: Rgb, finish: &str, glows: bool) -> usize {
        let mut m = self.template_material.clone();
        m.name = name;
        m.base = base;
        m.finish = Finish::new(finish, 0.4).expect("a known finish");
        if glows {
            m.finish.specular = 0.0;
        }
        m.emission = if glows {
            Emission::Thrust
        } else {
            Emission::None
        };
        self.robot.materials.push(m);
        self.robot.materials.len() - 1
    }

    /// A bone hanging from the root, its joint at `joint`.
    fn bone(&mut self, name: String, joint: V3) -> usize {
        let mut b = self.robot.bones[0].clone();
        b.name = name;
        b.parent = Some(0);
        b.joint = joint;
        b.rest = compose(joint, [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        self.robot.bones.push(b);
        self.robot.bones.len() - 1
    }

    fn part(&mut self, name: &str, material: usize, mesh: Mesh, bone: usize) {
        let name = format!("station.{name}");
        let part = Part::new(name, material, mesh, Skin::Rigid { bone });
        self.robot.parts.push(part);
    }
}

/// The postures a station is fitted to, all without idle motion.
pub struct Postures<'p> {
    /// The working posture as the typing layer leans it while typing.
    pub typing: &'p Pose,
    /// The same leaning in and nodding as far as a robot with no keys
    /// does.
    pub leaning: &'p Pose,
    /// Either of them with the head turned as far as a glance at the camera
    /// turns it.
    pub turned: &'p Pose,
}

impl Station {
    /// Fits a station to `robot`. It clears the robot in the typing
    /// posture, and in the leaning one too when no hand has keys; the
    /// monitor clears it in all three. [`Station::glance`] says how far a
    /// glance may turn the head without the robot meeting the desk.
    ///
    /// When every hand reaches a keyboard on the desk, the hands type
    /// there. Otherwise the desk stands at a natural height and the input
    /// comes to the hands: a pad under each hand, or one tray under both
    /// (see the `pads` module). Only a robot no pad fits types by radio, on
    /// a keyboard on the desk.
    pub fn fit(robot: &Model, rig: &Rig, postures: &Postures<'_>) -> Self {
        let pose = postures.typing;
        let height = robot.motion.height;
        let gap = 0.015 * height;
        let top_t = 0.045 * height;
        let trunk_of = |p: &Pose| -> Vec<V3> {
            posed_parts(robot, p)
                .into_iter()
                .zip(&rig.arm_part)
                .filter(|(_, arm)| !**arm)
                .flat_map(|(p, _)| p)
                .collect()
        };
        let parts = posed_parts(robot, pose);
        let typing = trunk_of(pose);
        let mut all = typing.clone();
        all.extend(trunk_of(postures.leaning));
        all.extend(trunk_of(postures.turned));
        let head: Vec<V3> = parts
            .iter()
            .zip(&rig.head_part)
            .filter(|(_, h)| **h)
            .flat_map(|(p, _)| p.iter().copied())
            .collect();
        // The front of a set of points over a band of heights.
        let front = |points: &[V3], lo: f64, hi: f64| {
            points
                .iter()
                .filter(|p| p[1] >= lo && p[1] <= hi)
                .map(|p| p[2])
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let widest = |pick: &dyn Fn(&V3) -> bool| {
            all.iter()
                .filter(|p| pick(p))
                .map(|p| p[0].abs())
                .fold(0.0, f64::max)
        };
        let face = frame::anchor(robot, pose, "face").expect("every robot has a face anchor");
        let kind = if extension(robot).gear.hover || ROLLING.contains(&extension(robot).gear.kind) {
            Kind::Stand
        } else {
            Kind::Desk
        };
        let body_w = 2.0 * widest(&|_| true);

        // The desk's keyboard: wide enough for both hands at their homes.
        let hand_r = rig
            .arms
            .iter()
            .map(|a| rig.hand_radius(a))
            .fold(0.0, f64::max);
        let across: Vec<f64> = rig
            .arms
            .iter()
            .map(|a| {
                let s = rig.shoulder(pose, a)[0].abs();
                let len = rig.length(robot, pose, a);
                a.side * (s - 0.2 * len).max(0.35 * s)
            })
            .collect();
        let spread = across.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        let kw = if rig.arms.is_empty() {
            0.6 * body_w
        } else {
            2.0 * spread + 2.6 * hand_r
        }
        .max(0.35 * height);
        let kd = 0.4 * kw;
        let base_t = 0.04 * kw;
        let key_h = 0.035 * kw;
        let lip = 0.03 * kw;

        let hang = rig
            .arms
            .iter()
            .map(|a| rig.hand_low(robot, pose, a))
            .reduce(f64::min);
        let hands_top = rig
            .arms
            .iter()
            .map(|a| rig.centre(robot, pose, a)[1])
            .reduce(f64::max);
        // Above the key tops the band the front edge clears holds the hands
        // and their taps, so nothing overhangs the typing.
        let above_keys = 2.0 * hand_r + 0.03 * height;
        // The front edge, the hands' homes and the key height of a keyboard
        // on the desk. The edge clears the trunk over a band of heights:
        // first where the working posture holds the hands, then from the
        // key height each try finds, until the edge that band asks for is
        // no further out than the one the try used.
        let keyboard = {
            let mut band = match (hang, hands_top) {
                (Some(lo), Some(hi)) => (lo - 0.1 * height, hi + hand_r),
                _ => (0.3 * face[1], 0.7 * face[1]),
            };
            let mut solved: Option<(f64, Vec<Option<V3>>, f64)> = None;
            for _ in 0..4 {
                let mut edge = front(&typing, band.0, band.1);
                if !edge.is_finite() {
                    edge = 0.0;
                }
                let edge = edge + gap;
                if let Some((was, _, _)) = &solved {
                    if edge <= *was + 0.005 * height {
                        break;
                    }
                }
                let z_home = edge + lip + 0.2 * kd;
                let homes: Vec<Option<V3>> = rig
                    .arms
                    .iter()
                    .zip(&across)
                    .map(|(a, x)| rig.home(robot, pose, a, *x, z_home))
                    .collect();
                let mut trial = pose.clone();
                let mut lows = Vec::new();
                for (a, home) in rig.arms.iter().zip(&homes) {
                    if let Some(h) = home {
                        rig.solve(robot, &mut trial, a, *h, 1.0);
                        lows.push(rig.hand_low(robot, &trial, a));
                    }
                }
                let key_top = lows
                    .iter()
                    .copied()
                    .reduce(f64::min)
                    .unwrap_or(0.0)
                    .max(0.2 * height);
                let desk_top = key_top - base_t - key_h + 0.01 * kw;
                band = (desk_top - top_t - 0.02 * height, key_top + above_keys);
                solved = Some((edge, homes, key_top));
            }
            solved.expect("the fit runs at least once")
        };
        let every_hand = !rig.arms.is_empty() && keyboard.1.iter().all(Option::is_some);

        // Without a keyboard every hand reaches, the desk stands at a
        // natural height: 38% of the robot's height, or 20% of it below
        // the face if that is lower, but never under 28% of it. Its edge
        // clears the trunk from just under the desk top to a little above
        // it; anything higher may overhang the desk.
        let (desk_top, edge, key_top) = if every_hand {
            let key_top = keyboard.2;
            (key_top - base_t - key_h + 0.01 * kw, keyboard.0, key_top)
        } else {
            let desk_top = (0.38 * height)
                .min(face[1] - 0.2 * height)
                .max(0.28 * height);
            let mut edge = front(
                &typing,
                desk_top - top_t - 0.02 * height,
                desk_top + 0.1 * height,
            );
            if !edge.is_finite() {
                edge = front(&typing, f64::NEG_INFINITY, desk_top + 0.1 * height);
            }
            if !edge.is_finite() {
                edge = 0.0;
            }
            (desk_top, edge + gap, desk_top + base_t + key_h - 0.01 * kw)
        };
        let kf = edge + lip;
        let kb = kf + kd;

        let mut kit = Kit::new(robot);
        let desk = kit.material("desk", DESK, "paint", false);
        let dark = kit.material("desk-dark", DESK_DARK, "paint", false);
        let keys = kit.material("keys", KEYS, "vinyl", false);
        let accent = kit.material("accent", ACCENT, "paint", false);
        let screen_m = kit.material("screen", SCREEN, "glass", true);
        let text = kit.material("text", TEXT, "glow", true);
        let text_dim = kit.material("text-dim", TEXT_DIM, "glow", true);
        let halo = kit.material("halo", HALO, "glow", true);
        let pool: Vec<usize> = POOL
            .iter()
            .map(|c| kit.material("pool", *c, "paint", false))
            .collect();

        // The monitor, built in its own space (screen facing +z, centred on
        // the origin), then turned toward the robot and placed. It is about
        // as wide as the head, and never narrower than half the robot, but
        // no taller than lets its stand fit between the desk and a centre
        // no more than 8% of the robot's height above the face.
        let head_w = head.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max)
            - head.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let room = (face[1] + 0.08 * height - desk_top) / (0.62 * 0.65);
        let mw = (1.05 * head_w)
            .max(0.8 * kw)
            .max(0.5 * body_w)
            .min(room)
            .clamp(0.3 * height, 0.95 * height);
        let mh = 0.62 * mw;
        let md = 0.12 * mw;
        let bezel = 0.07 * mw;
        let mut y_m = face[1] - 0.05 * mh;
        y_m = y_m.max(desk_top + 0.15 * mh + 0.5 * mh);
        let x_m = -0.22 * mw;
        let yaw = PI - MONITOR_TURN * DEG;
        let floor = desk_top - y_m;
        let foot_t = 0.03 * mw;
        let neck_z = -0.5 * md - 0.3 * md;
        let (sw, sh) = (mw - 2.0 * bezel, mh - 2.0 * bezel);
        let screen_front = 0.5 * md + 0.006 * mw;
        let monitor: Vec<(&str, usize, Mesh)> = vec![
            ("monitor", dark, block([mw, mh, md], 0.07 * mw)),
            (
                "monitor-back",
                dark,
                placed(
                    block([0.55 * mw, 0.5 * mh, 0.5 * md], 0.1 * mw),
                    0.0,
                    [0.0, 0.0, -0.5 * md - 0.15 * md],
                ),
            ),
            (
                "screen",
                screen_m,
                placed(
                    block([sw, sh, 0.02 * mw], 0.03 * mw),
                    0.0,
                    [0.0, 0.0, screen_front - 0.01 * mw],
                ),
            ),
            (
                "halo",
                halo,
                placed(
                    block([mw + 0.02 * mw, mh + 0.02 * mw, 0.25 * md], 0.08 * mw),
                    0.0,
                    [0.0, 0.0, 0.5 * md - 0.2 * md],
                ),
            ),
            (
                "monitor-neck",
                accent,
                placed(
                    block([0.16 * mw, -0.1 * mh - floor, 0.1 * mw], 0.03 * mw),
                    0.0,
                    [0.0, 0.5 * (-0.1 * mh + floor), neck_z],
                ),
            ),
            (
                "monitor-foot",
                accent,
                placed(
                    block([0.5 * mw, foot_t, 0.34 * mw], 0.4 * foot_t),
                    0.0,
                    [0.0, floor + 0.5 * foot_t, neck_z + 0.04 * mw],
                ),
            ),
        ];
        // How far the monitor must stand: behind where a keyboard on the
        // desk would lie, and clear of the head with room for its nods and
        // glances.
        let head_front = front(&all, y_m - 0.5 * mh - 0.05 * height, f64::INFINITY);
        let need = (kb + 0.03 * height).max(head_front + 0.08 * height);
        let nearest = monitor
            .iter()
            .flat_map(|(_, _, m)| m.positions.iter())
            .map(|p| placed_point(*p, yaw, [x_m, y_m, 0.0])[2])
            .fold(f64::INFINITY, f64::min);
        let at = [x_m, y_m, need - nearest];
        let mut far = f64::NEG_INFINITY;
        let (mut x_lo, mut x_hi) = (-0.5 * kw, 0.5 * kw);
        let mut monitor_boxes = Vec::new();
        for (name, material, mesh) in monitor {
            let mesh = placed(mesh, yaw, at);
            for p in &mesh.positions {
                far = far.max(p[2]);
                x_lo = x_lo.min(p[0]);
                x_hi = x_hi.max(p[0]);
            }
            monitor_boxes.push(Aabb::of(&mesh.positions));
            kit.part(name, material, mesh, 0);
        }

        // The light pool on the desk in front of the screen: thin steps,
        // each smaller and more teal, all starting at the screen, each
        // shrunk until it stays behind the desk's front edge.
        let pool_d = 0.55 * mw;
        for (k, m) in pool.iter().enumerate() {
            let mut s = 1.0 - 0.16 * k as f64;
            let mut d = pool_d * (1.0 - 0.18 * k as f64);
            let t = 0.003 * height;
            let mesh = loop {
                let local = placed(
                    plate(1.25 * mw * s, d, t, 0.45 * d),
                    0.0,
                    [
                        0.0,
                        floor + 0.5 * t + 0.002 * height * k as f64,
                        0.5 * md + 0.5 * d,
                    ],
                );
                let mesh = placed(local, yaw, at);
                let nearest = mesh
                    .positions
                    .iter()
                    .map(|p| p[2])
                    .fold(f64::INFINITY, f64::min);
                if nearest >= edge + 0.02 * height || d < 0.05 * mw {
                    break mesh;
                }
                d *= 0.9;
                s *= 0.95;
            };
            for p in &mesh.positions {
                x_lo = x_lo.min(p[0]);
                x_hi = x_hi.max(p[0]);
            }
            kit.part("pool", *m, mesh, 0);
        }

        // The desk's or the stand's size: wide enough for what stands on
        // it, for a desk's side panels to clear the feet under it, and for
        // the robot, so a big robot gets a big station; deep enough for the
        // monitor and a third of the robot's height.
        let margin_x = 0.08 * height;
        let panel = 0.045 * height;
        let feet = widest(&|p| p[1] < desk_top && p[2] > edge - gap);
        let mut half = (x_hi.max(-x_lo) + margin_x).max(0.55 * body_w);
        if kind == Kind::Desk {
            half = half.max(feet + panel + gap);
        }
        let mut back = (far + 0.05 * height).max(edge + 0.33 * height);
        // A stand's column and floor plate clear the robot below the deck.
        let col = [0.16 * height, 0.12 * height];
        let plate_t = 0.035 * height;
        let plate_size = [0.5 * height, 0.4 * height];
        let mut z_col = 0.0;
        let mut z_plate = 0.0;
        if kind == Kind::Stand {
            let low = front(&all, f64::NEG_INFINITY, desk_top - top_t);
            z_col = (0.5 * (edge + back)).max(low + gap + 0.5 * col[1]);
            back = back.max(z_col + 0.5 * col[1] + 0.03 * height);
            let ground = front(&all, f64::NEG_INFINITY, plate_t + 0.05 * height);
            z_plate = z_col.max(ground + gap + 0.5 * plate_size[1]);
        }

        // The input: the desk's keyboard, or pads brought to the hands.
        let mut homes: Vec<Option<Home>> = vec![None; rig.arms.len()];
        let mut key_bones: Vec<(usize, [f64; 2], f64)> = Vec::new();
        let mut pads = Vec::new();
        if every_hand {
            for (home, centre) in homes.iter_mut().zip(&keyboard.1) {
                *home = centre.map(|centre| Home {
                    centre,
                    surface: key_top,
                    wander: [0.12 * kw, 0.14 * kd],
                    dip: KEY_TRAVEL * key_h,
                });
            }
        } else if !rig.arms.is_empty() {
            let size = PadSize {
                hand_r,
                key_h: 0.16 * hand_r,
                base_t: 0.22 * hand_r,
                rod_r: (0.15 * hand_r).clamp(0.008 * height, 0.02 * height),
                height,
            };
            let search = Search {
                robot,
                rig,
                pose,
                trunk: parts
                    .iter()
                    .zip(&rig.arm_part)
                    .filter(|(_, arm)| !**arm)
                    .map(|(p, _)| Aabb::of(p))
                    .collect(),
                footing: Footing {
                    desk: Aabb {
                        lo: [-half, 0.0, edge],
                        hi: [half, desk_top, back],
                    },
                    top_t,
                    monitor: monitor_boxes,
                },
                size,
            };
            pads = search.pads();
            for pad in &pads {
                let n = pad.hands.len() as f64;
                let s = pad.bounds.size();
                for (i, centre) in &pad.hands {
                    homes[*i] = Some(Home {
                        centre: *centre,
                        surface: pad.bounds.hi[1],
                        wander: [0.1 * s[0] / n, 0.1 * s[2]],
                        dip: KEY_TRAVEL * size.key_h,
                    });
                }
                build_pad(&mut kit, pad, &size, [dark, keys, accent], &mut key_bones);
            }
        }
        let input = if every_hand {
            Input::Keyboard
        } else if pads.is_empty() {
            Input::Radio
        } else {
            Input::Pads
        };

        // A keyboard on the desk for a robot that types there or by radio:
        // a dark base and four rows of eleven keys, with a space bar in the
        // row nearest the robot and two accent keys.
        if input != Input::Pads {
            kit.part(
                "keyboard",
                dark,
                placed(
                    block([kw, base_t, kd], 0.35 * base_t),
                    0.0,
                    [0.0, desk_top + 0.5 * base_t, kf + 0.5 * kd],
                ),
                0,
            );
            let margin = 0.05 * kw;
            let (px, pz) = ((kw - 2.0 * margin) / 11.0, (kd - 2.0 * margin) / 5.0);
            let cap = |cols: f64| block([cols * px - 0.2 * px, key_h, 0.78 * pz], 0.25 * key_h);
            let key_y = key_top - 0.5 * key_h;
            let key_at = |col: f64, row: usize| {
                [
                    -0.5 * kw + margin + col * px,
                    key_y,
                    kf + margin + (row as f64 + 0.5) * pz,
                ]
            };
            let mut caps: Vec<(V3, f64, bool)> = Vec::new();
            for row in 1..5 {
                for col in 0..11 {
                    let accent_key = (row == 4 && col == 0) || (row == 2 && col == 10);
                    caps.push((key_at(col as f64 + 0.5, row), 1.0, accent_key));
                }
            }
            for (col, cols) in [(1.0, 2.0), (5.5, 5.0), (10.0, 2.0)] {
                caps.push((key_at(col, 0), cols, false));
            }
            for (at, cols, accent_key) in caps {
                let material = if accent_key { accent } else { keys };
                let k = key_bones.len();
                let bone = kit.bone(format!("key.{k}"), at);
                kit.part(
                    &format!("key.{k}"),
                    material,
                    placed(cap(cols), 0.0, at),
                    bone,
                );
                key_bones.push((bone, [at[0], at[2]], KEY_TRAVEL * key_h));
            }
        }

        // How far a glance may turn the head: the largest turn, in 5°
        // steps, that keeps the robot off the desk and keyboard (its arms
        // too, when they have no keys). A head may swing over the keys, but
        // not down into them.
        let types = homes.iter().any(Option::is_some);
        let mut glance = super::typing::GLANCE_YAW;
        while glance > 0.0 {
            let mut look = if types {
                pose.clone()
            } else {
                postures.leaning.clone()
            };
            rig.glance(&mut look, glance);
            let points: Vec<V3> = if types {
                trunk_of(&look)
            } else {
                posed_parts(robot, &look).into_iter().flatten().collect()
            };
            let reach = front(
                &points,
                desk_top - top_t - 0.02 * height,
                key_top.max(desk_top) + 0.03 * height,
            );
            if reach <= edge {
                break;
            }
            glance = (glance - 5.0).max(0.0);
        }

        // The desk or the stand.
        match kind {
            Kind::Desk => {
                let depth = back - edge;
                let mid = 0.5 * (edge + back);
                kit.part(
                    "desk-top",
                    desk,
                    placed(
                        block([2.0 * half, top_t, depth], 0.4 * top_t),
                        0.0,
                        [0.0, desk_top - 0.5 * top_t, mid],
                    ),
                    0,
                );
                let leg_h = desk_top - top_t;
                for side in [-1.0, 1.0] {
                    kit.part(
                        "desk-side",
                        desk,
                        placed(
                            block([panel, leg_h, depth - 0.04 * height], 0.3 * panel),
                            0.0,
                            [
                                side * (half - 0.5 * panel - 0.01 * height),
                                0.5 * leg_h,
                                mid,
                            ],
                        ),
                        0,
                    );
                }
                kit.part(
                    "desk-back",
                    desk,
                    placed(
                        block(
                            [
                                2.0 * half - 2.0 * panel - 0.04 * height,
                                0.45 * leg_h,
                                0.7 * panel,
                            ],
                            0.3 * panel,
                        ),
                        0.0,
                        [0.0, leg_h - 0.225 * leg_h, back - 0.08 * height],
                    ),
                    0,
                );
            }
            Kind::Stand => {
                kit.part(
                    "deck",
                    desk,
                    placed(
                        block([2.0 * half, top_t, back - edge], 0.4 * top_t),
                        0.0,
                        [0.0, desk_top - 0.5 * top_t, 0.5 * (edge + back)],
                    ),
                    0,
                );
                let col_h = desk_top - top_t - plate_t + 0.01 * height;
                kit.part(
                    "column",
                    desk,
                    placed(
                        block([col[0], col_h, col[1]], 0.3 * col[1]),
                        0.0,
                        [0.0, plate_t + 0.5 * col_h - 0.005 * height, z_col],
                    ),
                    0,
                );
                kit.part(
                    "plate",
                    accent,
                    placed(
                        block([plate_size[0], plate_t, plate_size[1]], 0.45 * plate_t),
                        0.0,
                        [0.0, 0.5 * plate_t, z_plate],
                    ),
                    0,
                );
            }
        }

        // The screen's text: lines of dashes at a few indents, each line
        // on a bone of its own.
        let to_model = compose(at, q_from_axis_angle([0.0, 1.0, 0.0], yaw), [1.0; 3]);
        let to_local = compose(
            q_rotate(
                q_from_axis_angle([0.0, 1.0, 0.0], -yaw),
                [-at[0], -at[1], -at[2]],
            ),
            q_from_axis_angle([0.0, 1.0, 0.0], -yaw),
            [1.0; 3],
        );
        let margin_y = 0.1 * sh;
        let pitch = (sh - 2.0 * margin_y) / ROWS as f64;
        let thickness = 0.42 * pitch;
        let left = -0.5 * sw + 0.08 * sw;
        let right = 0.5 * sw - 0.08 * sw;
        let text_z = screen_front + 0.006 * mw;
        let seed = 0x5eed_u32;
        let mut bones = Vec::new();
        for j in 0..LINES {
            let k = j as i64 * 16;
            let indent = (hash_unit(seed, k) * 3.0).floor() * 0.07 * sw;
            let count = 1 + (hash_unit(seed, k + 1) * 3.0).floor() as usize;
            let mut x = left + indent;
            let mut dashes = Vec::new();
            for d in 0..count {
                let len = (0.1 + 0.22 * hash_unit(seed, k + 2 + d as i64)) * sw;
                let len = len.min(right - x);
                if len < 0.04 * sw {
                    break;
                }
                dashes.push(placed(
                    block([len, thickness, 0.006 * mw], 0.45 * thickness),
                    0.0,
                    [x + 0.5 * len, 0.0, text_z],
                ));
                x += len + 0.035 * sw;
            }
            let bone = kit.bone(format!("line.{j}"), m_apply(&to_model, [left, 0.0, text_z]));
            let mesh = merged(dashes);
            let mesh = placed(mesh, yaw, at);
            let material = if j % 3 == 2 { text_dim } else { text };
            kit.part(&format!("line.{j}"), material, mesh, bone);
            bones.push(bone);
        }

        let robot_out = kit.robot;
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in robot_out.parts.iter().flat_map(|p| p.mesh.positions.iter()) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let reaches = homes.iter().map(Option::is_some).collect();
        let lowest_keys = homes
            .iter()
            .flatten()
            .map(|h| h.surface)
            .reduce(f64::min)
            .unwrap_or(key_top);
        Self {
            robot: robot_out,
            homes,
            lo,
            hi,
            glance,
            keys: key_bones,
            fit: Fit {
                kind,
                input,
                pads: pads.len(),
                supports: pads
                    .iter()
                    .map(|p| match p.support {
                        Support::Riser { .. } => "riser",
                        Support::Rod { .. } => "rod",
                        Support::Post => "post",
                    })
                    .collect(),
                reaches,
                hands_hang: hang,
                key_top: lowest_keys,
                desk_top,
                face: face[1],
                screen: y_m,
                height,
            },
            screen: Screen {
                to_model,
                to_local,
                top: 0.5 * sh - margin_y - 0.5 * pitch,
                pitch,
                left,
                thickness,
                tuck: 0.5 * md,
                bones,
            },
        }
    }

    /// The station's pose at `t` seconds: everything at rest but the keys
    /// and the screen's text. Each of `presses`, a point across and in
    /// depth with how far down it pushes (0 to 1), sinks the key nearest it
    /// by up to [`KEY_TRAVEL`] of the key's height. A new line of text joins
    /// the screen every [`LINE_PERIOD`]: the line grows as if typed, the
    /// lines above it scroll up a row, and the top line folds away.
    /// `template` is any pose of the robot, for the fields a station does
    /// not use; the glowing materials glow fully.
    pub fn pose(&self, template: &Pose, t: f64, presses: &[([f64; 2], f64)]) -> Pose {
        let mut pose = template.clone();
        pose.bones = self.robot.bones.iter().map(|b| b.rest).collect();
        pose.thrust = 1.0;
        for (point, depth) in presses {
            let Some((bone, _, dip)) = self.keys.iter().min_by(|a, b| {
                let d = |k: &(usize, [f64; 2], f64)| {
                    let (dx, dz) = (k.1[0] - point[0], k.1[1] - point[1]);
                    dx * dx + dz * dz
                };
                d(a).total_cmp(&d(b))
            }) else {
                continue;
            };
            let sink = dip * depth.clamp(0.0, 1.0);
            let m = &mut pose.bones[*bone];
            m[13] = m[13].min(self.robot.bones[*bone].joint[1] - sink);
        }
        let s = &self.screen;
        let x = (t + SCREEN_START) / LINE_PERIOD;
        let n = x.floor();
        let f = x - n;
        let n = n as i64;
        let scroll = SCROLL / LINE_PERIOD;
        let slide = 1.0 - smooth(f / scroll);
        for (j, &bone) in s.bones.iter().enumerate() {
            let age = (n - j as i64).rem_euclid(LINES as i64);
            let row = (ROWS as i64 - 1 - age) as f64 + slide;
            let typed = if age == 0 {
                smooth((f - scroll) / 0.6)
            } else {
                1.0
            };
            let fold = if row < 0.0 { 1.0 + row } else { 1.0 };
            let shown = typed > 0.02 && fold > 0.02 && row < ROWS as f64 - 0.5;
            let (sx, sy, y, z) = if shown {
                let y = if row < 0.0 {
                    s.top + 0.5 * s.thickness * (1.0 - fold)
                } else {
                    s.top - row * s.pitch
                };
                (typed, fold, y, 0.0)
            } else {
                (0.02, 0.02, 0.0, -s.tuck)
            };
            let mut local = [0.0; 16];
            local[0] = sx;
            local[5] = sy;
            local[10] = 1.0;
            local[12] = s.left * (1.0 - sx);
            local[13] = y;
            local[14] = z;
            local[15] = 1.0;
            let skin = m_mul(&s.to_model, &m_mul(&local, &s.to_local));
            pose.bones[bone] = m_mul(&skin, &self.robot.bones[bone].rest);
        }
        pose
    }
}

/// A point of monitor space turned by `yaw` and moved by `at`, as
/// [`placed`] moves a mesh.
fn placed_point(p: V3, yaw: f64, at: V3) -> V3 {
    let (s, c) = (sin(yaw), cos(yaw));
    [
        c * p[0] + s * p[2] + at[0],
        p[1] + at[1],
        c * p[2] - s * p[0] + at[2],
    ]
}

/// A rod of radius `r` from `a` to `b` with rounded ends.
fn rod(a: V3, b: V3, r: f64) -> Mesh {
    let len = distance(a, b);
    let mut mesh =
        capsule(r, len, Axis::Y, 12, 3).unwrap_or_else(|e| panic!("a rod of length {len}: {e}"));
    let q = q_from_unit_vectors([0.0, 1.0, 0.0], [0, 1, 2].map(|k| (b[k] - a[k]) / len));
    let mid = [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]));
    for p in &mut mesh.positions {
        let t = q_rotate(q, *p);
        *p = [t[0] + mid[0], t[1] + mid[1], t[2] + mid[2]];
    }
    for n in &mut mesh.normals {
        *n = q_rotate(q, *n);
    }
    mesh
}

/// Builds a pad of keys: a dark base with a grid of keys on it, each key
/// on a bone of its own and one of them in the accent, and what holds the
/// pad up. Each key is added to `key_bones` with its centre across and in
/// depth and how far it sinks.
fn build_pad(
    kit: &mut Kit<'_>,
    pad: &Pad,
    size: &PadSize,
    [dark, keys, accent]: [usize; 3],
    key_bones: &mut Vec<(usize, [f64; 2], f64)>,
) {
    let b = pad.bounds;
    let s = b.size();
    let c = b.centre();
    let top = b.hi[1];
    // The keys sink a fifth of their height into the base.
    let base_top = top - 0.8 * size.key_h;
    kit.part(
        "pad",
        dark,
        placed(
            block([s[0], size.base_t, s[2]], 0.35 * size.base_t),
            0.0,
            [c[0], base_top - 0.5 * size.base_t, c[2]],
        ),
        0,
    );
    let margin = 0.12 * size.hand_r;
    let pitch = 0.5 * size.hand_r;
    let cols = (((s[0] - 2.0 * margin) / pitch).floor() as usize).clamp(4, 8);
    let rows = (((s[2] - 2.0 * margin) / pitch).floor() as usize).clamp(2, 4);
    let (px, pz) = (
        (s[0] - 2.0 * margin) / cols as f64,
        (s[2] - 2.0 * margin) / rows as f64,
    );
    for row in 0..rows {
        for col in 0..cols {
            let at = [
                b.lo[0] + margin + (col as f64 + 0.5) * px,
                top - 0.5 * size.key_h,
                b.lo[2] + margin + (row as f64 + 0.5) * pz,
            ];
            let k = key_bones.len();
            let bone = kit.bone(format!("key.{k}"), at);
            let material = if row + 1 == rows && col + 1 == cols {
                accent
            } else {
                keys
            };
            kit.part(
                &format!("key.{k}"),
                material,
                placed(
                    block([0.8 * px, size.key_h, 0.8 * pz], 0.25 * size.key_h),
                    0.0,
                    at,
                ),
                bone,
            );
            key_bones.push((bone, [at[0], at[2]], KEY_TRAVEL * size.key_h));
        }
    }
    let r = size.rod_r;
    let under = [c[0], b.lo[1], c[2]];
    match pad.support {
        Support::Riser { from } => {
            let rise = b.lo[1] - from;
            if rise > 0.004 * size.height {
                kit.part(
                    "pad-riser",
                    accent,
                    placed(
                        block([0.6 * s[0], rise + 0.01 * size.height, 0.6 * s[2]], 0.3 * r),
                        0.0,
                        [c[0], from + 0.5 * rise, c[2]],
                    ),
                    0,
                );
            }
        }
        Support::Rod { to } => kit.part("pad-rod", accent, rod(under, to, r), 0),
        Support::Post => {
            kit.part("pad-post", accent, rod([c[0], 0.5 * r, c[2]], under, r), 0);
            kit.part(
                "pad-foot",
                accent,
                placed(
                    plate(6.0 * r, 5.0 * r, 0.8 * r, 2.0 * r),
                    0.0,
                    [c[0], 0.4 * r, c[2]],
                ),
                0,
            );
        }
    }
}
