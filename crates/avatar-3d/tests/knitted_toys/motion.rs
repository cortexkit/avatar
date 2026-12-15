//! Knitted toys in motion: pinned poses; each mood's posture from the 2D's
//! pose values, held with the idle off; the feet, leg contact spans, leg
//! tentacle tips and one-piece bases and `root` at rest in every grounded
//! frame, the root leaving and regaining the floor in the happy hop and the
//! done jump, and the floor holding; the bound holding the toys' gestures;
//! face sets changing only under a blink in every face slot; each
//! reaction's peak; and the hand chain's gestures, the no-hand body gesture
//! included.

use avatar_3d::knitted_toys::{self, extension, HandKind, ONE_PIECE_NOD, POSE3D, SCALE};
use avatar_3d::model::{BuildOptions, Model, Skin, TextureContent, NO_FACE};
use avatar_3d::motion::math::{compose, q_from_euler, DEG};
use avatar_3d::motion::{Actor, Channel, Mode, Pose, Reaction, TrackPath, REACTIONS};
use avatar_knitted_toys::layout::{ArmKind, Layout, PartKind, Plan, Version};
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::probe_genome;

use crate::pinned::{self, committed, POSE_PINS};
use crate::posing::{apply_vector, at_rest, held, local, lowest, posed, posed_box, skins};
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

/// The genome length of a toy.
const GENOME_LEN: usize = knitted_toys::GENOME_LEN;

/// Every Knitted toys corpus row at version 1, and every one at version 3
/// in the Blocked mood, has the pose digests committed in
/// `vectors/knitted-toys-3d/poses.tsv`.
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
            "rerun the knitted_toys_pins example with --write if the change is intended"
        );
    }
}

fn build(genome: &[u8; GENOME_LEN], options: BuildOptions) -> Model {
    knitted_toys::build_with(genome, Version::V1, options).expect("a fixture builds")
}

/// Whether two matrices agree to within `eps` in every entry.
fn near(a: &[f64; 16], b: &[f64; 16], eps: f64) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= eps)
}

/// The heading in the drawing's plane of a model direction, in radians
/// about +z.
fn plane_heading(v: [f64; 3]) -> f64 {
    avatar_svg::wild::math::atan2(v[1], v[0])
}

fn wrap(mut a: f64) -> f64 {
    let pi = std::f64::consts::PI;
    while a > pi {
        a -= 2.0 * pi;
    }
    while a <= -pi {
        a += 2.0 * pi;
    }
    a
}

