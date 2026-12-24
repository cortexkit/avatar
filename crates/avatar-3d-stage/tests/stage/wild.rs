//! Wild creatures on the stage: rows of both types in one cast, keys recast
//! from one type to the other, speech without a mouth, the stage camera
//! framing a Wild creature alone, and a plaza mixing the two types.

use avatar_3d::model::camera::{frame_box, ELEVATION, FILL};
use avatar_3d::model::Model;
use avatar_3d::motion::{ActorState, Pose, StatusLoop, REACTIONS};
use avatar_3d_stage::{
    BuildMode, CreatureSpec, Event, SkipReason, StageView, Target, View, SMALL_ROBOTS,
    SMALL_ROBOTS_VERSION, WILD, WILD_AZIMUTH,
};
use avatar_3d_wgpu::frame;
use avatar_3d_wgpu::plaza::clashes;
use avatar_small_robots::Mood;
use avatar_svg::wild::probe_genome;

use crate::support::{harness, model, spec, warm_reach_of, Harness, TextureCall, TextureWork};

/// The Wild version the stage draws.
const V3: u32 = 3;

/// A Wild creature at version 3 with probe genome `seed`.
fn wild(key: &str, seed: u64) -> CreatureSpec {
    CreatureSpec::wild(key, probe_genome(seed).to_vec(), V3)
}

/// The type and version a test builder call names.
fn wild_kind() -> (String, u32) {
    (WILD.to_owned(), V3)
}

fn robot_kind() -> (String, u32) {
    (SMALL_ROBOTS.to_owned(), SMALL_ROBOTS_VERSION)
}

/// The Wild creature of probe genome `seed`, with its reach box worked out.
fn wild_model(seed: u64) -> Model {
    let genome = probe_genome(seed);
    warm_reach_of(WILD, V3, &genome);
    model(WILD, V3, &genome)
}

/// Every posed vertex of `model` in `pose`.
fn posed_vertices(model: &Model, pose: &Pose) -> Vec<[f64; 3]> {
    let skins = frame::skin_matrices(model, pose);
    model
        .parts
        .iter()
        .flat_map(|part| {
            let skins = &skins;
            part.mesh
                .positions
                .iter()
                .enumerate()
                .map(move |(i, v)| part.skin.pose(i, *v, skins))
        })
        .collect()
}

/// The skip events among `events`, as key and reason.
pub fn skips(events: &[Event]) -> Vec<(String, SkipReason)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Skipped { key, reason, .. } => Some((key.clone(), *reason)),
            _ => None,
        })
        .collect()
}

#[test]
fn rows_of_other_types_and_wild_versions_1_and_2_are_skipped_and_reported() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    let at = |key: &str, version| CreatureSpec::wild(key, probe_genome(5).to_vec(), version);
    // A shipped 2D type the stage does not draw in 3D.
    let head = CreatureSpec {
        avatar_type: "creature.drawn-heads".into(),
        ..spec("s", 1)
    };
    let robot_at = |key: &str, version| CreatureSpec {
        avatar_version: version,
        ..spec(key, 1)
    };
    h.stage.set_creatures(&[
        at("v1", 1),
        at("v2", 2),
        head,
        at("v7", 7),
        robot_at("r5", 5),
        wild("w", 5),
        at("v4", 4),
        spec("r", 1),
        robot_at("r2", 2),
        at("v5", 5),
        robot_at("r3", 3),
        robot_at("r4", 4),
        at("v6", 6),
    ]);
    let drawn = ["w", "v4", "r", "r2", "v5", "r3", "r4", "v6"];
    h.until_drawn(&drawn);
    assert_eq!(h.last().unwrap().keys(), drawn);
    assert_eq!(
        skips(&h.events),
        [
            ("v1".to_owned(), SkipReason::UnknownVersion),
            ("v2".to_owned(), SkipReason::UnknownVersion),
            ("s".to_owned(), SkipReason::UnknownType),
            ("v7".to_owned(), SkipReason::UnknownVersion),
            ("r5".to_owned(), SkipReason::UnknownVersion),
        ]
    );
    // Each accepted row is built as its own type and version: Wild versions
    // 3 to 6 and small robots versions 1 to 4.
    let kinds: Vec<_> = h
        .builder
        .calls()
        .into_iter()
        .map(|c| (c.key, c.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("w".to_owned(), wild_kind()),
            ("v4".to_owned(), (WILD.to_owned(), 4)),
            ("r".to_owned(), robot_kind()),
            ("r2".to_owned(), (SMALL_ROBOTS.to_owned(), 2)),
            ("v5".to_owned(), (WILD.to_owned(), 5)),
            ("r3".to_owned(), (SMALL_ROBOTS.to_owned(), 3)),
            ("r4".to_owned(), (SMALL_ROBOTS.to_owned(), 4)),
            ("v6".to_owned(), (WILD.to_owned(), 6)),
        ]
    );
}

