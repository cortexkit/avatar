//! The floor under motion: at every 60 Hz frame of every script, in every
//! mood, no posed vertex of a corpus creature lies more than 0.002 model
//! units below the floor, and while the root is at rest height every
//! vertex of the base cut stays within 0.002 of the floor; the `ground`
//! anchor stays on the floor while the creature hops.

use avatar_3d::model::{Model, Skin};
use avatar_3d::motion::{Actor, Pose, Reaction};
use avatar_small_robots::{Mood, MOODS};

use crate::motion::corpus_models;
use crate::poses::{scripts, Script};

/// How far below the floor a posed vertex may lie, in model units.
const FLOOR: f64 = 0.002;

/// One vertex ready to pose: its bones, weights and position relative to
/// each bone's joint.
pub struct Vertex {
    pulls: Vec<(usize, f64, [f64; 3])>,
    /// Whether it rests on the base cut, at height 0.
    base: bool,
}

/// Every vertex of every part, each rest position and skin once.
pub fn vertices(model: &Model) -> Vec<Vertex> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for part in &model.parts {
        for (v, p) in part.mesh.positions.iter().enumerate() {
            let pulls: Vec<(usize, f64)> = match &part.skin {
                Skin::Rigid { bone } => vec![(*bone, 1.0)],
                Skin::Skinned { joints, weights } => joints[v]
                    .iter()
                    .zip(&weights[v])
                    .filter(|(_, w)| **w != 0.0)
                    .map(|(j, w)| (*j as usize, *w))
                    .collect(),
                _ => panic!("a part is rigid or skinned"),
            };
            let key: Vec<u64> = p
                .iter()
                .map(|x| x.to_bits())
                .chain(pulls.iter().flat_map(|(b, w)| [*b as u64, w.to_bits()]))
                .collect();
            if !seen.insert(key) {
                continue;
            }
            out.push(Vertex {
                pulls: pulls
                    .into_iter()
                    .map(|(b, w)| {
                        let j = model.bones[b].joint;
                        (b, w, [p[0] - j[0], p[1] - j[1], p[2] - j[2]])
                    })
                    .collect(),
                base: p[1] == 0.0,
            });
        }
    }
    out
}

/// A vertex's posed height.
fn height(pose: &Pose, v: &Vertex) -> f64 {
    v.pulls
        .iter()
        .map(|(b, w, l)| {
            let m = &pose.bones[*b];
            w * (m[1] * l[0] + m[5] * l[1] + m[9] * l[2] + m[13])
        })
        .sum()
}

/// Checks the floor rule in one pose.
pub fn check(model: &Model, vertices: &[Vertex], pose: &Pose, label: &str) {
    let root = model.bone("root").expect("a root bone");
    let resting = pose.bones[root][13] == 0.0;
    for v in vertices {
        let y = height(pose, v);
        assert!(y >= -FLOOR, "{label}: a vertex lies at {y}");
        if resting && v.base {
            assert!(y <= FLOOR, "{label}: the base lifts to {y}");
        }
    }
}

fn floor_holds(which: impl Fn(Script) -> bool) {
    for (id, model) in corpus_models() {
        let vertices = vertices(&model);
        assert!(vertices.iter().any(|v| v.base), "{id} stands on a base");
        for mood in MOODS {
            for script in scripts().into_iter().filter(|s| which(*s)) {
                let actor = script.actor(&model, mood);
                for t in script.frames(&model) {
                    let label = format!("{id} {mood:?} {} at {t}", script.name());
                    check(&model, &vertices, &actor.evaluate(t), &label);
                }
            }
        }
    }
}

#[test]
fn the_floor_holds_through_idle_and_reactions() {
    floor_holds(|s| matches!(s, Script::Idle | Script::React(_)));
}

#[test]
fn the_floor_holds_through_status_loops() {
    floor_holds(|s| matches!(s, Script::Loop(_)));
}

#[test]
fn the_floor_holds_through_mood_changes_settles_and_speech() {
    floor_holds(|s| {
        matches!(
            s,
            Script::MoodChange | Script::Composed | Script::Settle(_) | Script::Speech
        )
    });
}

/// The `ground` anchor follows no bone, so it stays at the contact point
/// while the root leaves the floor.
#[test]
fn the_ground_anchor_stays_put_through_a_hop() {
    for (id, model) in corpus_models() {
        let ground = model.anchor("ground").expect("a ground anchor");
        assert_eq!((ground.bone, ground.offset), (None, [0.0; 3]), "{id}");
        let root = model.bone("root").unwrap();
        let mut actor = Actor::new(&model, Mood::Neutral);
        actor.play(0.0, Reaction::Done);
        let apex = actor.evaluate(model.motion.reaction(Reaction::Done).peak.unwrap());
        assert!(apex.bones[root][13] > 0.0, "{id}: the root rises");
    }
}
