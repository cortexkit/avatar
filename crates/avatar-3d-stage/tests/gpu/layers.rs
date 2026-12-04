//! What the GPU holds for robots' texture layers, read from the memory
//! report: face sets released after ten seconds unused, and the layer edge
//! following the size a robot is drawn at.

use avatar_3d::model::{BuildOptions, MoodSet};
use avatar_3d::motion::{Actor, Reaction};
use avatar_3d::robot::build_with;
use avatar_3d_stage::{Alpha, Background, Stage, StageView, WgpuRenderer};
use avatar_3d_wgpu::layers::layer_bytes;
use avatar_small_robots::{Mood, GENOME_LEN};

use crate::{genome, inline_stage, renderer, robot_spec, run_for, until_ready, TICK};

/// The edges a robot's layers may have.
const EDGES: [u32; 4] = [64, 128, 256, 512];

/// How many layers robot `index` of the plaza's seed holds resident in a
/// neutral face with no other set: its marks, its chest and its neutral
/// face set.
fn neutral_layers(index: u64) -> u64 {
    let genome: [u8; GENOME_LEN] = genome(503, index).try_into().expect("a genome");
    let options = BuildOptions::default()
        .with_texture_px(64)
        .with_moods(MoodSet::NONE.with(Mood::Neutral));
    build_with(&genome, options)
        .textures
        .iter()
        .filter(|t| t.pixels.is_some())
        .count() as u64
}

/// The resident layer bytes once `seconds` more of frames 0.1 s apart have
/// drawn.
fn resident_after(stage: &Stage<WgpuRenderer>, t: &mut f64, seconds: f64) -> u64 {
    run_for(stage, t, 0.1, seconds);
    stage.memory_report().resident_layers.current
}

/// Seconds after `play` at which robot `index`'s ask reaction swaps the
/// waiting face in and back out, from a neutral rest.
fn ask_face(index: u64) -> (f64, f64) {
    let genome: [u8; GENOME_LEN] = genome(503, index).try_into().expect("a genome");
    let robot = build_with(&genome, BuildOptions::default().with_moods(MoodSet::NONE));
    let mut actor = Actor::new(&robot, Mood::Neutral);
    actor.play(0.0, Reaction::Ask);
    let moments = actor.face_moments(0.0);
    assert_eq!(
        moments.iter().map(|(_, m)| *m).collect::<Vec<_>>(),
        [Mood::Waiting, Mood::Neutral],
        "the ask reaction shows the waiting face, then neutral again"
    );
    (moments[0].0, moments[1].0)
}

