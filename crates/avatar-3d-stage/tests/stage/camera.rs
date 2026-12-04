//! The stage camera and what a frame publishes on screen: orbit and zoom,
//! their clamps and framing; taps and anchors in view points.

use avatar_3d::model::camera::{frame_box, AZIMUTH, ELEVATION, FILL};
use avatar_3d::model::{Model, Skin};
use avatar_3d::motion::math::m_apply;
use avatar_3d::motion::{ActorState, Reaction};
use avatar_3d_stage::{
    BuildMode, Event, InvalidArgument, StageView, Target, View, ANCHOR_NAMES, MAX_PITCH, MAX_ZOOM,
    MIN_PITCH, MIN_ZOOM,
};
use avatar_3d_wgpu::frame;
use avatar_small_robots::Mood;

use crate::support::{genome, harness, robot, spec, warm_reach, Harness};

/// The robot of `seed`, with its reach box worked out.
fn reaching(seed: u32) -> Model {
    warm_reach(&genome(seed));
    robot(&genome(seed))
}

/// A harness showing `a`, built from seed 1, alone on a `w` × `h` frame.
fn staged(w: u32, h: u32) -> Harness {
    let mut harness = harness(Target::Image, BuildMode::Inline);
    harness.stage.resize(w, h, 1.0).unwrap();
    harness.stage.set_creatures(&[spec("a", 1)]);
    harness.stage.set_view(StageView::Stage { key: "a".into() });
    harness.frame().unwrap();
    harness
}

/// The stage camera of seed 1's robot, as `frame_box` frames its reach box.
fn framed(yaw: f64, pitch: f64, aspect: f64, zoom: f64) -> View {
    let reach = reaching(1).reach();
    View::from(&frame_box(reach.lo, reach.hi, yaw, pitch, aspect, zoom))
}

#[test]
fn the_default_stage_camera_is_the_robots_own() {
    let mut h = staged(96, 96);
    assert_eq!(
        h.last().unwrap().view,
        Some(View::from(&reaching(1).camera()))
    );
    // On another shape it frames the same box for that shape.
    h.stage.resize(160, 90, 1.0).unwrap();
    h.frame().unwrap();
    assert_eq!(
        h.last().unwrap().view,
        Some(framed(AZIMUTH, ELEVATION, 160.0 / 90.0, 1.0))
    );
}

#[test]
fn orbit_and_zoom_are_absolute_clamped_and_framed_with_frame_box() {
    let mut h = staged(160, 90);
    let aspect = 160.0 / 90.0;
    // (yaw, pitch, zoom) asked for, and as framed.
    let cases = [
        ((30.0, 20.0, 2.0), (30.0, 20.0, 2.0)),
        ((-200.0, 90.0, 10.0), (-200.0, MAX_PITCH, MAX_ZOOM)),
        ((720.0, -15.0, 0.5), (720.0, MIN_PITCH, MIN_ZOOM)),
        ((45.0, 60.0, -3.0), (45.0, 60.0, MIN_ZOOM)),
        ((180.0, 0.0, 4.0), (180.0, 0.0, 4.0)),
    ];
    for ((yaw, pitch, zoom), (want_yaw, want_pitch, want_zoom)) in cases {
        h.stage.orbit(yaw, pitch).unwrap();
        h.stage.zoom(zoom).unwrap();
        h.frame().unwrap();
        assert_eq!(
            h.last().unwrap().view,
            Some(framed(want_yaw, want_pitch, aspect, want_zoom)),
            "{yaw} {pitch} {zoom}"
        );
    }
    // The plaza is seen straight ahead, and the stage view comes back with
    // the orbit and zoom it had.
    h.stage.set_view(StageView::Plaza);
    h.frame().unwrap();
    let plaza = h.last().unwrap().view.unwrap();
    assert_ne!(plaza, framed(180.0, 0.0, aspect, 4.0));
    h.stage.set_view(StageView::Stage { key: "a".into() });
    h.frame().unwrap();
    assert_eq!(
        h.last().unwrap().view,
        Some(framed(180.0, 0.0, aspect, 4.0))
    );
}

#[test]
fn a_non_finite_orbit_or_zoom_is_refused_and_changes_nothing() {
    let mut h = staged(96, 96);
    h.stage.orbit(30.0, 20.0).unwrap();
    h.stage.zoom(2.0).unwrap();
    h.frame().unwrap();
    let before = h.last().unwrap().view;
    for (yaw, pitch) in [
        (f64::NAN, 0.0),
        (0.0, f64::NAN),
        (f64::INFINITY, 0.0),
        (0.0, f64::NEG_INFINITY),
    ] {
        assert_eq!(h.stage.orbit(yaw, pitch), Err(InvalidArgument));
    }
    for zoom in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(h.stage.zoom(zoom), Err(InvalidArgument));
    }
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().view, before);
}