#[test]
fn the_first_valid_row_of_a_key_wins_whatever_its_type() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    let robot = CreatureSpec::small_robot("a", probe_genome(7).to_vec());
    // A Wild row the stage does not draw, then a robot row, then a Wild
    // row it does: the robot is the key's first valid row.
    let old = CreatureSpec::wild("a", probe_genome(7).to_vec(), 2);
    h.stage.set_creatures(&[old, robot, wild("a", 7)]);
    h.until_drawn(&["a"]);
    assert_eq!(
        skips(&h.events),
        [
            ("a".to_owned(), SkipReason::UnknownVersion),
            ("a".to_owned(), SkipReason::DuplicateKey),
        ]
    );
    let calls = h.builder.calls_for("a");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].kind, robot_kind());
}

/// Speaks at `level` for `frames` frames, a level each frame.
pub fn speak(h: &mut Harness, key: &str, level: f32, frames: usize) {
    for _ in 0..frames {
        h.stage.set_speaking(key, level);
        h.frame().expect("the frame draws");
    }
}

/// The texture calls made since the first `since`.
fn texture_calls_since(h: &Harness, since: usize) -> Vec<TextureCall> {
    h.builder.texture_calls()[since..].to_vec()
}

/// Makes the frame much larger, so the creatures drawn need a larger edge,
/// and renders until `key`'s layers have moved to it.
pub fn grow_edge(h: &mut Harness, key: &str) {
    let edge = h.item(key).edge;
    h.stage.resize(1600, 1000, 1.0).unwrap();
    h.until(&format!("{key} drawn at a larger edge"), |h| {
        h.last()
            .and_then(|f| f.item(key).map(|i| i.edge > edge))
            .unwrap_or(false)
    });
}

#[test]
fn a_key_recast_as_wild_while_its_robot_build_waits_is_built_once_and_drawn_as_wild() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    let genome = probe_genome(3).to_vec();
    assert!(
        model(WILD, V3, &genome).motion.talks,
        "the creature has a mouth"
    );
    h.builder.hold("k");
    h.stage
        .set_creatures(&[CreatureSpec::small_robot("k", genome.clone())]);
    h.frame().unwrap();
    h.builder
        .wait_for("the robot build", |calls| calls.len() == 1);

    // Recast with the robot build still waiting.
    h.stage
        .set_creatures(&[CreatureSpec::wild("k", genome.clone(), V3)]);
    h.frame().unwrap();
    h.builder.release("k");
    h.until_latest_drawn("k");
    let calls = h.builder.calls_for("k");
    let kinds: Vec<_> = calls.iter().map(|c| c.kind.clone()).collect();
    assert_eq!(kinds, [robot_kind(), wild_kind()], "exactly one new build");
    let wild_generation = calls[1].generation;
    assert_eq!(h.drawn_generation("k"), Some(wild_generation));
    // The robot build landed and was never drawn.
    assert!(h
        .fake
        .frames()
        .iter()
        .all(|f| f.item("k").is_none_or(|i| i.generation == wild_generation)));
    // Drawn as the Wild creature: posed with the Wild model's bones.
    let wild = model(WILD, V3, &genome);
    assert_eq!(h.item("k").pose.bones.len(), wild.bones.len());

    // Later mood, speech and edge changes go to the Wild builder alone.
    let since = h.builder.texture_calls().len();
    h.stage.set_state("k", Mood::Happy, None);
    h.until("the happy face drawn", |h| {
        h.item("k").pose.face == Mood::Happy
    });
    speak(&mut h, "k", 0.9, 30);
    assert!(h.item("k").talking.is_some(), "the talking faces show");
    grow_edge(&mut h, "k");
    h.builder.settle();
    let calls = texture_calls_since(&h, since);
    for work in [
        TextureWork::Faces(Mood::Happy),
        TextureWork::Talk(Mood::Happy),
    ] {
        assert!(
            calls.iter().any(|c| c.work == work),
            "{work:?} in {calls:?}"
        );
    }
    assert!(calls
        .iter()
        .any(|c| matches!(c.work, TextureWork::Layers(_))));
    for call in &calls {
        assert_eq!(
            (call.kind.clone(), call.generation),
            (wild_kind(), wild_generation),
            "{call:?}"
        );
    }
}