#[test]
#[ignore = "needs a GPU adapter"]
fn layer_storage_falls_once_a_set_is_unused_for_ten_seconds_and_not_before() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let stage = inline_stage(renderer, 240, 240);
    stage.set_creatures(&[robot_spec("a", 3)]);
    stage.set_view(StageView::Stage {
        key: "a".to_owned(),
    });
    let mut t = 10.0;
    until_ready(&stage, &["a"], &mut t, TICK);
    // Long enough for the edge to settle at the frame's size.
    run_for(&stage, &mut t, 0.1, 5.0);
    let rest = stage.memory_report().layers.current;
    let (_, out) = ask_face(3);

    // Frames 0.1 s apart from here, so stage time keeps step with `t`.
    // Each play reaches the robot on the next frame, at `t + 0.1`.
    let mut plays = vec![t + 0.1];
    stage.play("a", Reaction::Ask);
    run_for(&stage, &mut t, 0.1, 0.3);
    let with_waiting = stage.memory_report().layers.current;
    assert!(with_waiting > rest, "the waiting set is resident");

    // Used again eight seconds after its face went: kept throughout.
    let again = plays[0] + out + 8.0;
    // Released 10 s after it was last drawn, which is up to 1 s after the
    // pose's face went: the drawn face changes on the next blink, or after
    // 1 s without one.
    let mut released = None;
    while released.is_none() && t < plays[0] + 40.0 {
        if plays.len() == 1 && t + 0.1 >= again {
            stage.play("a", Reaction::Ask);
            plays.push(t + 0.1);
        }
        run_for(&stage, &mut t, 0.1, 0.1);
        let last = *plays.last().expect("played");
        let layers = stage.memory_report().layers.current;
        if t < last + out + 9.9 {
            assert!(
                layers >= with_waiting,
                "kept at {:.1} s, {:.1} s after the last play",
                t - plays[0],
                t - last
            );
        } else if layers < with_waiting {
            released = Some(t - last - out);
        }
    }
    assert_eq!(plays.len(), 2, "played again within ten seconds");
    let after = released.expect("the waiting set is released");
    assert!(
        (9.9..=11.5).contains(&after),
        "released {after:.1} s after the waiting face went"
    );
    run_for(&stage, &mut t, 0.1, 0.3);
    assert_eq!(stage.memory_report().layers.current, rest);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_layer_edge_follows_the_size_a_robot_is_drawn_at() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let stage = inline_stage(renderer, 300, 300);
    stage.set_creatures(&[robot_spec("a", 5), robot_spec("b", 6), robot_spec("c", 8)]);
    stage.set_view(StageView::Stage {
        key: "a".to_owned(),
    });
    let mut t = 10.0;
    until_ready(&stage, &["a"], &mut t, TICK);
    let (na, nb, nc) = (neutral_layers(5), neutral_layers(6), neutral_layers(8));

    // b and c are built while hidden, at the first edge, and keep it; only
    // a's edge follows the frame.
    let staged = resident_after(&stage, &mut t, 5.0);
    let hidden = |bytes: u64, edge_a: u32| bytes - na * layer_bytes(edge_a);
    let edge_a = EDGES
        .into_iter()
        .find(|&e| {
            let rest = staged.checked_sub(na * layer_bytes(e));
            rest.is_some_and(|r| EDGES.iter().any(|&f| r == (nb + nc) * layer_bytes(f)))
        })
        .expect("a's layers and the hidden robots' layers each share an edge");
    assert!(edge_a > 64 && edge_a < 512, "a is drawn at {edge_a} px");

    // Doubling the frame doubles the staged robot's edge, capped at 512.
    stage.resize(600, 600, 1.0).unwrap();
    let doubled = resident_after(&stage, &mut t, 5.0);
    assert_eq!(
        hidden(doubled, (2 * edge_a).min(512)),
        hidden(staged, edge_a),
        "a's edge doubles and the hidden robots' stay"
    );

    // To the plaza and back: a's edge falls to its place's, rises when
    // staged again while b and c keep theirs, and falls once more.
    stage.resize(300, 300, 1.0).unwrap();
    let small = resident_after(&stage, &mut t, 5.0);
    assert_eq!(small, staged);
    stage.set_view(StageView::Plaza);
    let plaza = resident_after(&stage, &mut t, 6.0);
    stage.set_view(StageView::Stage {
        key: "a".to_owned(),
    });
    let restaged = resident_after(&stage, &mut t, 6.0);
    let in_plaza = EDGES.into_iter().find(|&e| {
        e < edge_a
            && restaged.checked_sub(plaza) == Some(na * (layer_bytes(edge_a) - layer_bytes(e)))
    });
    assert!(
        in_plaza.is_some(),
        "staged again, only a's edge rises: {plaza} bytes in the plaza, {restaged} staged"
    );
    stage.set_view(StageView::Plaza);
    assert_eq!(resident_after(&stage, &mut t, 6.0), plaza);
}

#[test]
#[ignore = "needs a GPU adapter"]
fn staging_one_robot_of_the_plaza_changes_no_hidden_robots_edge() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let stage = inline_stage(renderer, 1600, 1000);
    let specs: Vec<_> = (0..33).map(|i| robot_spec(&format!("r{i}"), i)).collect();
    stage.set_creatures(&specs);
    let keys: Vec<String> = (0..33).map(|i| format!("r{i}")).collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let mut t = 10.0;
    until_ready(&stage, &keys, &mut t, TICK);
    let plaza = resident_after(&stage, &mut t, 6.0);

    stage.set_view(StageView::Stage {
        key: "r0".to_owned(),
    });
    let staged = resident_after(&stage, &mut t, 6.0);
    let n = neutral_layers(0);
    assert!(staged > plaza, "the staged robot is drawn larger");
    let grown = staged - plaza;
    let moved = EDGES.iter().any(|&from| {
        EDGES
            .iter()
            .any(|&to| to > from && grown == n * (layer_bytes(to) - layer_bytes(from)))
    });
    assert!(
        moved,
        "the {grown} bytes more are r0's own layers at a larger edge, and no hidden robot's"
    );
}
