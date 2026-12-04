//! The Wild creatures in motion: pinned poses, poses free of history, each
//! reaction's peak, the hand each class of creature gestures with, face
//! sets that change only under a blink, and talking.

use avatar_3d::model::{talk_opening, talk_slot, BuildOptions, Model, Skin};
use avatar_3d::motion::math::m_apply;
use avatar_3d::motion::{
    pose_bytes, Actor, Channel, Mode, Pose, Reaction, TrackPath, REACTIONS, SWAP_LEAD,
};
use avatar_3d::wild::{self, LimbKind};
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::layout::Side;
use avatar_svg::wild::{probe_genome, GENOME_LEN};

use crate::meshes::corpus;
use crate::models::model;
use crate::poses::{self, scripts, Script, MOOD_CHANGE_AT};
use crate::support::cases;

/// The eyes show shut from this blink on, as a renderer draws them.
const SHUT: f64 = 0.5;

fn bytes(pose: &Pose) -> Vec<u8> {
    pose_bytes(pose).expect("a pose is finite")
}

/// The corpus models, untextured, labelled.
pub fn corpus_models() -> Vec<(String, Model)> {
    corpus()
        .into_iter()
        .map(|(id, genome)| (format!("corpus/{id}"), model(&genome)))
        .collect()
}

#[test]
fn the_poses_match_the_pins() {
    let lines = poses::pose_lines();
    let committed = poses::committed_poses();
    assert_eq!(lines.len(), committed.len(), "the pose inventory differs");
    for (got, want) in lines.iter().zip(&committed) {
        assert_eq!(
            got, want,
            "rerun the wild_pins example with --write if the change is intended"
        );
    }
}

/// A pose asked for directly at any 60 Hz frame of a script equals the
/// pose a sweep through every frame reaches there, the sweeping actor
/// forgetting what it no longer needs at each frame as the stage's does.
#[test]
fn a_direct_query_equals_the_sweep() {
    for (id, model) in corpus_models() {
        for mood in MOODS {
            for script in scripts() {
                let mut sweep = script.actor(&model, mood);
                for t in script.frames(&model) {
                    let swept = bytes(&sweep.evaluate(t));
                    sweep.forget_before(t);
                    let direct = bytes(&script.actor(&model, mood).evaluate(t));
                    assert_eq!(swept, direct, "{id} {mood:?} {} at {t}", script.name());
                }
            }
        }
    }
}

/// Each reaction's channel is a track or the blink, nonzero at its peak,
/// and nowhere larger than there; the jump's apex is one instant.
#[test]
fn each_reactions_channel_is_largest_at_its_peak() {
    for (label, genome) in cases() {
        let model = model(&genome);
        for clip in &model.motion.reactions {
            let peak = clip.peak.expect("every reaction has a peak");
            let channel = clip.channel.expect("every reaction has a channel");
            assert!(
                matches!(channel, Channel::Track { .. } | Channel::Blink),
                "{label} {}",
                clip.name
            );
            let at_peak = clip.channel_at(peak).unwrap();
            assert!(at_peak != 0.0, "{label} {}: zero at its peak", clip.name);
            let strict = clip.name == "done";
            let mut times: Vec<f64> = (0..)
                .map(|k| f64::from(k) / 240.0)
                .take_while(|t| *t <= clip.duration)
                .collect();
            times.push(clip.duration);
            for t in times {
                let v = clip.channel_at(t).unwrap();
                if strict && t != peak {
                    assert!(v < at_peak, "{label} {}: {v} at {t}", clip.name);
                } else {
                    assert!(
                        v <= at_peak + 1e-12 * at_peak.abs().max(1.0),
                        "{label} {}: {v} at {t} exceeds the peak's {at_peak}",
                        clip.name
                    );
                }
            }
        }
    }
}

/// The idle reads the motion bytes as the small robots do: a Wild creature
/// and a robot built from the same genome have the same tempo, phases,
/// seeds, blink period, leading side and energy.
#[test]
fn the_idle_reads_the_motion_bytes_as_the_robots_do() {
    for (label, genome) in cases() {
        let robot = avatar_3d::robot::build_with(&genome, BuildOptions::untextured());
        assert_eq!(model(&genome).motion.params, robot.motion.params, "{label}");
    }
}