#[test]
fn a_resident_robot_recast_as_wild_keeps_its_robot_faces_until_the_wild_creature_takes_over() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    let genome = probe_genome(3).to_vec();
    let robot = CreatureSpec::small_robot("k", genome.clone());
    h.stage.set_creatures(&[robot]);
    h.stage
        .set_state("k", Mood::Neutral, Some(StatusLoop::Working));
    h.until_drawn(&["k"]);
    let robot_generation = h.drawn_generation("k").unwrap();

    // Recast with the Wild build held.
    h.builder.hold("k");
    h.stage
        .set_creatures(&[CreatureSpec::wild("k", genome.clone(), V3)]);
    h.frame().unwrap();
    h.builder.wait_for("the Wild build", |calls| {
        calls.iter().any(|c| c.kind == wild_kind())
    });
    let since = h.builder.texture_calls().len();

    // The robot shown takes a mood change, speech and an edge change, all
    // drawn by the robot builder.
    h.stage
        .set_state("k", Mood::Happy, Some(StatusLoop::Working));
    h.until("the robot's happy face drawn", |h| {
        h.item("k").pose.face == Mood::Happy
    });
    speak(&mut h, "k", 0.9, 30);
    assert!(
        h.item("k").talking.is_some(),
        "the robot's talking faces show"
    );
    grow_edge(&mut h, "k");
    h.builder.settle();
    let calls = texture_calls_since(&h, since);
    assert!(calls
        .iter()
        .any(|c| matches!(c.work, TextureWork::Layers(_))));
    for call in &calls {
        assert_eq!(
            (call.kind.clone(), call.generation),
            (robot_kind(), robot_generation),
            "{call:?}"
        );
    }
    let item = h.item("k");
    assert_eq!(item.generation, robot_generation);
    assert!(item.missing.is_empty(), "the robot's faces are resident");
    assert_eq!(
        item.pose.bones.len(),
        crate::support::robot(&genome).bones.len()
    );

    // Once the Wild build lands, the Wild creature takes over with an
    // actor state made from its own model, in the key's latest mood and
    // status loop.
    h.builder.release("k");
    h.until_latest_drawn("k");
    let frame = h.last().unwrap();
    let wild = model(WILD, V3, &genome);
    let mut actor = ActorState::new(&wild, Mood::Happy);
    actor.set_loop(frame.stage_time, Some(StatusLoop::Working));
    let expected = actor.evaluate(&wild, frame.stage_time);
    assert_eq!(frame.item("k").unwrap().pose.bones, expected.bones);

    // Recast at Wild version 2, which the stage does not draw: the key is
    // removed from the next frame.
    let before = h.events.len();
    h.stage.set_creatures(&[CreatureSpec::wild("k", genome, 2)]);
    h.frame().unwrap();
    assert!(h.last().unwrap().items.is_empty());
    assert_eq!(
        skips(&h.events[before..]),
        [("k".to_owned(), SkipReason::UnknownVersion)]
    );
    assert!(h.fake.resident().is_empty());
}

