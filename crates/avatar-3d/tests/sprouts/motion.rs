//! Sprouts in motion: pinned poses; the support spans, a skirt root's curl,
//! a curled foot, a body bearing weight beside its roots and `root` at rest
//! in every grounded frame, the root leaving and regaining the floor in
//! the done jump, and the floor holding; the bound holding a wilted plant
//! and its gestures; face sets, with the front marks' texture, changing
//! only under a blink; each reaction's peak; and the hand chain's
//! gestures, the no-hand body gesture included.

use avatar_3d::model::{BuildOptions, Model, Skin, TextureContent, NO_FACE};
use avatar_3d::motion::{Actor, Channel, Mode, Pose, TrackPath, REACTIONS};
use avatar_3d::sprouts::{self, extension, HandKind};
use avatar_small_robots::{Mood, MOODS};
use avatar_sprouts::layout::{Layout, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::probe_genome;

use crate::pinned::{self, committed, POSE_PINS};
use crate::posing::{at_rest, lowest, posed, posed_box, skins};
use crate::scripts::{next_mood, pose_pins, scripts, Script, MOOD_CHANGE_AT};
use crate::support::{cases, corpus_cases, models};

/// The eyes show shut from this blink on, as a renderer draws them.
const SHUT: f64 = 0.5;

/// How far below the floor, in model units, a vertex posed by the test's
/// own skinning may lie: the floor rule leaves no vertex more than
/// `FLOOR_GIVE` (0.001) below the floor as it poses it, and posing the same
/// transforms again may round up to twice as far.
const FLOOR_ROUNDING: f64 = 0.002;

/// How many probe genomes, from seed 0, the fixtures are looked for in.
const SEEDS: u64 = 600;

/// Every Sprouts corpus row at version 1, and every one at versions 3 and 4 in
/// the Blocked mood, has the pose digests committed in
/// `vectors/sprouts-3d/poses.tsv`.
#[test]
fn the_poses_match_the_pins() {
    let built: Vec<(&str, &Model)> = cases()
        .iter()
        .zip(models())
        .filter(|(c, _)| pinned::posed(&c.label) || pinned::blocked_posed(&c.label))
        .map(|(c, m)| (c.label.as_str(), m))
        .collect();
    let posed: Vec<String> = pinned::cases()
        .into_iter()
        .map(|c| c.0)
        .filter(|l| pinned::posed(l) || pinned::blocked_posed(l))
        .collect();
    let labels: Vec<String> = built.iter().map(|(l, _)| l.to_string()).collect();
    assert_eq!(labels, posed, "the tests and the pins pose the same rows");
    let lines = pose_pins(&built, pinned::posed, pinned::blocked_posed);
    let want = committed(POSE_PINS);
    assert_eq!(lines.len(), want.len(), "the pose inventory differs");
    for (got, want) in lines.iter().zip(&want) {
        assert_eq!(
            got, want,
            "rerun the sprouts_pins example with --write if the change is intended"
        );
    }
}

fn build(genome: &[u8; GENOME_LEN], options: BuildOptions) -> Model {
    sprouts::build_with(genome, Version::V1, options).expect("a fixture builds")
}

/// The kind of a creature's hand on the viewer's right, the camera side.
fn hand_class(model: &Model) -> &'static str {
    match extension(model).hands[1].map(|h| h.kind) {
        Some(HandKind::Arm) => "arm",
        Some(HandKind::Ear) => "ear",
        Some(HandKind::Leaf) => "leaf",
        Some(HandKind::Stem) => "stem",
        _ => "none",
    }
}

