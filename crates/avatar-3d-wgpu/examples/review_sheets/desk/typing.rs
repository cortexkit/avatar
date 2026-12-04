//! Typing at the station, laid over the actor's pose: the actor gives the
//! working mood, its status loop, the idle motion and any reaction, and
//! this module then places the hands on the keys and adds the taps, a lean,
//! a slight nod and the glances.
//!
//! A hand is placed by turning the arm's bones toward a target, a two-bone
//! solve in model space: the upper arm turns about the shoulder so the
//! elbow lands where a triangle of the two segment lengths puts it, then the
//! forearm turns about the elbow so the hand's centre lands on the target.
//! An arm without an elbow (a stub or a telescope) is one rigid segment and
//! only aims. Each turn is the shortest rotation from where the actor put
//! the bone to where the solve wants it, so whatever twist the actor gave
//! the arm is kept. The target's height is then corrected so the lowest
//! point of the hand rests on the key tops.
//!
//! A robot whose arms cannot reach the keys, or that has none, looks busy
//! another way: it leans in further and bobs to the rhythm of the typing,
//! twitches its antennas and eye stalks, and its keys sink one at a time on
//! their own, as if it typed by radio. Its arms keep the working loop's
//! taps where the actor holds them.

use avatar_3d::model::{Model, Skin};
use avatar_3d::motion::math::{
    add, compose, cross, distance, dot, hash_unit, length, lerp3, m_apply, m_mul, normalize,
    q_from_axis_angle, q_from_unit_vectors, q_mul, q_rotate, q_slerp, scale, sin, smooth, sub,
    Quat, DEG, IDENTITY, V3,
};
use avatar_3d::motion::{Actor, Pose};

use super::station::{Home, Station};

/// How far the elbow bends at the hands' home: the straight line from the
/// shoulder to the hand is this share of the arm's full length.
const BEND: f64 = 0.93;
/// The lowest a hand may sit below its shoulder, as a share of the arm's
/// length; a keyboard any higher would put the hands at shoulder level.
const LOWEST_SLOPE: f64 = 0.25;
/// Seconds between one hand's taps; the other hand taps half way between.
const TAP: f64 = 0.36;
/// The share of a tap cycle the hand rests on its key.
const DWELL: f64 = 0.4;
/// Seconds of a typing burst and of the pause after it.
const BURST: (f64, f64) = (2.6, 0.7);
/// How far the trunk leans toward the screen, in degrees: while typing, and
/// when the hands cannot type.
const LEAN: (f64, f64) = (2.0, 4.0);
/// How far, in degrees, a robot that cannot type bobs further in with the
/// bursts.
const LEAN_BOB: f64 = 1.5;
/// How far, in degrees, the head nods with the bursts.
const NOD: f64 = 1.5;
/// The most, in degrees, the face may point down before the typing layer
/// lifts the head.
const HEAD_PITCH: f64 = 4.0;
/// The largest turn of the head toward the camera a glance makes, in
/// degrees.
pub const GLANCE_YAW: f64 = 38.0;

/// One arm as the solve sees it.
pub struct Arm {
    /// −1 for the left (−x) arm, +1 for the right.
    pub side: f64,
    upper: usize,
    fore: usize,
    pub elbow: bool,
    /// The bone the hand's centre follows, and the centre at rest.
    centre: (usize, V3),
    /// Rest points of the hand, each with the bone it follows: every vertex
    /// of the parts the wrist carries.
    grip: Vec<(usize, V3)>,
    /// The upper arm and every bone below it.
    upper_tree: Vec<usize>,
    /// The forearm and every bone below it.
    fore_tree: Vec<usize>,
    /// The parts the arm and its hand carry.
    parts: Vec<usize>,
}

/// The bones the typing layer moves, and which parts are arms.
pub struct Rig {
    pub arms: Vec<Arm>,
    body_tree: Vec<usize>,
    head_tree: Vec<usize>,
    /// Antennas and eye stalks, each with its subtree.
    twitchers: Vec<Vec<usize>>,
    /// For each part, whether an arm or a hand carries it.
    pub arm_part: Vec<bool>,
    /// For each part, whether the head carries it.
    pub head_part: Vec<bool>,
}