#[test]
fn a_wild_creature_without_a_mouth_speaks_with_no_talk_job() {
    // A face without a mouth, and no face at all.
    for seed in [231, 20_373] {
        let mut h = harness(Target::Image, BuildMode::Workers);
        let model = model(WILD, V3, &probe_genome(seed));
        assert!(!model.motion.talks, "probe/{seed} draws no mouth");
        h.stage.set_creatures(&[wild("k", seed)]);
        h.until_drawn(&["k"]);
        // Every job asked for so far lands first.
        for _ in 0..30 {
            h.frame().unwrap();
        }
        let since = h.builder.texture_calls().len();
        let check = |h: &Harness| {
            let item = h.item("k");
            assert_eq!(item.talking, None, "probe/{seed}");
            assert!(item.missing.is_empty(), "probe/{seed}: {item:?}");
        };
        for _ in 0..60 {
            speak(&mut h, "k", 0.9, 1);
            check(&h);
        }
        // Across an edge change.
        let edge = h.item("k").edge;
        h.stage.resize(1600, 1000, 1.0).unwrap();
        for i in 0..240 {
            speak(&mut h, "k", if i % 20 < 15 { 0.9 } else { 0.1 }, 1);
            check(&h);
        }
        assert!(h.item("k").edge > edge, "probe/{seed}: the edge grew");
        h.builder.settle();
        let calls = texture_calls_since(&h, since);
        assert!(
            calls
                .iter()
                .all(|c| !matches!(c.work, TextureWork::Talk(_))),
            "probe/{seed}: {calls:?}"
        );
        assert!(calls
            .iter()
            .any(|c| matches!(c.work, TextureWork::Layers(_))));

        // Speech still wakes it from rest.
        h.stage.set_speaking("k", 0.0);
        h.stage
            .settle_instantly("k", avatar_3d::motion::Rest::Awake);
        h.until("settled", |h| {
            h.events
                .iter()
                .any(|e| matches!(e, Event::Settled { key, .. } if key == "k"))
        });
        let still = h.item("k").pose.bones;
        speak(&mut h, "k", 0.9, 20);
        assert_ne!(h.item("k").pose.bones, still, "probe/{seed} wakes");
    }
}

#[test]
fn a_wild_creature_alone_is_seen_from_its_own_azimuth_until_the_host_orbits() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(288, 288, 1.0).unwrap();
    h.stage.set_creatures(&[wild("w", 1), spec("r", 1)]);
    h.stage.set_view(StageView::Stage { key: "w".into() });
    h.until_drawn(&["w"]);
    let reach = wild_model(1).reach();
    let own = |yaw| View::from(&frame_box(reach.lo, reach.hi, yaw, ELEVATION, 1.0, 1.0));
    assert_eq!(h.last().unwrap().view, Some(own(WILD_AZIMUTH)));
    // A robot alone keeps its own camera.
    h.stage.set_view(StageView::Stage { key: "r".into() });
    h.frame().unwrap();
    let robot = model(
        SMALL_ROBOTS,
        SMALL_ROBOTS_VERSION,
        &crate::support::genome(1),
    );
    warm_reach_of(
        SMALL_ROBOTS,
        SMALL_ROBOTS_VERSION,
        &crate::support::genome(1),
    );
    assert_eq!(h.last().unwrap().view, Some(View::from(&robot.camera())));
    // Once the host orbits, its yaw holds for both.
    h.stage.orbit(50.0, ELEVATION).unwrap();
    h.stage.set_view(StageView::Stage { key: "w".into() });
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().view, Some(own(50.0)));
}