/// The first probe genome at version 1, among the first [`SEEDS`], with
/// each class of camera-side hand that one has.
fn hand_fixtures() -> Vec<(&'static str, u64)> {
    let mut found: Vec<(&'static str, u64)> = Vec::new();
    for seed in 0..SEEDS {
        let class = hand_class(&build(&probe_genome(seed), BuildOptions::untextured()));
        if !found.iter().any(|f| f.0 == class) {
            found.push((class, seed));
        }
        if found.len() == 5 {
            break;
        }
    }
    found
}

/// Whether vertex `v` of part `part` follows `root` alone.
fn on_root(model: &Model, root: usize, part: usize, v: usize) -> bool {
    match &model.parts[part].skin {
        Skin::Rigid { bone } => *bone == root,
        Skin::Skinned { joints, weights } => {
            (0..4).any(|k| joints[v][k] as usize == root && weights[v][k] == 1.0)
        }
        _ => false,
    }
}

/// The contacts the frame checks exercise: the first probe genome, at
/// version 1, with a skirt root (whose upward curl is part of its support
/// span), with a curled foot, and whose body bears weight on the floor
/// beside its roots (a tripod's taproot tip).
fn contact_fixtures() -> Vec<(&'static str, u64)> {
    let mut found: Vec<(&'static str, u64)> = Vec::new();
    for seed in 0..SEEDS {
        let genome = probe_genome(seed);
        let layout = Layout::from_genome(&genome, Version::V1);
        let roots = layout.roots(Mood::Neutral);
        let mut kinds = Vec::new();
        if roots.iter().any(|r| r.foot == "skirt") {
            kinds.push("skirt");
        }
        if roots.iter().any(|r| r.foot == "curl") {
            kinds.push("curled foot");
        }
        if !roots.is_empty() && !found.iter().any(|f| f.0 == "body on the floor") {
            let model = build(&genome, BuildOptions::untextured());
            let root = model.bone("root").expect("a root");
            let planted = (0..model.parts[0].mesh.positions.len())
                .any(|v| on_root(&model, root, 0, v) && model.parts[0].mesh.positions[v][1] < 1e-9);
            if planted {
                kinds.push("body on the floor");
            }
        }
        for kind in kinds {
            if !found.iter().any(|f| f.0 == kind) {
                found.push((kind, seed));
            }
        }
        if found.len() == 3 {
            break;
        }
    }
    found
}

/// The probe seeds the frame-by-frame checks run over, at version 1: the
/// hand fixtures and the contact fixtures.
fn frame_seeds() -> Vec<u64> {
    let mut seeds: Vec<u64> = hand_fixtures()
        .into_iter()
        .chain(contact_fixtures())
        .map(|f| f.1)
        .collect();
    seeds.sort_unstable();
    seeds.dedup();
    seeds
}

/// The spans of a script in which the root may leave the floor: each
/// reaction or mood-entry clip it plays that moves `root`.
fn airborne(model: &Model, script: Script, mood: Mood) -> Vec<(f64, f64)> {
    let root = model.bone("root").expect("a root");
    let mut out = Vec::new();
    if let Some((at, r)) = script.reaction() {
        let clip = model.motion.reaction(r);
        if clip.tracks.iter().any(|t| t.bone == root) {
            out.push((at, at + clip.duration));
        }
    }
    if script.changes_mood() {
        if let Some(entry) = &model.motion.mood(next_mood(mood)).entry {
            if entry.tracks.iter().any(|t| t.bone == root) {
                out.push((MOOD_CHANGE_AT, MOOD_CHANGE_AT + entry.duration));
            }
        }
    }
    out
}

/// In every 30 Hz frame of every motion script in every mood, over the
/// hand and contact fixtures: outside the spans where a clip lifts it,
/// `root` keeps its rest and so does every vertex that follows it alone
/// (each support span, a skirt root with its curl, a curled foot, a body's
/// planted base); in each such span the root rises off the floor and comes
/// back to rest by its end; and no vertex, posed by the test's own
/// skinning, lies more than [`FLOOR_ROUNDING`] below the floor.
#[test]
fn contacts_and_the_root_rest_on_the_floor_in_every_grounded_frame() {
    let contacts = contact_fixtures();
    let kinds: Vec<&str> = contacts.iter().map(|f| f.0).collect();
    assert_eq!(
        kinds.len(),
        3,
        "a skirt root, a curled foot and a body on the floor are exercised: {kinds:?}"
    );
    let (mut frames, mut lifts, mut lowest_seen) = (0, 0, f64::INFINITY);
    for seed in frame_seeds() {
        let model = build(&probe_genome(seed), BuildOptions::untextured());
        let root = model.bone("root").expect("a root");
        let planted: Vec<(usize, usize)> = (0..model.parts.len())
            .flat_map(|i| (0..model.parts[i].mesh.positions.len()).map(move |v| (i, v)))
            .filter(|&(i, v)| on_root(&model, root, i, v))
            .collect();
        assert!(!planted.is_empty(), "probe/{seed} stands on something");
        for mood in MOODS {
            for script in scripts() {
                let label = format!("probe/{seed} {mood:?} {}", script.name());
                let actor = script.actor(&model, mood);
                let spans = airborne(&model, script, mood);
                let mut rose = vec![0.0_f64; spans.len()];
                for t in script.frames_at(&model, 30.0) {
                    let pose = actor.evaluate(t);
                    frames += 1;
                    let up = spans.iter().any(|&(a, b)| t > a && t < b);
                    for (k, &(a, b)) in spans.iter().enumerate() {
                        if t > a && t < b {
                            rose[k] = rose[k].max(pose.bones[root][13]);
                        }
                    }
                    if !up {
                        assert!(
                            at_rest(&model, &pose, root),
                            "{label} at {t}: the root moved"
                        );
                    }
                    let skins = skins(&model, &pose);
                    if !up {
                        for &(i, v) in &planted {
                            let p = posed(&model, &skins, i, v);
                            let r = model.parts[i].mesh.positions[v];
                            assert!(
                                (0..3).all(|k| (p[k] - r[k]).abs() < 1e-9),
                                "{label} at {t}: a contact vertex of {} moved",
                                model.parts[i].name
                            );
                        }
                    }
                    let low = lowest(&model, &skins, 0..model.parts.len());
                    lowest_seen = lowest_seen.min(low);
                    assert!(low >= -FLOOR_ROUNDING, "{label} at {t}: a vertex at {low}");
                }
                for (k, &(_, end)) in spans.iter().enumerate() {
                    assert!(rose[k] > 0.0, "{label}: the root leaves the floor");
                    // Back on the floor at the end, unless another lift
                    // is still under way.
                    let next = end + 1e-6;
                    if !spans.iter().any(|&(a, b)| next > a && next < b) {
                        let after = actor.evaluate(next);
                        assert!(
                            at_rest(&model, &after, root),
                            "{label}: the root is back on the floor at {end}"
                        );
                    }
                    lifts += 1;
                }
            }
        }
    }
    println!(
        "frames checked: {frames}; contacts exercised: {contacts:?}; lifts off the floor checked: {lifts}; the lowest vertex: {lowest_seen:.5}"
    );
    assert!(lifts > 0, "the done jump leaves the floor");
}

/// The bound holds the wilted plant and its gestures: over the corpus, the
/// box of every posed vertex held in the sad mood, and at each reaction's
/// peak in it, lies within [`Model::bound`].
#[test]
fn the_bound_holds_a_wilted_plant_and_its_gestures() {
    let mut checked = 0;
    for (case, model) in corpus_cases() {
        let bound = model.bound();
        let mut poses = vec![Actor::new(model, Mood::Sad).without_idle().evaluate(0.0)];
        for r in REACTIONS {
            let mut actor = Actor::new(model, Mood::Sad).without_idle();
            actor.play(0.0, r);
            let peak = model
                .motion
                .reaction(r)
                .peak
                .expect("every reaction has a peak");
            poses.push(actor.evaluate(peak));
        }
        for pose in &poses {
            let (lo, hi) = posed_box(model, pose);
            for k in 0..3 {
                assert!(
                    bound.lo[k] <= lo[k] + 1e-9 && hi[k] <= bound.hi[k] + 1e-9,
                    "{}: on axis {k} the posed box {lo:?}..{hi:?} leaves the bound {bound:?}",
                    case.label
                );
            }
            checked += 1;
        }
    }
    println!("sad poses checked against the bound: {checked}");
}

/// How many textures of the face set of `mood`, as drawn or `blinking`,
/// face slot `slot` of `model` shows.
fn shown(model: &Model, slot: u32, mood: Mood, blinking: bool) -> usize {
    model
        .textures
        .iter()
        .filter(|t| model.parts[t.binding.part].face_slot == slot)
        .filter(|t| match t.binding.content {
            TextureContent::Face {
                mood: m,
                blinking: b,
            } => m == mood && b == blinking,
            _ => false,
        })
        .count()
}

/// The first corpus genome at version 1 whose body wears front marks that
/// differ between moods (a blush, 1.2 times as opaque when happy).
fn marked() -> Option<Box<[u8; GENOME_LEN]>> {
    corpus_cases()
        .filter(|(c, _)| c.label.ends_with("/V1"))
        .map(|(c, _)| c.genome.clone())
        .find(|g| {
            let model = build(g, BuildOptions::default().with_texture_px(64));
            let surface = |mood: Mood| {
                model
                    .textures
                    .iter()
                    .find(|t| t.binding.content == TextureContent::Surface { mood })
                    .and_then(|t| t.pixels.clone())
            };
            surface(Mood::Neutral).is_some() && surface(Mood::Neutral) != surface(Mood::Happy)
        })
}

/// In every frame of every script in every mood, on a creature whose front
/// marks change with the mood: the face slot shows exactly one texture, the
/// face set's as drawn or blinking; the body's front triangles show the
/// front marks of that same face set; and the set changes only where both
/// frames show the eyes shut, so no frame shows two faces and the marks
/// swap with the face.
#[test]
fn the_face_and_the_front_marks_change_together_only_under_a_blink() {
    let genome = marked().expect("a corpus genome wears mood-dependent front marks");
    let model = build(&genome, BuildOptions::default().with_texture_px(64));
    let front: Vec<usize> = (0..model.parts[0].mesh.triangles.len())
        .filter(|&t| model.parts[0].mesh.textured_front[t])
        .collect();
    assert!(!front.is_empty(), "the body has a front");
    let mut swaps = 0;
    for mood in MOODS {
        for script in scripts() {
            let actor = script.actor(&model, mood);
            let mut last: Option<Pose> = None;
            for t in script.frames(&model) {
                let pose = actor.evaluate(t);
                let blinking = pose.blink >= SHUT;
                let label = format!("{mood:?} {} at {t}", script.name());
                assert_ne!(model.parts[0].face_slot, NO_FACE);
                assert_eq!(
                    shown(&model, model.parts[0].face_slot, pose.face, blinking),
                    1,
                    "{label}: one face"
                );
                for &tri in &front {
                    let layer = model.shaded_layer_in(0, tri, pose.face);
                    assert!(
                        layer.is_some_and(|i| model.textures[i].binding.content
                            == TextureContent::Surface { mood: pose.face }),
                        "{label}: the front marks belong to the face set shown"
                    );
                }
                if let Some(before) = &last {
                    if before.face != pose.face {
                        assert!(
                            before.blink >= SHUT && pose.blink >= SHUT,
                            "{label}: the face changes with the eyes open"
                        );
                        swaps += 1;
                    }
                }
                last = Some(pose);
            }
        }
    }
    println!("face set swaps checked: {swaps}");
    assert!(swaps > 0);
}

/// Each reaction's channel is nonzero at its peak and nowhere larger; the
/// peaks are reported.
#[test]
fn each_reactions_channel_is_largest_at_its_peak() {
    for (class, seed) in hand_fixtures() {
        let model = build(&probe_genome(seed), BuildOptions::untextured());
        let mut report = Vec::new();
        for clip in &model.motion.reactions {
            let peak = clip.peak.expect("every reaction has a peak");
            let channel = clip.channel.expect("every reaction has a channel");
            assert!(matches!(channel, Channel::Track { .. } | Channel::Blink));
            let at_peak = clip.channel_at(peak).unwrap();
            assert!(
                at_peak != 0.0,
                "probe/{seed} {}: zero at its peak",
                clip.name
            );
            let mut t = 0.0;
            while t <= clip.duration {
                let v = clip.channel_at(t).unwrap();
                assert!(
                    v <= at_peak + 1e-12 * at_peak.abs().max(1.0),
                    "probe/{seed} {}: {v} at {t} exceeds the peak's {at_peak}",
                    clip.name
                );
                t += 1.0 / 240.0;
            }
            report.push(format!("{} {peak} s: {at_peak:.4}", clip.name));
        }
        println!("probe/{seed} ({class} hand): {}", report.join(", "));
    }
}

/// Each class of camera-side hand gestures with the part the chain picks:
/// hello sets a turn on a bone carrying the `hand.R` anchor (the hand's
/// own chain); with no hand there is no anchor and hello turns the trunk
/// alone (the body gesture).
#[test]
fn each_hand_class_gestures_with_its_hand_and_none_with_the_body() {
    let fixtures = hand_fixtures();
    let classes: Vec<&str> = fixtures.iter().map(|f| f.0).collect();
    println!("camera-side hand fixtures: {fixtures:?}");
    assert!(
        classes.contains(&"none") && classes.len() >= 3,
        "the no-hand gesture and at least two hand classes are exercised: {classes:?}"
    );
    for (class, seed) in fixtures {
        let model = build(&probe_genome(seed), BuildOptions::untextured());
        let hello = model.motion.reaction(avatar_3d::motion::Reaction::Hello);
        let trunk: Vec<usize> = ["root", "body", "chest", "head"]
            .iter()
            .filter_map(|n| model.bone(n))
            .collect();
        let set_limbs: Vec<usize> = hello
            .tracks
            .iter()
            .filter(|t| {
                t.path == TrackPath::Rotation && t.mode == Mode::Set && !trunk.contains(&t.bone)
            })
            .map(|t| t.bone)
            .collect();
        let anchor = model.anchor("hand.R");
        match extension(&model).hands[1] {
            None => {
                assert!(anchor.is_none(), "probe/{seed}: no hand, no anchor");
                assert!(
                    hello
                        .tracks
                        .iter()
                        .any(|t| trunk[1..].contains(&t.bone) && t.path == TrackPath::Rotation),
                    "probe/{seed}: hello turns the trunk"
                );
            }
            Some(hand) => {
                assert_eq!(anchor.and_then(|a| a.bone), Some(hand.bone), "probe/{seed}");
                assert!(
                    set_limbs.iter().any(|&b| carries(&model, b, hand.bone)),
                    "probe/{seed}: hello raises the {class} hand"
                );
            }
        }
    }
}

/// Whether bone `b` is `bone` or one of its ancestors.
fn carries(model: &Model, b: usize, bone: usize) -> bool {
    let mut at = Some(bone);
    while let Some(x) = at {
        if x == b {
            return true;
        }
        at = model.bones[x].parent;
    }
    false
}