/// A bone and every bone below it.
fn subtree(robot: &Model, root: usize) -> Vec<usize> {
    let mut inside = vec![false; robot.bones.len()];
    inside[root] = true;
    for (i, bone) in robot.bones.iter().enumerate().skip(root + 1) {
        if bone.parent.is_some_and(|p| inside[p]) {
            inside[i] = true;
        }
    }
    (0..inside.len()).filter(|i| inside[*i]).collect()
}

/// The bones a part follows.
fn part_bones(skin: &Skin) -> Vec<usize> {
    match skin {
        Skin::Rigid { bone } => vec![*bone],
        Skin::Skinned { joints, weights } => {
            let mut bones: Vec<usize> = joints
                .iter()
                .zip(weights)
                .flat_map(|(j, w)| (0..4).filter(|k| w[*k] > 0.0).map(|k| j[k] as usize))
                .collect();
            bones.sort_unstable();
            bones.dedup();
            bones
        }
        _ => Vec::new(),
    }
}

/// The translation of a bone matrix: where the joint is in the pose.
pub fn joint(m: &[f64; 16]) -> V3 {
    [m[12], m[13], m[14]]
}

/// A rest point that follows `bone`, where the pose puts it.
pub fn posed(robot: &Model, pose: &Pose, bone: usize, rest: V3) -> V3 {
    m_apply(&pose.bones[bone], sub(rest, robot.bones[bone].joint))
}

/// Turns every bone of `tree` by `q` about the point `centre`, by `weight`
/// of the way.
fn turn(pose: &mut Pose, tree: &[usize], centre: V3, q: Quat, weight: f64) {
    let q = q_slerp(IDENTITY, q, weight.clamp(0.0, 1.0));
    let w = compose(sub(centre, q_rotate(q, centre)), q, [1.0; 3]);
    for &b in tree {
        pose.bones[b] = m_mul(&w, &pose.bones[b]);
    }
}

/// The shortest rotation taking the direction of `from` to that of `to`.
fn arc(from: V3, to: V3) -> Quat {
    q_from_unit_vectors(normalize(from), normalize(to))
}

impl Rig {
    pub fn new(robot: &Model) -> Self {
        let mut arm_part = vec![false; robot.parts.len()];
        let mut arms = Vec::new();
        for rig in &robot.motion.arms {
            let upper_tree = subtree(robot, rig.upper);
            let wrist_tree = subtree(robot, rig.wrist);
            let anchor = robot
                .anchor(if rig.side < 0.0 { "hand.L" } else { "hand.R" })
                .expect("every arm has a hand anchor");
            let bone = anchor.bone.expect("a hand anchor follows its wrist");
            let centre = add(robot.bones[bone].joint, anchor.offset);
            let mut grip = Vec::new();
            let mut parts = Vec::new();
            for (i, part) in robot.parts.iter().enumerate() {
                let bones = part_bones(&part.skin);
                if bones.iter().any(|b| upper_tree.contains(b)) {
                    arm_part[i] = true;
                    parts.push(i);
                }
                if let Skin::Rigid { bone } = part.skin {
                    if wrist_tree.contains(&bone) {
                        grip.extend(part.mesh.positions.iter().map(|p| (bone, *p)));
                    }
                }
            }
            arms.push(Arm {
                side: rig.side,
                upper: rig.upper,
                fore: rig.fore,
                elbow: rig.elbow,
                centre: (bone, centre),
                grip,
                upper_tree,
                fore_tree: subtree(robot, rig.fore),
                parts,
            });
        }
        let body = robot.bone("body").expect("every robot has a body bone");
        let head = robot.bone("head").expect("every robot has a head bone");
        let head_tree = subtree(robot, head);
        let head_part = robot
            .parts
            .iter()
            .map(|p| part_bones(&p.skin).iter().all(|b| head_tree.contains(b)))
            .collect();
        let twitchers = robot
            .bones
            .iter()
            .enumerate()
            .filter(|(_, b)| b.name.starts_with("antenna.") || b.name.starts_with("stalk."))
            .map(|(i, _)| subtree(robot, i))
            .collect();
        Self {
            arms,
            body_tree: subtree(robot, body),
            head_tree,
            twitchers,
            arm_part,
            head_part,
        }
    }