/// Where every corner of each part's rest bounding box lands in normalised
/// device coordinates, moved by each bone the part follows in `pose` and
/// seen through `view`; `None` for a corner behind the camera.
fn part_corners(
    robot: &Model,
    pose: &avatar_3d::motion::Pose,
    view: &View,
) -> Vec<Option<[f64; 2]>> {
    let skins = frame::skin_matrices(robot, pose);
    let mut out = Vec::new();
    for part in &robot.parts {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &part.mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let bones: Vec<usize> = match &part.skin {
            Skin::Rigid { bone } => vec![*bone],
            Skin::Skinned { joints, .. } => {
                let mut b: Vec<usize> = joints.iter().flatten().map(|j| *j as usize).collect();
                b.sort_unstable();
                b.dedup();
                b
            }
            _ => Vec::new(),
        };
        for i in 0..8 {
            let corner = [0, 1, 2].map(|k| if i >> k & 1 == 0 { lo[k] } else { hi[k] });
            if bones.is_empty() {
                out.push(view.project(corner).map(|p| [p[0], p[1]]));
            }
            for b in &bones {
                let moved = m_apply(&skins[*b], corner);
                out.push(view.project(moved).map(|p| [p[0], p[1]]));
            }
        }
    }
    out
}

#[test]
fn at_every_extreme_a_jumping_robot_stays_in_frame() {
    let robot = reaching(1);
    let reach = robot.reach();
    let mut h = staged(160, 90);
    for yaw in [-180.0, -90.0, 0.0, AZIMUTH, 90.0, 180.0] {
        for pitch in [MIN_PITCH, MAX_PITCH] {
            for zoom in [MIN_ZOOM, MAX_ZOOM] {
                h.stage.orbit(yaw, pitch).unwrap();
                h.stage.zoom(zoom).unwrap();
                // The jump with both arms thrown up.
                h.stage.play("a", Reaction::Done);
                for _ in 0..90 {
                    h.step(1.0 / 30.0);
                    let frame = h.last().unwrap();
                    let view = frame.view.unwrap();
                    // The box the robot reaches stays within FILL...
                    for i in 0..8 {
                        let corner = [0, 1, 2].map(|k| {
                            if i >> k & 1 == 0 {
                                reach.lo[k]
                            } else {
                                reach.hi[k]
                            }
                        });
                        let p = view.project(corner).expect("in front of the camera");
                        assert!(
                            p[0].abs() <= FILL + 1e-9 && p[1].abs() <= FILL + 1e-9,
                            "{yaw} {pitch} {zoom}: {p:?}"
                        );
                    }
                    // ... and the posed robot within the frame.
                    let pose = &frame.item("a").unwrap().pose;
                    for p in part_corners(&robot, pose, &view) {
                        let p = p.expect("in front of the camera");
                        assert!(
                            p[0].abs() <= 1.0 && p[1].abs() <= 1.0,
                            "{yaw} {pitch} {zoom}: {p:?}"
                        );
                    }
                    assert!(h.stage.anchors().iter().all(|a| a.visible));
                }
            }
        }
    }
}

