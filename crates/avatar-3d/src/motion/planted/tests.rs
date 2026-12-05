//! Checks of the planted floor rule: the lifting axis, the chains' point
//! sets against a check of every vertex a chain weights, and hand-made
//! fixtures for the vertical axis and the rest blend.
//!
//! The rule reports what it does through a log each test thread may turn
//! on, so a test sees each chain's crossing before it is corrected.

use std::cell::RefCell;

use avatar_small_robots::{Mood, GENOME_LEN, MOODS};

use super::*;
use crate::mesh::Mesh;
use crate::model::{BuildOptions, Model};
use crate::motion::math::{cos, dot, q_rotate, sin, DEG};
use crate::motion::{
    Actor, BoneOffset, Idle, MoodPose, Motion, MotionParams, Rest, REACTIONS, STATUS_LOOPS,
};

// The mesh tests load the same corpus reader; each test module keeps its
// own copy rather than reaching into the other's.
#[allow(clippy::duplicate_mod)]
#[path = "../../../examples/wild_pins/meshes.rs"]
mod meshes;

/// What the rule did while a log was on.
#[derive(Default)]
struct Log {
    /// For each chain looked at, before its correction: its root bone,
    /// whether any vertex it weights crosses the floor, and whether any of
    /// its points does.
    checks: Vec<(usize, bool, bool)>,
    /// What each chain's correction did, by root bone.
    outcomes: Vec<(usize, Outcome)>,
    /// The blend factor of each blend toward rest.
    blends: Vec<f64>,
}

thread_local! {
    static LOG: RefCell<Option<Log>> = const { RefCell::new(None) };
}

/// Runs `f` with the log on and returns what it logged.
fn logged(f: impl FnOnce()) -> Log {
    LOG.with(|l| *l.borrow_mut() = Some(Log::default()));
    f();
    LOG.with(|l| l.borrow_mut().take()).expect("the log was on")
}

/// Whether any vertex any of the chain's bones weights lies more than
/// [`FLOOR_GIVE`] below the floor: every such vertex of every part, posed
/// one by one.
fn every_weighted_vertex_crosses(chain: &Chain, b: &Build) -> bool {
    let (parts, bones) = (&b.robot.parts, &b.robot.bones);
    parts.iter().any(|part| {
        part.mesh.positions.iter().enumerate().any(|(v, rest)| {
            pulls(part, v)
                .iter()
                .any(|(bone, _)| chain.bones.contains(bone))
                && posed_height(part, v, *rest, bones, &b.world) < -FLOOR_GIVE
        })
    })
}

pub(super) fn before_chain(chain: &Chain, b: &Build) {
    LOG.with(|l| {
        if let Some(log) = l.borrow_mut().as_mut() {
            let full = every_weighted_vertex_crosses(chain, b);
            log.checks
                .push((chain.bones[0], full, chain_crosses(chain, b)));
        }
    });
}

pub(super) fn after_chain(chain: &Chain, outcome: Outcome) {
    LOG.with(|l| {
        if let Some(log) = l.borrow_mut().as_mut() {
            log.outcomes.push((chain.bones[0], outcome));
        }
    });
}

pub(super) fn after_whole(f: f64) {
    LOG.with(|l| {
        if let Some(log) = l.borrow_mut().as_mut() {
            log.blends.push(f);
        }
    });
}

/// The height of `tip` above `root` after the chain between them turns
/// by `degrees` about `axis`.
fn tip_height_after(root: V3, tip: V3, axis: V3, degrees: f64) -> f64 {
    q_rotate(q_from_axis_angle(axis, degrees * DEG), sub(tip, root))[1]
}

#[test]
fn a_turn_about_the_lift_axis_raises_the_tip() {
    for (root, tip) in [
        ([0.3, 0.5, 0.1], [0.8, 0.2, 0.3]),
        ([-0.3, 0.5, 0.1], [-0.8, 0.1, -0.2]),
        ([0.0, 0.5, 0.0], [0.0, 0.2, 0.4]),
    ] {
        let axis = lift_axis(root, tip);
        assert!((length(axis) - 1.0).abs() < 1e-12);
        assert_eq!(axis[1], 0.0, "the axis is horizontal");
        assert!(
            dot(axis, sub(tip, root)).abs() < 1e-12,
            "square to the chain"
        );
        let before = tip[1] - root[1];
        for degrees in [1.0, 30.0, 60.0, 90.0] {
            assert!(tip_height_after(root, tip, axis, degrees) > before);
        }
    }
}