    /// The names of the antennas and eye stalks that twitch.
    pub fn twitcher_names<'r>(&self, robot: &'r Model) -> Vec<&'r str> {
        self.twitchers
            .iter()
            .map(|tree| robot.bones[tree[0]].name.as_str())
            .collect()
    }

    /// Where the pose puts the arm's hand centre.
    pub fn centre(&self, robot: &Model, pose: &Pose, arm: &Arm) -> V3 {
        posed(robot, pose, arm.centre.0, arm.centre.1)
    }

    /// The height of the lowest point of the arm's hand in the pose.
    pub fn hand_low(&self, robot: &Model, pose: &Pose, arm: &Arm) -> f64 {
        arm.grip
            .iter()
            .map(|(b, p)| posed(robot, pose, *b, *p)[1])
            .fold(f64::INFINITY, f64::min)
    }

    /// How far the hand's points lie from its centre at most.
    pub fn hand_radius(&self, arm: &Arm) -> f64 {
        arm.grip
            .iter()
            .map(|(_, p)| distance(*p, arm.centre.1))
            .fold(0.0, f64::max)
    }

    /// The arm's reach in the pose: from the shoulder to the hand's centre
    /// with the arm straight.
    pub fn length(&self, robot: &Model, pose: &Pose, arm: &Arm) -> f64 {
        let s = joint(&pose.bones[arm.upper]);
        let h = self.centre(robot, pose, arm);
        if arm.elbow {
            let e = joint(&pose.bones[arm.fore]);
            distance(e, s) + distance(h, e)
        } else {
            distance(h, s)
        }
    }

    /// The shoulder in the pose.
    pub fn shoulder(&self, pose: &Pose, arm: &Arm) -> V3 {
        joint(&pose.bones[arm.upper])
    }

    /// Where the arm's hand centre rests on a keyboard whose home row lies
    /// at `x` across and `z` deep, or `None` when the arm cannot reach it:
    /// the elbow bent so the shoulder-to-hand line is [`BEND`] of the arm,
    /// and the hand at the height the pose holds it, raised only where
    /// reaching needs it, but never within [`LOWEST_SLOPE`] of the arm's
    /// length of shoulder height. An arm without an elbow is straight, so
    /// its reach alone sets the hand's height.
    pub fn home(&self, robot: &Model, pose: &Pose, arm: &Arm, x: f64, z: f64) -> Option<V3> {
        let s = self.shoulder(pose, arm);
        let len = self.length(robot, pose, arm);
        let r = if arm.elbow { BEND * len } else { len };
        let (dx, dz) = (x - s[0], z - s[2]);
        let dy2 = r * r - dx * dx - dz * dz;
        let lowest = LOWEST_SLOPE * len;
        if dy2 < lowest * lowest {
            return None;
        }
        let reach = s[1] - dy2.sqrt();
        let hang = self.centre(robot, pose, arm)[1];
        let y = if arm.elbow {
            reach.max(hang).min(s[1] - lowest)
        } else {
            reach
        };
        Some([x, y, z])
    }

    /// Turns the arm's bones so its hand centre lands on `target`, or as
    /// near as the arm reaches, by `weight` of the way.
    pub fn solve(&self, robot: &Model, pose: &mut Pose, arm: &Arm, target: V3, weight: f64) {
        let s = self.shoulder(pose, arm);
        let h = self.centre(robot, pose, arm);
        if !arm.elbow {
            turn(
                pose,
                &arm.upper_tree,
                s,
                arc(sub(h, s), sub(target, s)),
                weight,
            );
            return;
        }
        let e = joint(&pose.bones[arm.fore]);
        let (l1, l2) = (distance(e, s), distance(h, e));
        let to = sub(target, s);
        let d = length(to).clamp((l1 - l2).abs() * 1.001 + 1e-9, (l1 + l2) * 0.999);
        let u = normalize(to);
        // The elbow sits off the shoulder-to-hand line, toward the pole:
        // down, a little out to its own side and a little back.
        let along = (l1 * l1 - l2 * l2 + d * d) / (2.0 * d);
        let off = (l1 * l1 - along * along).max(0.0).sqrt();
        let pole = [0.35 * arm.side, -1.0, -0.35];
        let mut p = sub(pole, scale(u, dot(pole, u)));
        if length(p) < 1e-9 {
            p = cross(u, [1.0, 0.0, 0.0]);
        }
        let elbow = add(add(s, scale(u, along)), scale(normalize(p), off));
        turn(
            pose,
            &arm.upper_tree,
            s,
            arc(sub(e, s), sub(elbow, s)),
            weight,
        );
        let e = joint(&pose.bones[arm.fore]);
        let h = self.centre(robot, pose, arm);
        let reached = add(s, scale(u, d));
        turn(
            pose,
            &arm.fore_tree,
            e,
            arc(sub(h, e), sub(reached, e)),
            weight,
        );
    }

    /// [`Rig::solve`], then the target raised or lowered, twice, until the
    /// hand's lowest point sits at the height `surface`.
    pub fn place(
        &self,
        robot: &Model,
        pose: &mut Pose,
        arm: &Arm,
        target: V3,
        surface: f64,
        weight: f64,
    ) {
        let start = pose.bones.clone();
        let mut target = target;
        for pass in 0..3 {
            if pass > 0 {
                pose.bones.clone_from(&start);
            }
            self.solve(robot, pose, arm, target, weight);
            target[1] += surface - self.hand_low(robot, pose, arm);
        }
    }

    /// Leans the trunk forward by `degrees` about the body's joint.
    fn lean(&self, pose: &mut Pose, degrees: f64) {
        let centre = joint(&pose.bones[self.body_tree[0]]);
        let q = q_from_axis_angle([1.0, 0.0, 0.0], degrees * DEG);
        turn(pose, &self.body_tree, centre, q, 1.0);
    }

    /// `pose` leaning in and nodding as far as the typing layer leans a
    /// robot that cannot type.
    pub fn leaning(&self, pose: &Pose) -> Pose {
        let mut ahead = pose.clone();
        self.lean(&mut ahead, LEAN.1 + LEAN_BOB);
        self.look(&mut ahead, NOD, 0.0);
        self.level(&mut ahead, 1.0);
        ahead
    }

    /// `pose` leaning in as the typing layer leans a robot that types.
    pub fn typing(&self, pose: &Pose) -> Pose {
        let mut pose = pose.clone();
        self.lean(&mut pose, LEAN.0);
        self.level(&mut pose, 1.0);
        pose
    }

    /// Lifts the head, `weight` of the way, until its face points down by
    /// no more than [`HEAD_PITCH`]: the working posture, the lean and the
    /// nods together would otherwise tip a big boxy head far enough to
    /// read as falling. The head's turn to either side is kept.
    fn level(&self, pose: &mut Pose, weight: f64) {
        let m = &pose.bones[self.head_tree[0]];
        let forward = normalize([m[8], m[9], m[10]]);
        let flat = normalize([forward[0], 0.0, forward[2]]);
        let limit = HEAD_PITCH * DEG;
        if length(flat) == 0.0 || -forward[1] <= sin(limit) {
            return;
        }
        let want = add(
            scale(flat, avatar_3d::motion::math::cos(limit)),
            [0.0, -sin(limit), 0.0],
        );
        let centre = joint(m);
        turn(pose, &self.head_tree, centre, arc(forward, want), weight);
    }

    /// The posed points of the arm's hand.
    pub fn grip(&self, robot: &Model, pose: &Pose, arm: &Arm) -> Vec<V3> {
        arm.grip
            .iter()
            .map(|(b, p)| posed(robot, pose, *b, *p))
            .collect()
    }

    /// The parts the arm carries, its hand included.
    pub fn arm_parts<'s>(&self, arm: &'s Arm) -> &'s [usize] {
        &arm.parts
    }

    /// Turns the head `yaw` degrees toward +x, as a glance does.
    pub fn glance(&self, pose: &mut Pose, yaw: f64) {
        self.look(pose, 0.0, yaw);
    }

    /// Turns the head by `pitch` degrees (positive looks down) and `yaw`
    /// degrees (positive looks toward +x) about its joint.
    fn look(&self, pose: &mut Pose, pitch: f64, yaw: f64) {
        let centre = joint(&pose.bones[self.head_tree[0]]);
        let q = q_mul(
            q_from_axis_angle([0.0, 1.0, 0.0], yaw * DEG),
            q_from_axis_angle([1.0, 0.0, 0.0], pitch * DEG),
        );
        turn(pose, &self.head_tree, centre, q, 1.0);
    }
}