/// The class of a creature's hand on `side`: a side limb, a lobe arm, an
/// ear or sprout, or none.
fn hand_class(model: &Model, side: Side) -> &'static str {
    let ext = wild::extension(model);
    let limb = |kind| {
        ext.limbs
            .iter()
            .any(|l| l.kind == kind && l.side == side && l.bones.is_some())
    };
    if limb(LimbKind::Side) {
        "side"
    } else if ext.lobes.iter().any(|l| l.side == side) {
        "lobe"
    } else if limb(LimbKind::Ear) {
        "ear"
    } else {
        "none"
    }
}

/// The bones of the hand on `side`: the side limb's, the lobe arm's or
/// the ear's, each as its anchor's bone last.
fn hand_bones(model: &Model, side: Side) -> Option<Vec<usize>> {
    let ext = wild::extension(model);
    let limb = |kind| {
        ext.limbs
            .iter()
            .find(|l| l.kind == kind && l.side == side && l.bones.is_some())
            .map(|l| l.bones.unwrap().to_vec())
    };
    limb(LimbKind::Side)
        .or_else(|| {
            ext.lobes
                .iter()
                .find(|l| l.side == side)
                .map(|l| vec![l.bone])
        })
        .or_else(|| limb(LimbKind::Ear))
}

/// Probe genomes whose camera-side (+x) hand is of each class, found once
/// among seeds 0 to 1999 by `find_hand_fixtures`: the first seed of each.
const HAND_FIXTURES: [(&str, u64); 4] = [("side", 1), ("lobe", 2), ("ear", 0), ("none", 4)];

/// The first probe genome with no hand on either side, found with them.
const HANDLESS: u64 = 4;

/// Prints each corpus and probe genome's hand classes, and a probe seed of
/// each class not found there, as `HAND_FIXTURES` pins them.
#[test]
#[ignore = "run once to find the hand fixtures"]
fn find_hand_fixtures() {
    let mut found: Vec<(&str, u64)> = Vec::new();
    let mut handless = None;
    for seed in 0..2000 {
        let m = wild::build_with(
            &probe_genome(seed),
            avatar_svg::wild::Generation::V3,
            BuildOptions::untextured(),
        )
        .expect("a probe builds");
        let (r, l) = (hand_class(&m, Side::Right), hand_class(&m, Side::Left));
        if !found.iter().any(|f| f.0 == r) {
            found.push((r, seed));
            println!("{r}\t{seed}");
        }
        if r == "none" && l == "none" && handless.is_none() {
            handless = Some(seed);
            println!("handless\t{seed}");
        }
        if found.len() == 4 && handless.is_some() {
            break;
        }
    }
}

/// The hand anchor on the camera's side lies on the hand its class picks,
/// and hello lifts that hand.
#[test]
fn each_class_gestures_with_its_own_hand() {
    for (class, seed) in HAND_FIXTURES {
        let model = model(&probe_genome(seed));
        assert_eq!(hand_class(&model, Side::Right), class, "probe/{seed}");
        let anchor = model.anchor("hand.R");
        let hello = model.motion.reaction(Reaction::Hello);
        let Some(bones) = hand_bones(&model, Side::Right) else {
            assert!(anchor.is_none(), "probe/{seed}: no hand, no anchor");
            continue;
        };
        let anchor = anchor.expect("a hand has an anchor");
        assert_eq!(anchor.bone, bones.last().copied(), "probe/{seed} {class}");
        assert!(
            hello.tracks.iter().any(|t| t.bone == bones[0]
                && t.path == TrackPath::Rotation
                && t.mode == Mode::Set),
            "probe/{seed}: hello lifts the {class} hand"
        );
    }
}

/// Hand anchors that drift from their hand's skin by more than a quarter
/// of their travel, each with the share it measured, which it may not
/// exceed: a welded side limb whose skin follows its bones only in part
/// (at most 0.66 on the tip's bone), so its tip lags the anchor on that
/// bone.
const DRIFTS: [(&str, f64); 1] = [("probe/55 hand.R", 0.593)];