#[test]
fn a_vertical_chain_turns_about_z_away_from_the_mirror_plane() {
    // Hanging down on the right: a positive turn swings the tip to +x.
    let axis = lift_axis([0.4, 0.5, 0.1], [0.4, 0.1, 0.1]);
    assert_eq!(axis, [0.0, 0.0, 1.0]);
    let d = q_rotate(q_from_axis_angle(axis, 30.0 * DEG), [0.0, -0.4, 0.0]);
    assert!(d[0] > 0.0 && d[1] > -0.4);
    // Hanging down on the left: the tip swings to −x.
    let axis = lift_axis([-0.4, 0.5, 0.1], [-0.4, 0.1, 0.1]);
    assert_eq!(axis, [0.0, 0.0, -1.0]);
    let d = q_rotate(q_from_axis_angle(axis, 0.5), [0.0, -0.4, 0.0]);
    assert!(d[0] < 0.0);
    // A horizontal part far shorter than 1e-9 of the length still counts
    // as vertical.
    let axis = lift_axis([0.4, 0.5, 0.0], [0.4 + 1e-12, 0.1, 0.0]);
    assert_eq!(axis, [0.0, 0.0, 1.0]);
}

/// Every 1/60 s from 0 to `end`, and `end` itself.
fn frames(end: f64) -> Vec<f64> {
    let mut out: Vec<f64> = (0..)
        .map(|k| f64::from(k) / 60.0)
        .take_while(|t| *t <= end)
        .collect();
    if out.last() != Some(&end) {
        out.push(end);
    }
    out
}

/// The scripts the point sets are checked through, each with its name and
/// end: each reaction, each status loop for two periods, a mood change,
/// and a settle awake and asleep over the working loop.
fn scripts(model: &Model, mood: Mood) -> Vec<(String, Actor<'_>, f64)> {
    let next = MOODS[(MOODS.iter().position(|x| *x == mood).unwrap() + 1) % MOODS.len()];
    let mut out: Vec<(String, Actor, f64)> = Vec::new();
    for r in REACTIONS {
        let mut a = Actor::new(model, mood);
        a.play(0.0, r);
        out.push((r.name().into(), a, model.motion.reaction(r).duration));
    }
    for l in STATUS_LOOPS {
        let mut a = Actor::new(model, mood);
        a.set_loop(0.0, Some(l));
        let end = 2.0 * model.motion.status_loop(l).duration;
        out.push((format!("loop.{}", l.name()), a, end));
    }
    let mut a = Actor::new(model, mood);
    a.set_mood(1.0, next);
    out.push(("mood-change".into(), a, 3.0));
    for rest in [Rest::Awake, Rest::Asleep] {
        let mut a = Actor::new(model, mood);
        a.set_loop(0.0, Some(STATUS_LOOPS[0]));
        a.settle(1.0, rest);
        out.push((format!("settle.{}", rest.name()), a, 5.0));
    }
    out
}

/// Runs `scripts` at every 60 Hz frame, panicking where a chain whose
/// weighted vertices cross the floor has no point crossing it; returns
/// the number of such crossings and of chain checks.
fn check_point_sets(label: &str, scripts: &[(String, Actor, f64)]) -> (usize, usize) {
    let (mut crossings, mut checks) = (0, 0);
    for (name, actor, end) in scripts {
        for t in frames(*end) {
            let log = logged(|| {
                actor.evaluate(t);
            });
            for (bone, full, points) in log.checks {
                checks += 1;
                if full {
                    crossings += 1;
                    assert!(
                        points,
                        "{label} {name} at {t}: the chain at bone {bone} crosses but its \
                         points do not"
                    );
                }
            }
        }
    }
    (crossings, checks)
}

fn corpus_model(genome: &[u8; GENOME_LEN]) -> Model {
    crate::wild::build_with(
        genome,
        avatar_svg::wild::Generation::V3,
        BuildOptions::untextured(),
    )
    .expect("the corpus builds")
}