/// A turn of the head, for a stretch of the script.
#[derive(Clone, Copy, Debug)]
pub struct Glance {
    /// Seconds.
    pub start: f64,
    /// Seconds, the turns in and out included.
    pub length: f64,
    /// Degrees, positive looking down.
    pub pitch: f64,
    /// Degrees, positive toward +x.
    pub yaw: f64,
}

/// What the typist does beside typing: glances, and stretches in which the
/// typing layer steps aside for a reaction the actor plays.
#[derive(Clone, Debug, Default)]
pub struct Script {
    pub glances: Vec<Glance>,
    /// Start and end of each reaction, in seconds.
    pub reactions: Vec<(f64, f64)>,
}

impl Script {
    /// How much a glance turns the head at `t`, as pitch and yaw degrees.
    fn glance(&self, t: f64) -> (f64, f64) {
        self.glances.iter().fold((0.0, 0.0), |(p, y), g| {
            let ease = 0.3_f64.min(0.5 * g.length);
            let k = smooth((t - g.start) / ease) * smooth((g.start + g.length - t) / ease);
            (p + k * g.pitch, y + k * g.yaw)
        })
    }

    /// The typing layer's weight at `t`: 1, falling to 0 over 0.25 s
    /// before each reaction and rising back over 0.4 s after it.
    fn weight(&self, t: f64) -> f64 {
        self.reactions.iter().fold(1.0, |w, (start, end)| {
            let before = smooth((start - t) / 0.25);
            let after = smooth((t - end) / 0.4);
            w * if t < *start { before } else { after }
        })
    }
}