/// Every hand anchor follows its hand: held up in hello (the camera side)
/// or dropped in blocked (the other side), it stays as close to the hand's
/// skin, the vertices the hand's bones carry at least 0.3 of, as at rest,
/// give or take a quarter of how far it moved.
#[test]
fn the_hand_anchor_follows_its_limb() {
    for (label, genome) in cases() {
        let model = model(&genome);
        for (side, name, reaction) in [
            (Side::Right, "hand.R", Reaction::Hello),
            (Side::Left, "hand.L", Reaction::Blocked),
        ] {
            let Some(anchor) = model.anchor(name) else {
                assert!(hand_bones(&model, side).is_none(), "{label} {name}");
                continue;
            };
            let chain = hand_bones(&model, side).expect("an anchor's hand");
            let bone = anchor.bone.expect("a hand anchor follows a bone");
            assert_eq!(Some(&bone), chain.last(), "{label} {name}");
            let skin = carried(&model, &chain, 0.3);
            let rest_anchor = [0, 1, 2].map(|k| model.bones[bone].joint[k] + anchor.offset[k]);
            let mut actor = Actor::new(&model, Mood::Neutral).without_idle();
            actor.play(0.0, reaction);
            let pose = actor.evaluate(model.motion.reaction(reaction).peak.unwrap());
            let posed_anchor = m_apply(&pose.bones[bone], anchor.offset);
            let nearest = |posed: bool, p: [f64; 3]| {
                skin.iter()
                    .map(|&(part, v)| {
                        let q = if posed {
                            posed_vertex(&model, &pose, part, v)
                        } else {
                            model.parts[part].mesh.positions[v]
                        };
                        distance(q, p)
                    })
                    .fold(f64::INFINITY, f64::min)
            };
            let apart = nearest(false, rest_anchor);
            let now = nearest(true, posed_anchor);
            let moved = distance(posed_anchor, rest_anchor);
            assert!(moved > 0.0, "{label} {name} moves");
            let drift = (now - apart) / moved;
            let id = format!("{label} {name}");
            let most = DRIFTS.iter().find(|d| d.0 == id).map_or(0.25, |d| d.1);
            assert!(
                drift <= most,
                "{id}: the anchor leaves its hand ({apart} then {now}, moved {moved})"
            );
            if most > 0.25 {
                println!("{id}: drift {drift} of its travel");
            }
        }
    }
}

/// A creature with no hand on either side plays done with its body alone:
/// its root rises above rest height.
#[test]
fn done_raises_a_handless_creature() {
    let model = model(&probe_genome(HANDLESS));
    assert_eq!(hand_class(&model, Side::Right), "none");
    assert_eq!(hand_class(&model, Side::Left), "none");
    let mut actor = Actor::new(&model, Mood::Neutral).without_idle();
    actor.play(0.0, Reaction::Done);
    let apex = model.motion.reaction(Reaction::Done).peak.unwrap();
    let root = model.bone("root").unwrap();
    assert!(actor.evaluate(apex).bones[root][13] > 0.1 * model.motion.height);
    assert_eq!(actor.evaluate(0.0).bones[root][13], 0.0);
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The vertices, as part and vertex indices, whose weights on `bones` sum
/// to at least `least`.
fn carried(model: &Model, bones: &[usize], least: f64) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, part) in model.parts.iter().enumerate() {
        let Skin::Skinned { joints, weights } = &part.skin else {
            continue;
        };
        for v in 0..part.mesh.positions.len() {
            let w: f64 = (0..4)
                .filter(|&k| bones.contains(&(joints[v][k] as usize)))
                .map(|k| weights[v][k])
                .sum();
            if w >= least {
                out.push((i, v));
            }
        }
    }
    out
}

/// Vertex `v` of part `part` posed by its skin.
pub fn posed_vertex(model: &Model, pose: &Pose, part: usize, v: usize) -> [f64; 3] {
    let skins: Vec<[f64; 16]> = pose
        .bones
        .iter()
        .zip(&model.bones)
        .map(|(m, b)| {
            let mut s = *m;
            let j = b.joint;
            for r in 0..3 {
                s[12 + r] -= m[r] * j[0] + m[4 + r] * j[1] + m[8 + r] * j[2];
            }
            s
        })
        .collect();
    let p = &model.parts[part];
    p.skin.pose(v, p.mesh.positions[v], &skins)
}