/// With the idle off, each mood holds the 2D's pose values, about the
/// joints the 3D toy has, unless the floor rule turned a part up (then its
/// lowest point lies at the floor): every arm, ear, eye stalk and tail
/// turns at its root bone by its joint's turn in the drawing's plane (an
/// arm reaching forward and an ear leaning back out of it leave that turn
/// as it is); a stacked head turns by the head joint's turn, nods by the
/// mood's nod and drops by its shift; the whole toy leans by the root
/// joint's turn and is scaled by its scale on `body`, about the middle of
/// its base, a one-piece toy also pitching; `root` keeps its rest; and the
/// moods the 2D lifts the toy in, and only those, enter with a hop.
#[test]
fn each_mood_holds_the_2d_pose_values() {
    let (mut turned, mut lifted, mut leaned, mut hops) = (0, 0, 0, 0);
    for (case, model) in corpus_cases() {
        let ext = extension(model);
        let layout = Layout::from_genome(&case.genome, case.version);
        let stacked = layout.plan() == Plan::Stacked;
        let (root, body, head) = (
            model.bone("root").unwrap(),
            model.bone("body").unwrap(),
            model.bone("head").unwrap(),
        );
        for (mi, mood) in MOODS.into_iter().enumerate() {
            let label = format!("{} {mood:?}", case.label);
            let pose = held(model, mood);
            assert!(
                at_rest(model, &pose, root),
                "{label}: the root keeps its rest"
            );
            let joint = |name: &str| {
                layout
                    .joint_named(name)
                    .map(|j| layout.joints()[j].pose(mood))
            };
            let [nod, _, _] = POSE3D[mi];
            let (lean, (sx, sy), lift) =
                joint("root").map_or((0.0, (1.0, 1.0), 0.0), |p| (p.turn, p.scale, -p.shift.1));
            let pitch = if stacked { 0.0 } else { ONE_PIECE_NOD * nod };
            let want = compose(
                [0.0; 3],
                q_from_euler([pitch * DEG, 0.0, -lean * DEG]),
                [sx, sy, sx],
            );
            assert!(
                near(&local(model, &pose, body), &want, 1e-9),
                "{label}: the body leans by {lean}° and scales by ({sx}, {sy})"
            );
            if lean != 0.0 || sx != 1.0 {
                leaned += 1;
            }
            if stacked {
                let (a, shift) = joint("head").map_or((0.0, (0.0, 0.0)), |p| (p.turn, p.shift));
                let chest = model.bones[head]
                    .parent
                    .expect("the head hangs on the chest");
                let offset =
                    [0, 1, 2].map(|k| model.bones[head].joint[k] - model.bones[chest].joint[k]);
                let t = [
                    offset[0] + SCALE * shift.0,
                    offset[1] - SCALE * shift.1,
                    offset[2],
                ];
                let want = compose(t, q_from_euler([nod * DEG, 0.0, -a * DEG]), [1.0; 3]);
                assert!(
                    near(&local(model, &pose, head), &want, 1e-9),
                    "{label}: the head turns {a}°, nods {nod}° and drops {}",
                    shift.1
                );
            }
            let skins = skins(model, &pose);
            for (i, part) in ext.parts.iter().enumerate() {
                let Some(&b) = part.bones.first() else {
                    continue;
                };
                let name = layout.joints()[layout.parts()[i].joint].name;
                if !matches!(
                    name,
                    "armR"
                        | "armL"
                        | "arm2R"
                        | "arm2L"
                        | "earR"
                        | "earL"
                        | "stalkR"
                        | "stalkL"
                        | "tail"
                ) {
                    continue;
                }
                let a = joint(name).map_or(0.0, |p| p.turn);
                let tip = part.spine[part.spine.len() - 1];
                let d = [tip[0] - part.spine[0][0], tip[1] - part.spine[0][1], 0.0];
                if d[0] == 0.0 && d[1] == 0.0 {
                    continue;
                }
                let l = local(model, &pose, b);
                let got = wrap(plane_heading(apply_vector(&l, d)) - plane_heading(d));
                if (got + a * DEG).abs() < 1e-9 {
                    if a != 0.0 {
                        turned += 1;
                    }
                    continue;
                }
                let low = lowest(model, &skins, [part.part].into_iter());
                assert!(
                    low < 0.01,
                    "{label}: {} turns by {:.3}°, not {:.3}°",
                    model.parts[part.part].name,
                    -got / DEG,
                    a
                );
                lifted += 1;
            }
            let entry = &model.motion.mood(mood).entry;
            assert_eq!(
                entry.is_some(),
                lift > 0.0,
                "{label}: a hop where the 2D lifts the toy"
            );
            if let Some(clip) = entry {
                hops += 1;
                let top = clip
                    .tracks
                    .iter()
                    .filter(|t| t.bone == root && t.path == TrackPath::Translation)
                    .map(|t| t.sample(clip.peak.unwrap_or(0.0), false, clip.duration)[1])
                    .fold(0.0, f64::max);
                assert!(
                    (top - SCALE * lift).abs() < 1e-9,
                    "{label}: the hop rises as far as the 2D lifts the toy"
                );
            }
        }
    }
    println!(
        "parts turned by their mood: {turned}; turned up by the floor rule: {lifted}; trunks leaning or squashed: {leaned}; moods entered with a hop: {hops}"
    );
    assert!(turned > 0 && leaned > 0 && hops > 0);
}

/// The kind of a toy's hand on the viewer's right, the camera side.
fn hand_class(model: &Model) -> &'static str {
    match extension(model).hands[1].map(|h| h.kind) {
        Some(HandKind::Arm) => "arm",
        Some(HandKind::Ear) => "ear",
        Some(HandKind::Antenna) => "antenna",
        Some(HandKind::Sprout) => "sprout",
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

/// The first probe genome at version 1 with long arms, with eyes on
/// stalks, standing on legs, on leg tentacles, and of one piece.
fn shape_fixtures() -> Vec<(&'static str, u64)> {
    let mut found: Vec<(&'static str, u64)> = Vec::new();
    for seed in 0..SEEDS {
        let layout = Layout::from_genome(&probe_genome(seed), Version::V1);
        let has = |f: &dyn Fn(PartKind) -> bool| layout.parts().iter().any(|p| f(p.kind));
        let mut kinds = Vec::new();
        if has(&|k| k == PartKind::Arm(ArmKind::Long)) {
            kinds.push("long arms");
        }
        if has(&|k| k == PartKind::EyeStalk) {
            kinds.push("eye stalks");
        }
        if has(&|k| matches!(k, PartKind::Leg(avatar_knitted_toys::layout::LegKind::Leg))) {
            kinds.push("legs");
        }
        if has(&|k| {
            matches!(
                k,
                PartKind::Leg(avatar_knitted_toys::layout::LegKind::Tentacle)
            )
        }) {
            kinds.push("leg tentacles");
        }
        if layout.plan() == Plan::OnePiece {
            kinds.push("one piece");
        }
        for kind in kinds {
            if !found.iter().any(|f| f.0 == kind) {
                found.push((kind, seed));
            }
        }
        if found.len() == 5 {
            break;
        }
    }
    found
}

/// The probe seeds the frame-by-frame checks run over, at version 1: the
/// hand and shape fixtures.
fn frame_seeds() -> Vec<u64> {
    let mut seeds: Vec<u64> = hand_fixtures()
        .into_iter()
        .chain(shape_fixtures())
        .map(|f| f.1)
        .collect();
    seeds.sort_unstable();
    seeds.dedup();
    seeds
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
/// hand and shape fixtures: outside the spans where a clip lifts it,
/// `root` keeps its rest and so does every vertex that follows it alone
/// (the feet, leg contact spans, leg tentacle tips, a one-piece toy's
/// base); in each such span (the happy hop, the done jump) the root rises
/// off the floor and comes back to rest by its end; and no vertex, posed by
/// the test's own skinning, lies more than [`FLOOR_ROUNDING`] below the
/// floor.
#[test]
fn contacts_and_the_root_rest_on_the_floor_in_every_grounded_frame() {
    let (mut frames, mut lifts, mut hops, mut lowest_seen) = (0, 0, 0, f64::INFINITY);
    println!("shape fixtures: {:?}", shape_fixtures());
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
                for (k, &(start, end)) in spans.iter().enumerate() {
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
                    if start == MOOD_CHANGE_AT {
                        hops += 1;
                    }
                }
            }
        }
    }
    println!(
        "frames checked: {frames}; lifts off the floor checked: {lifts}, of them happy hops {hops}; the lowest vertex: {lowest_seen:.5}"
    );
    assert!(
        lifts > 0 && hops > 0,
        "the done jump and the happy hop leave the floor"
    );
}