/// How the typing layer poses one robot at its station.
pub struct Typist<'a> {
    robot: &'a Model,
    rig: &'a Rig,
    /// Each arm's place on the keys, in `rig.arms` order, or `None` for an
    /// arm with no keys to reach.
    homes: Vec<Option<Home>>,
    /// How high a hand lifts between taps.
    lift: f64,
    /// Seed of the robot's tap pattern and twitches.
    seed: u32,
    /// The keys' centres, across and in depth.
    keys: Vec<[f64; 2]>,
    pub script: Script,
}

/// The burst envelope at `t`: 1 while a burst types, easing to 0 over the
/// pause between bursts.
fn burst(t: f64) -> f64 {
    let period = BURST.0 + BURST.1;
    let x = t.rem_euclid(period);
    if x < BURST.0 {
        smooth(x / 0.25).min(smooth((BURST.0 - x) / 0.25))
    } else {
        0.0
    }
}

/// How far down a typing hand pushes its key, 0 to 1, a share `f` through
/// its tap: quickly down once the hand lands, and up again as it leaves.
fn press(f: f64) -> f64 {
    smooth(f / 0.06) * smooth((DWELL - f) / 0.12)
}

impl<'a> Typist<'a> {
    /// A typist for `robot` at `station`, which places the hands' homes and
    /// the keys; `seed` picks the robot's own taps.
    pub fn new(robot: &'a Model, rig: &'a Rig, station: &Station, seed: u32) -> Self {
        let lift = 0.025 * robot.motion.height;
        Self {
            robot,
            rig,
            homes: station.homes.clone(),
            lift,
            seed,
            keys: station.keys.iter().map(|k| k.1).collect(),
            script: Script::default(),
        }
    }

    /// The keys pressed at `t`, each a point across and in depth with how
    /// far down it pushes, 0 to 1: under each typing hand while it rests on
    /// a key; for a robot with no hand on keys, a key at random every half
    /// tap, as if typed by radio.
    pub fn presses(&self, t: f64) -> Vec<([f64; 2], f64)> {
        let w = self.script.weight(t);
        let e = burst(t);
        let mut out = Vec::new();
        if self.types() {
            for (i, home) in self.homes.iter().enumerate() {
                let Some(home) = home else {
                    continue;
                };
                let (k, f) = self.phase(i, t);
                if f < DWELL {
                    let at = lerp3(home.centre, self.key(i, k, home), e);
                    out.push(([at[0], at[2]], press(f) * e * w));
                }
            }
        } else if !self.keys.is_empty() {
            let x = t / (0.5 * TAP);
            let k = x.floor();
            let f = x - k;
            let pick = hash_unit(self.seed ^ 0x9e37, k as i64) * self.keys.len() as f64;
            let key = self.keys[(pick as usize).min(self.keys.len() - 1)];
            let depth = smooth(f / 0.15) * smooth((0.75 - f) / 0.15);
            out.push((key, depth * e * w));
        }
        out
    }