#[test]
fn a_tap_hits_the_front_most_robot_and_queues_a_poke() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    // 160 × 90 points at 2 device pixels a point.
    h.stage.resize(320, 180, 2.0).unwrap();
    // Two of the same robot, b standing just behind a.
    h.builder
        .place(&[("a", [0.0, 0.0, 0.0]), ("b", [0.0, 0.0, -0.4])]);
    h.stage.set_creatures(&[spec("a", 1), spec("b", 1)]);
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().keys(), ["a", "b"]);
    let face = h
        .stage
        .anchors()
        .into_iter()
        .find(|x| x.key == "a" && x.name == "face")
        .unwrap();
    assert!(face.visible);
    let (x, y) = (face.x, face.y);

    assert_eq!(h.stage.tap(x, y), Some("a".to_owned()));
    // A resize made after the frame does not change what the frame shows.
    h.stage.resize(90, 300, 1.0).unwrap();
    assert_eq!(h.stage.tap(x, y), Some("a".to_owned()));
    // Misses.
    assert_eq!(h.stage.tap(-5.0, -5.0), None);
    assert_eq!(h.stage.tap(1.0, 1.0), None);
    assert_eq!(h.stage.tap(f64::NAN, y), None);

    // With a gone, the same point hits b, which stood behind it. (The
    // frame is back at the size the layout was made for.)
    h.stage.resize(320, 180, 2.0).unwrap();
    h.stage.set_creatures(&[spec("b", 1)]);
    let before = h.events.len();
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().keys(), ["b"]);
    assert_eq!(h.stage.tap(x, y), Some("b".to_owned()));

    // The tap queued a poke, which the next frame plays.
    h.frame().unwrap();
    let poked = h.last().unwrap().stage_time;
    h.step(0.2);
    let frame = h.last().unwrap();
    let robot = robot(&genome(1));
    let mut actor = ActorState::new(&robot, Mood::Neutral);
    actor.play(poked, Reaction::Poke);
    assert_eq!(
        frame.item("b").unwrap().pose.bones,
        actor.evaluate(&robot, frame.stage_time).bones
    );
    // Every poke went to a robot shown, so none was dropped.
    assert!(!h.events[before..]
        .iter()
        .any(|e| matches!(e, Event::CommandDropped { .. })));
}

/// The anchors of the latest frame as the stage should publish them:
/// `frame::anchor` of each drawn robot's pose, moved to its place,
/// projected through the frame's camera and converted to points.
fn expected_anchors(
    h: &Harness,
    seeds: &[(&str, u32)],
) -> Vec<(String, &'static str, f64, f64, bool)> {
    let frame = h.last().unwrap();
    let view = frame.view.unwrap();
    let (w, hh) = (frame.width_px, frame.height_px);
    let mut out = Vec::new();
    for item in &frame.items {
        let seed = seeds.iter().find(|(k, _)| *k == item.key).unwrap().1;
        let robot = robot(&genome(seed));
        for name in ANCHOR_NAMES {
            let p = frame::anchor(&robot, &item.pose, name).unwrap();
            let p = [0, 1, 2].map(|k| p[k] + item.offset[k]);
            let (x, y, visible) = match view.to_screen(p, w, hh) {
                Some([x, y]) => (
                    x / frame.scale,
                    y / frame.scale,
                    (0.0..=f64::from(w)).contains(&x) && (0.0..=f64::from(hh)).contains(&y),
                ),
                None => (0.0, 0.0, false),
            };
            out.push((item.key.clone(), name, x, y, visible));
        }
    }
    out
}

#[test]
fn anchors_are_the_frames_anchors_projected_into_points() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(300, 120, 2.0).unwrap();
    let seeds = [("a", 1), ("b", 2)];
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.frame().unwrap();
    h.stage.play("a", Reaction::Done);
    h.stage.play("b", Reaction::Hello);
    for view in [
        StageView::Plaza,
        StageView::Stage { key: "b".into() },
        StageView::Plaza,
    ] {
        h.stage.set_view(view.clone());
        h.stage.orbit(70.0, 40.0).unwrap();
        for _ in 0..10 {
            h.step(0.05);
            let want = expected_anchors(&h, &seeds);
            let got = h.stage.anchors();
            assert_eq!(got.len(), want.len());
            let keys = match &view {
                StageView::Plaza => 2,
                StageView::Stage { .. } => 1,
            };
            assert_eq!(got.len(), 3 * keys);
            for (g, w) in got.iter().zip(&want) {
                assert_eq!((g.key.as_str(), g.name), (w.0.as_str(), w.1));
                assert!(
                    (g.x - w.2).abs() < 1e-9 && (g.y - w.3).abs() < 1e-9,
                    "{g:?} {w:?}"
                );
                assert_eq!(g.visible, w.4);
            }
        }
    }
}

#[test]
fn a_paused_stage_lists_no_anchors_and_hits_nothing() {
    let mut h = staged(96, 96);
    let face = h
        .stage
        .anchors()
        .into_iter()
        .find(|x| x.name == "face")
        .unwrap();
    assert_eq!(h.stage.tap(face.x, face.y), Some("a".to_owned()));
    h.stage.pause();
    assert!(h.stage.anchors().is_empty());
    assert_eq!(h.stage.tap(face.x, face.y), None);
    assert!(h.frame().is_err());
    assert!(h.stage.anchors().is_empty());
    h.stage.resume();
    // Nothing is shown until a frame draws the rebuilt robot.
    assert!(h.stage.anchors().is_empty());
    h.frame().unwrap();
    assert_eq!(h.stage.anchors().len(), 3);
}