/// At every 60 Hz frame of each reaction, status loop, mood change and
/// settle, in every mood, every chain of every corpus creature whose
/// weighted vertices cross the floor before its correction has a point
/// that crosses it too. Those scripts never bring a limb down to the
/// floor, so the same check runs on the corpus creatures stooped: each
/// mood's posture sinks the trunk 0.4 of the height into the floor,
/// pitches it 30° forward and drops every limb 60° at its root, which
/// drives chains into the floor.
#[test]
fn chain_points_find_every_crossing_the_full_check_finds() {
    let (mut crossings, mut checks) = (0, 0);
    let (mut stooped_crossings, mut stooped_checks) = (0, 0);
    for (id, genome) in meshes::corpus() {
        let model = corpus_model(&genome);
        for mood in MOODS {
            let (c, n) = check_point_sets(&format!("{id} {mood:?}"), &scripts(&model, mood));
            crossings += c;
            checks += n;
        }
        let mut stooped = model.clone();
        let ext = crate::wild::extension(&model);
        let (body, chest) = (model.bone("body").unwrap(), model.bone("chest").unwrap());
        for pose in &mut stooped.motion.moods {
            pose.offsets.push(BoneOffset {
                bone: body,
                rotation: [0.0; 3],
                translation: [0.0, -0.4 * model.motion.height, 0.0],
                scale: [0.0; 3],
            });
            for bone in [body, chest] {
                pose.offsets.push(BoneOffset {
                    bone,
                    rotation: [15.0 * DEG, 0.0, 0.0],
                    translation: [0.0; 3],
                    scale: [0.0; 3],
                });
            }
            for limb in &ext.limbs {
                let Some(bones) = limb.bones else { continue };
                let side = match limb.side {
                    avatar_svg::wild::layout::Side::Left => -1.0,
                    avatar_svg::wild::layout::Side::Right => 1.0,
                };
                pose.offsets.push(BoneOffset {
                    bone: bones[0],
                    rotation: [0.0, 0.0, -60.0 * DEG * side],
                    translation: [0.0; 3],
                    scale: [0.0; 3],
                });
            }
        }
        let label = format!("{id} stooped");
        let (c, n) = check_point_sets(&label, &scripts(&stooped, Mood::Neutral));
        stooped_crossings += c;
        stooped_checks += n;
    }
    println!("as written: {crossings} crossings in {checks} chain checks");
    println!("stooped: {stooped_crossings} crossings in {stooped_checks} chain checks");
    assert!(
        stooped_crossings > 0,
        "the stooped scripts drive chains into the floor"
    );
}
/// A cuboid from corner `lo` to corner `hi`.
fn cuboid(lo: V3, hi: V3) -> Mesh {
    let corner = |i: usize| [0, 1, 2].map(|k| if i >> k & 1 == 0 { lo[k] } else { hi[k] });
    let positions: Vec<V3> = (0..8).map(corner).collect();
    let triangles = vec![
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    Mesh {
        normals: vec![[0.0, 0.0, 1.0]; 8],
        projection: positions.iter().map(|p| [p[0], p[1]]).collect(),
        positions,
        textured_front: vec![false; triangles.len()],
        triangles,
        pixel_finish: None,
        knit: None,
    }
}

/// A planted creature made by hand: a block on the floor carried by
/// `root`, and on the right a limb hanging straight down from 0.5 to 0.05
/// on three bones under `body`, its upper end on the first and its lower
/// end on the last. Its neutral posture moves `body`, and so the limb,
/// down by `drop`.
fn hanging_limb(drop: f64) -> Model {
    let bones = vec![
        Bone::new("root", None, [0.0; 3]),
        Bone::new("body", Some(0), [0.0; 3]),
        Bone::new("limb.0.R.0", Some(1), [0.5, 0.5, 0.0]),
        Bone::new("limb.0.R.1", Some(2), [0.5, 0.3, 0.0]),
        Bone::new("limb.0.R.2", Some(3), [0.5, 0.15, 0.0]),
    ];
    let block = Part::new(
        "block",
        0,
        cuboid([-0.3, 0.0, -0.3], [0.3, 0.6, 0.3]),
        Skin::Rigid { bone: 0 },
    );
    let mesh = cuboid([0.45, 0.05, -0.05], [0.55, 0.5, 0.05]);
    let influences: Vec<Vec<(usize, f64)>> = mesh
        .positions
        .iter()
        .map(|p| vec![(if p[1] > 0.3 { 2 } else { 4 }, 1.0)])
        .collect();
    let skin = Skin::blended(&mesh.positions, &influences);
    let parts = vec![block, Part::new("limb", 0, mesh, skin)];
    let chain = Chain::new(&parts, &bones, vec![2, 3, 4], [0.5, 0.05, 0.0]);
    let floor = PlantedFloor::new(&parts, &bones, 1, 0.15, vec![chain]);
    let moods = MOODS
        .iter()
        .map(|&mood| MoodPose {
            mood,
            offsets: if mood == Mood::Neutral {
                vec![BoneOffset {
                    bone: 1,
                    rotation: [0.0; 3],
                    translation: [0.0, -drop, 0.0],
                    scale: [0.0; 3],
                }]
            } else {
                Vec::new()
            },
            status: avatar_small_robots::layout::Status::Off,
            leds: [avatar_small_robots::layout::Status::Off; 4],
            lit: false,
            rays: false,
            thrust: 0.0,
            landed: true,
            entry: None,
        })
        .collect();
    let motion = Motion {
        params: MotionParams::new(&[0; GENOME_LEN]),
        height: 0.6,
        idle: Idle {
            breathe_bone: 1,
            breathe_amp: 0.0,
            breathe_lift: 0.0,
            sway_bone: 1,
            sway_degrees: 0.0,
            glance_bone: 1,
            glance_yaw: 0.0,
            glance_pitch: 0.0,
            extra: Vec::new(),
        },
        moods,
        reactions: Vec::new(),
        loops: Vec::new(),
        arms: Vec::new(),
        exhaust: None,
        floor: FloorRule::Planted(floor),
        face: true,
        talks: true,
    };
    Model::new(
        parts,
        Vec::new(),
        bones,
        Vec::new(),
        vec![0],
        Vec::new(),
        motion,
    )
}

/// Every vertex of the hand-made creature in a pose.
fn posed_points(model: &Model, world: &[M4]) -> Vec<(usize, V3, V3)> {
    let mut out = Vec::new();
    for (i, part) in model.parts.iter().enumerate() {
        for (v, rest) in part.mesh.positions.iter().enumerate() {
            let mut p = [0.0; 3];
            for (bone, w) in pulls(part, v) {
                let l = sub(*rest, model.bones[bone].joint);
                let q = crate::motion::math::m_apply(&world[bone], l);
                for k in 0..3 {
                    p[k] += w * q[k];
                }
            }
            out.push((i, *rest, p));
        }
    }
    out
}

/// A limb hanging straight down, pushed into the floor by its parent,
/// turns about the model z axis, outward, by the least angle that clears
/// the floor.
#[test]
fn a_vertical_limb_turns_about_the_fallback_axis() {
    let model = hanging_limb(0.1);
    let FloorRule::Planted(floor) = &model.motion.floor else {
        unreachable!()
    };
    assert_eq!(floor.chains[0].axis, [0.0, 0.0, 1.0]);
    let actor = Actor::new(&model, Mood::Neutral).without_idle();
    let mut pose = None;
    let log = logged(|| pose = Some(actor.evaluate(0.0)));
    let pose = pose.expect("posed");
    assert_eq!(log.checks, vec![(2, true, true)]);
    let [(2, Outcome::Turned(angle))] = log.outcomes[..] else {
        panic!("the chain turned: {:?}", log.outcomes);
    };
    assert!(angle > 0.0 && angle < CHAIN_TURN, "{angle}");
    assert!(log.blends.is_empty(), "no blend toward rest");
    let mut lowest = f64::INFINITY;
    for (part, rest, p) in posed_points(&model, &pose.bones) {
        lowest = lowest.min(p[1]);
        if part == 1 {
            assert!((p[2] - rest[2]).abs() < 1e-12, "the turn is about z");
            if rest[1] < 0.3 {
                assert!(p[0] > rest[0], "the lower end swings outward");
            }
        }
    }
    assert!(lowest >= -FLOOR_GIVE - 1e-12, "{lowest}");
    // The least angle: a little less turn leaves the floor crossed.
    let low = 0.4 - 0.05 * sin(angle * DEG) - 0.45 * cos(angle * DEG);
    assert!(
        (-FLOOR_GIVE - 1e-9..-FLOOR_GIVE + 1e-5).contains(&low),
        "{low}"
    );
}

/// A limb its posed parent holds wholly below the floor clears it at no
/// turn: it takes its rest rotations, and the blend toward rest lifts the
/// creature out of the floor.
#[test]
fn a_chain_that_cannot_clear_ends_floor_safe_through_the_rest_blend() {
    let model = hanging_limb(0.6);
    let actor = Actor::new(&model, Mood::Neutral).without_idle();
    let mut pose = None;
    let log = logged(|| pose = Some(actor.evaluate(0.0)));
    let pose = pose.expect("posed");
    assert_eq!(log.outcomes, vec![(2, Outcome::Rest)]);
    let [f] = log.blends[..] else {
        panic!("one blend toward rest: {:?}", log.blends);
    };
    // The limb's lower end, 0.05 up at rest, lies 0.6 · (1 − f) lower.
    assert!((0.05 - 0.6 * (1.0 - f) + FLOOR_GIVE).abs() < 1e-6, "{f}");
    let lowest = posed_points(&model, &pose.bones)
        .iter()
        .map(|p| p.2[1])
        .fold(f64::INFINITY, f64::min);
    assert!((-0.002..0.0).contains(&lowest), "{lowest}");
}