    /// Which tap arm `i` is on at `t`, and how far through it.
    fn phase(&self, i: usize, t: f64) -> (i64, f64) {
        let offset = if i.is_multiple_of(2) { 0.0 } else { 0.5 * TAP };
        let x = (t + offset) / TAP;
        let k = x.floor();
        (k as i64, x - k)
    }

    /// Whether any hand types.
    pub fn types(&self) -> bool {
        self.homes.iter().any(Option::is_some)
    }

    /// Where tap `k` of arm `i` lands: its home moved by a pseudo-random
    /// share of the home's wander.
    fn key(&self, i: usize, k: i64, home: &Home) -> V3 {
        let s = self.seed.wrapping_add(977 * i as u32);
        let jx = 2.0 * hash_unit(s, k) - 1.0;
        let jz = 2.0 * hash_unit(s, k + 50_021) - 1.0;
        add(home.centre, [jx * home.wander[0], 0.0, jz * home.wander[1]])
    }

    /// The hand's target and the height its lowest point rests at (below
    /// the key tops while it pushes a key down), for arm `i` at `t` while
    /// typing at strength `e`.
    fn tap(&self, i: usize, t: f64, home: &Home, e: f64) -> (V3, f64) {
        let (k, f) = self.phase(i, t);
        let here = self.key(i, k, home);
        if f < DWELL {
            return (
                lerp3(home.centre, here, e),
                home.surface - home.dip * press(f) * e,
            );
        }
        let s = (f - DWELL) / (1.0 - DWELL);
        let next = self.key(i, k + 1, home);
        let at = lerp3(here, next, smooth(s));
        let up = 4.0 * s * (1.0 - s) * self.lift;
        (lerp3(home.centre, at, e), home.surface + e * up)
    }

    /// The pose at `t`: the actor's, with the typing layer over it.
    pub fn pose(&self, actor: &Actor<'_>, t: f64) -> Pose {
        let robot = self.robot;
        let rig = self.rig;
        let mut pose = actor.evaluate(t);
        let w = self.script.weight(t);
        let e = burst(t);
        let typing = self.types();
        // The trunk leans in; a robot that cannot type leans further and
        // bobs to the rhythm of the bursts.
        let lean = if typing {
            LEAN.0
        } else {
            LEAN.1 + LEAN_BOB * e * (0.5 + 0.5 * sin(t * std::f64::consts::TAU / (2.0 * TAP)))
        };
        rig.lean(&mut pose, w * lean);
        // A slight nod with the bursts, the head lifted if it then tips too
        // far, and the glances.
        let nod = NOD * e * (0.5 + 0.5 * sin(t * std::f64::consts::TAU / 0.9));
        rig.look(&mut pose, w * nod, 0.0);
        rig.level(&mut pose, w);
        let (pitch, yaw) = self.script.glance(t);
        rig.look(&mut pose, w * pitch, w * yaw);
        if !typing {
            self.twitch(&mut pose, t, w);
        }
        for (i, arm) in rig.arms.iter().enumerate() {
            let Some(home) = &self.homes[i] else {
                continue;
            };
            let (target, surface) = self.tap(i, t, home, e);
            rig.place(robot, &mut pose, arm, target, surface, w);
        }
        pose
    }

    /// Quick turns of the antennas and eye stalks, each at its own random
    /// moments, strongest while a burst types.
    fn twitch(&self, pose: &mut Pose, t: f64, w: f64) {
        for (i, tree) in self.rig.twitchers.iter().enumerate() {
            let seed = self.seed.wrapping_add(7_919 * (i as u32 + 1));
            let x = t / 0.45;
            let k = x.floor();
            let f = x - k;
            let k = k as i64;
            let fire = hash_unit(seed, k) < 0.55;
            if !fire {
                continue;
            }
            let side = 2.0 * hash_unit(seed, k + 31) - 1.0;
            let kick = 4.0 * f * (1.0 - f);
            let degrees = w * (0.4 + 0.6 * burst(t)) * 12.0 * side * kick;
            let centre = joint(&pose.bones[tree[0]]);
            let q = q_from_axis_angle(normalize([0.3, 0.0, 1.0]), degrees * DEG);
            turn(pose, tree, centre, q, 1.0);
        }
    }
}