#[test]
fn a_wild_creature_alone_stays_in_frame_through_every_reaction() {
    // Ears, welded side arms and lobe arms raised as hands, and no hand.
    for seed in [0, 1, 2, 4] {
        let mut h = harness(Target::Image, BuildMode::Inline);
        h.stage.resize(288, 288, 1.0).unwrap();
        h.stage.set_creatures(&[wild("w", seed)]);
        h.stage.set_view(StageView::Stage { key: "w".into() });
        h.until_drawn(&["w"]);
        let model = wild_model(seed);
        let reach = model.reach();
        for reaction in REACTIONS {
            h.stage.play("w", reaction);
            // Through the whole reaction, its jump's apex and its raised
            // hand included, at 60 Hz.
            let end = model.motion.reaction(reaction).duration + 0.1;
            for _ in 0..(end * 60.0).ceil() as usize {
                h.step(1.0 / 60.0);
                let frame = h.last().unwrap();
                let view = frame.view.unwrap();
                for i in 0..8 {
                    let corner = [0, 1, 2].map(|k| {
                        if i >> k & 1 == 0 {
                            reach.lo[k]
                        } else {
                            reach.hi[k]
                        }
                    });
                    let p = view.project(corner).expect("in front of the camera");
                    assert!(p[0].abs() <= FILL + 1e-9 && p[1].abs() <= FILL + 1e-9);
                }
                let pose = &frame.item("w").unwrap().pose;
                for v in posed_vertices(&model, pose) {
                    let p = view.project(v).expect("in front of the camera");
                    assert!(
                        p[0].abs() <= 1.0 && p[1].abs() <= 1.0,
                        "probe/{seed} {reaction:?} at {}: {p:?}",
                        frame.stage_time
                    );
                }
            }
        }
    }
}

/// The mixed cast of 42: Wild creatures of probe genomes 0 to 20 and small
/// robots of probe genomes 100 to 120, alternating.
pub fn mixed_cast() -> Vec<CreatureSpec> {
    (0..21)
        .flat_map(|i| {
            [
                wild(&format!("w{i}"), i),
                CreatureSpec::small_robot(format!("r{i}"), probe_genome(100 + i).to_vec()),
            ]
        })
        .collect()
}

#[test]
fn the_mixed_plaza_breaks_no_rule_and_taps_find_each_type() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.resize(1600, 1000, 1.0).unwrap();
    let cast = mixed_cast();
    let keys: Vec<&str> = cast.iter().map(|s| s.key.as_str()).collect();
    h.stage.set_creatures(&cast);
    h.until_drawn(&keys);
    // Until the plaza holds still: every creature drawn where the latest
    // layout places it.
    h.until("the latest layout installed", |h| {
        h.builder.settle();
        let calls = h.builder.layout_calls();
        let latest = calls.last().unwrap();
        latest.finished
            && latest.robots.len() == 42
            && h.last()
                .unwrap()
                .items
                .iter()
                .all(|i| latest.place(&i.key, i.generation) == Some(i.offset))
    });
    let layout = h.builder.layout_calls().pop().unwrap();
    let placed = layout.placed.as_ref().unwrap();
    assert_eq!(clashes(placed, &layout.prints), []);

    // Each creature's face, where its `face` anchor is on screen, is
    // tapped to its own key.
    let anchors = h.stage.anchors();
    for key in &keys {
        let face = anchors
            .iter()
            .find(|a| a.key == *key && a.name == "face")
            .unwrap_or_else(|| panic!("{key} has a face anchor"));
        assert!(face.visible, "{key}");
        assert_eq!(h.stage.hit(face.x, face.y).as_deref(), Some(*key));
    }
    assert_eq!(h.stage.tap(1.0, 1.0), None);
    let wild_tapped = keys.iter().find(|k| k.starts_with('w')).unwrap();
    let face = anchors
        .iter()
        .find(|a| a.key == *wild_tapped && a.name == "face")
        .unwrap();
    assert_eq!(h.stage.tap(face.x, face.y).as_deref(), Some(*wild_tapped));
}