/// The bound holds the toys' gestures: over the corpus, in every mood, the
/// box of every posed vertex at each reaction's peak, and at the peak of
/// the hop into a mood that has one, lies within [`Model::bound`].
#[test]
fn the_bound_holds_every_gesture() {
    let mut checked = 0;
    for (case, model) in corpus_cases() {
        let bound = model.bound();
        for mood in MOODS {
            let mut poses: Vec<Pose> = Vec::new();
            for r in REACTIONS {
                let mut actor = Actor::new(model, mood).without_idle();
                actor.play(0.0, r);
                let peak = model
                    .motion
                    .reaction(r)
                    .peak
                    .expect("every reaction has a peak");
                poses.push(actor.evaluate(peak));
            }
            if let Some(entry) = &model.motion.mood(mood).entry {
                let mut actor = Actor::new(model, Mood::Neutral).without_idle();
                actor.set_mood(0.0, mood);
                poses.push(actor.evaluate(entry.peak.unwrap_or(0.0)));
            }
            for pose in &poses {
                let (lo, hi) = posed_box(model, pose);
                for k in 0..3 {
                    assert!(
                        bound.lo[k] <= lo[k] + 1e-9 && hi[k] <= bound.hi[k] + 1e-9,
                        "{} {mood:?}: on axis {k} the posed box {lo:?}..{hi:?} leaves the bound {bound:?}",
                        case.label
                    );
                }
                checked += 1;
            }
        }
    }
    println!("gesture poses checked against the bound: {checked}");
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
            }
            | TextureContent::StalkEye {
                mood: m,
                blinking: b,
                ..
            } => m == mood && b == blinking,
            _ => false,
        })
        .count()
}

/// In every frame of every script in every mood, on a toy with eyes on
/// stalks, each face slot (the face and both mounted eyes) shows exactly
/// one texture, the face set's as drawn or blinking, and the set changes
/// only where both frames show the eyes shut.
#[test]
fn every_face_slot_shows_one_set_and_changes_only_under_a_blink() {
    let seed = shape_fixtures()
        .into_iter()
        .find(|f| f.0 == "eye stalks")
        .expect("a probe with eye stalks")
        .1;
    let model = build(
        &probe_genome(seed),
        BuildOptions::default().with_texture_px(64),
    );
    let mut slots: Vec<u32> = model
        .parts
        .iter()
        .map(|p| p.face_slot)
        .filter(|&s| s != NO_FACE)
        .collect();
    slots.sort_unstable();
    slots.dedup();
    assert!(
        slots.len() >= 3,
        "probe/{seed} shows its face and both stalk eyes"
    );
    let mut swaps = 0;
    for mood in MOODS {
        for script in scripts() {
            let actor = script.actor(&model, mood);
            let mut last: Option<Pose> = None;
            for t in script.frames(&model) {
                let pose = actor.evaluate(t);
                let blinking = pose.blink >= SHUT;
                for &slot in &slots {
                    assert_eq!(
                        shown(&model, slot, pose.face, blinking),
                        1,
                        "probe/{seed} {mood:?} {} at {t}: slot {slot}",
                        script.name()
                    );
                }
                if let Some(before) = &last {
                    if before.face != pose.face {
                        assert!(
                            before.blink >= SHUT && pose.blink >= SHUT,
                            "probe/{seed} {mood:?} {}: the face changes at {t} with the eyes open",
                            script.name()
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

/// Each class of camera-side hand gestures with the part the chain picks:
/// hello sets a turn on a bone carrying the `hand.R` anchor; with no hand
/// there is no anchor and hello turns the trunk (the body gesture).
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
        let hello = model.motion.reaction(Reaction::Hello);
        let trunk: Vec<usize> = ["root", "body", "chest", "head"]
            .iter()
            .filter_map(|n| model.bone(n))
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
                    hello.tracks.iter().any(|t| t.path == TrackPath::Rotation
                        && t.mode == Mode::Set
                        && !trunk.contains(&t.bone)
                        && carries(&model, t.bone, hand.bone)),
                    "probe/{seed}: hello raises the {class} hand"
                );
            }
        }
    }
}