/// The face sets shown at consecutive 60 Hz frames differ only where both
/// frames show the eyes shut, so no frame shows a face set changing, and
/// a frame shows one set; the scripts that change faces are the mood
/// change, the reactions with faces, the composed script, the asleep
/// settle and the speech.
#[test]
fn face_sets_change_only_under_a_blink() {
    for (id, model) in corpus_models() {
        for mood in MOODS {
            for script in scripts() {
                let actor = script.actor(&model, mood);
                let mut last: Option<Pose> = None;
                let mut changes = 0;
                for t in script.frames(&model) {
                    let pose = actor.evaluate(t);
                    if let Some(before) = &last {
                        if before.face != pose.face {
                            changes += 1;
                            assert!(
                                before.blink >= SHUT && pose.blink >= SHUT,
                                "{id} {mood:?} {}: the face changes at {t} with the eyes open",
                                script.name()
                            );
                        }
                    }
                    last = Some(pose);
                }
                if script == Script::MoodChange {
                    assert_eq!(changes, 1, "{id} {mood:?}: the mood change swaps once");
                }
            }
        }
    }
}

/// Talking over a mood change: every frame shows one face set, and at the
/// swap the eyes are shut and the talking face of the opening the voice
/// asks for shows, blinking.
#[test]
fn a_speech_across_a_mood_swap_shows_one_set_with_the_eyes_shut() {
    let swap = MOOD_CHANGE_AT + SWAP_LEAD;
    for (id, model) in corpus_models() {
        if !wild::extension(&model).talks {
            continue;
        }
        for mood in MOODS {
            let actor = Script::Speech.actor(&model, mood);
            let next = poses::next_mood(mood);
            for t in [swap - 1.0 / 60.0, swap - 1e-6, swap, swap + 1.0 / 60.0] {
                let pose = actor.evaluate(t);
                assert_eq!(pose.face, if t < swap { mood } else { next }, "{id} at {t}");
                assert!(pose.blink >= SHUT, "{id} {mood:?}: eyes open at {t}");
                let opening = talk_opening(pose.speech);
                assert!(
                    opening > 0,
                    "{id} {mood:?}: the voice opens the mouth at {t}"
                );
                assert!(
                    talk_slot(&model, opening, pose.blink >= SHUT).is_some(),
                    "{id}: a blinking talking face shows at {t}"
                );
            }
        }
    }
}

/// A probe genome whose face has no room for a mouth: the first of the
/// version 3 layout tests' mouthless seeds.
const MOUTHLESS_SEED: u64 = 231;

/// A creature whose face draws no mouth speaks with the nod alone: its
/// speech level stays 0 while its head moves with the voice.
#[test]
fn a_creature_with_no_mouth_speaks_with_the_nod_alone() {
    let label = format!("probe/{MOUTHLESS_SEED}");
    let model = model(&probe_genome(MOUTHLESS_SEED));
    let ext = wild::extension(&model);
    assert!(ext.face && !ext.talks, "{label} has a face without a mouth");
    let head = model.bone("head").unwrap();
    let speaking = Script::Speech.actor(&model, Mood::Neutral);
    let mut silent = Actor::new(&model, Mood::Neutral);
    silent.set_mood(MOOD_CHANGE_AT, poses::next_mood(Mood::Neutral));
    let mut nodded = false;
    for t in Script::Speech.frames(&model) {
        let (a, b) = (speaking.evaluate(t), silent.evaluate(t));
        assert_eq!(a.speech, 0.0, "{label} at {t}");
        nodded |= a.bones[head] != b.bones[head];
    }
    assert!(nodded, "{label}: the voice nods the head");
}

/// A creature with no face cuts its face sets: nothing blinks, and the
/// set changes at the swap moment itself.
#[test]
fn a_faceless_creature_cuts_its_face_sets() {
    let genome: Box<[u8; GENOME_LEN]> = Box::new(probe_genome(crate::faceless::FACELESS_SEED));
    let model = model(&genome);
    assert!(!wild::extension(&model).face);
    let swap = MOOD_CHANGE_AT + SWAP_LEAD;
    let actor = Script::MoodChange.actor(&model, Mood::Neutral);
    for t in Script::MoodChange.frames(&model) {
        assert_eq!(actor.evaluate(t).blink, 0.0, "a blink at {t}");
    }
    assert_eq!(actor.evaluate(swap - 1e-9).face, Mood::Neutral);
    assert_eq!(actor.evaluate(swap).face, poses::next_mood(Mood::Neutral));
    let mut poked = Actor::new(&model, Mood::Neutral);
    poked.play(0.0, REACTIONS[4]);
    assert_eq!(poked.evaluate(0.1).blink, 0.0, "poke shuts no eyes");
}
