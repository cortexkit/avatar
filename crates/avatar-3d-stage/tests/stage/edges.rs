//! Texture edges: the edge a robot's layers need where it is drawn, and how
//! the stage moves a staged robot's layers to it.

use avatar_3d::model::camera::{frame_box, Bounds, AZIMUTH, ELEVATION};
use avatar_3d::model::{BuildOptions, Model, TextureContent};
use avatar_3d::motion::math::{cos, sin};
use avatar_3d_stage::{
    edge_target, BuildMode, EdgeCanvas, StageView, Target, View, FIRST_EDGE, SHRINK_AFTER,
    SMALL_ROBOTS, SMALL_ROBOTS_VERSION, WILD,
};
use avatar_svg::wild::{decode_genome, probe_genome, Generation, Layout};

use crate::support::{
    fresh, genome, harness, harness_with, robot, spec, warm_reach, Harness, TextureWork,
};

/// The robot of seed 1 with its reach box worked out.
fn reaching_robot() -> Model {
    warm_reach(&genome(1));
    robot(&genome(1))
}

/// The edge target of `robot` alone on a stage frame of `w` × `h` device
/// pixels, at the default view.
fn staged_target(robot: &Model, w: u32, h: u32) -> u32 {
    let reach = robot.reach();
    let camera = frame_box(
        reach.lo,
        reach.hi,
        AZIMUTH,
        ELEVATION,
        f64::from(w) / f64::from(h),
        1.0,
    );
    edge_target(
        robot,
        EdgeCanvas::Largest,
        reach,
        &View::from(&camera),
        [0.0; 3],
        h,
    )
}

/// The smallest square frame edge, in steps of 8 px, whose target is `edge`.
fn square_for(robot: &Model, edge: u32) -> u32 {
    (1..=512)
        .map(|k| 8 * k)
        .find(|&s| staged_target(robot, s, s) == edge)
        .unwrap_or_else(|| panic!("a square frame needs {edge} px"))
}

#[test]
fn the_edge_target_follows_the_projected_canvas() {
    let robot = reaching_robot();
    let reach = robot.reach();
    let camera = frame_box(reach.lo, reach.hi, AZIMUTH, ELEVATION, 1.0, 1.0);
    let view = View::from(&camera);
    let target = |offset: [f64; 3], h: u32| {
        edge_target(&robot, EdgeCanvas::Largest, reach, &view, offset, h)
    };

    // Powers of two from 64 to 512, growing with the frame.
    let mut last = 0;
    for h in (1..=200).map(|k| 10 * k) {
        let edge = target([0.0; 3], h);
        assert!(edge.is_power_of_two() && (64..=512).contains(&edge));
        assert!(edge >= last);
        last = edge;
    }
    assert_eq!((target([0.0; 3], 1), target([0.0; 3], 2000)), (64, 512));
    // The projected edge is proportional to the frame's height, so doubling
    // a frame doubles an edge above the floor, up to 512.
    for h in (1..=100).map(|k| 10 * k) {
        let edge = target([0.0; 3], h);
        if edge > 64 {
            assert_eq!(target([0.0; 3], 2 * h), (2 * edge).min(512), "at {h} px");
        }
    }
    // Farther from the camera, smaller; nearer, larger.
    let h = square_for(&robot, 256);
    assert_eq!(target([0.0; 3], h), 256);
    let back: [f64; 3] = std::array::from_fn(|k| -(camera.eye[k] - camera.target[k]));
    assert!(target(back, h) < 256);
    let near: [f64; 3] = std::array::from_fn(|k| 0.5 * (camera.eye[k] - camera.target[k]));
    assert!(target(near, h) > 256);
    // A box reaching behind the camera needs the largest edge.
    let behind: [f64; 3] = std::array::from_fn(|k| 2.0 * (camera.eye[k] - camera.target[k]));
    assert_eq!(target(behind, h), 512);
}

/// Renders until `done`, checking that every frame draws `a` from
/// resident layers.
fn until_checked(h: &mut Harness, what: &str, done: impl Fn(&Harness) -> bool) {
    h.until(what, |h| {
        let item = h.item("a");
        assert!(item.missing.is_empty());
        done(h)
    });
}

#[test]
fn a_staged_robot_moves_to_a_larger_edge_once_and_never_back_to_a_late_smaller_one() {
    let robot = reaching_robot();
    let (s256, s512) = (square_for(&robot, 256), square_for(&robot, 512));
    // Two workers, so a second texture job asked for while the first is
    // held would start, and show in the log.
    let mut h = harness_with(Target::Image, BuildMode::Workers, 2, true);
    h.builder.hold_textures();
    h.stage.resize(s256, s256, 1.0).unwrap();
    h.stage.set_view(StageView::Stage { key: "a".into() });
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    assert_eq!(h.item("a").edge, FIRST_EDGE);

    // The first drawn frame wants 256 px; the old layers keep showing
    // while the new ones are made.
    h.builder
        .wait_for_textures("the 256 px layers", |c| c.len() == 1);
    // A larger target meanwhile asks for nothing more while that one is
    // outstanding.
    h.stage.resize(s512, s512, 1.0).unwrap();
    for _ in 0..20 {
        h.frame().unwrap();
        let item = h.item("a");
        assert_eq!(item.edge, FIRST_EDGE);
        assert!(item.missing.is_empty());
    }
    let calls = h.builder.texture_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].px, matches!(calls[0].work, TextureWork::Layers(_))),
        (256, true)
    );

    // The 256 px layers land after 512 px was wanted: dropped, and the
    // 512 px ones are made next and installed.
    h.land_textures();
    until_checked(&mut h, "512 px layers", |h| h.item("a").edge == 512);
    let calls = h.builder.texture_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].px, 512);
    let edges: Vec<u32> = h
        .fake
        .frames()
        .iter()
        .filter_map(|f| f.item("a"))
        .map(|i| i.edge)
        .collect();
    assert!(
        edges.iter().all(|e| *e == FIRST_EDGE || *e == 512),
        "{edges:?}"
    );
    assert!(h.fake.layer_changes().iter().all(|c| c.layers.edge != 256));
}

#[test]
fn a_smaller_target_moves_the_edge_after_two_seconds_at_or_below_half() {
    let robot = reaching_robot();
    let s512 = square_for(&robot, 512);
    let small = staged_target(&robot, 64, 48);
    assert!(2 * small <= 512);
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(s512, s512, 1.0).unwrap();
    h.stage.set_view(StageView::Stage { key: "a".into() });
    h.stage.set_creatures(&[spec("a", 1)]);
    h.step(0.1);
    // Larger at once: asked on the first frame, installed on the next.
    h.step(0.1);
    assert_eq!(h.item("a").edge, 512);

    h.stage.resize(64, 48, 1.0).unwrap();
    h.step(0.1);
    let low_from = h.last().unwrap().stage_time;
    let calls = h.builder.texture_calls().len();
    loop {
        h.step(0.1);
        let t = h.last().unwrap().stage_time;
        let made = h.builder.texture_calls().len() > calls;
        assert_eq!(made, t - low_from >= SHRINK_AFTER, "at {t}");
        assert_eq!(h.item("a").edge, 512);
        if made {
            break;
        }
    }
    assert_eq!(h.builder.texture_calls().last().unwrap().px, small);
    h.step(0.1);
    assert_eq!(h.item("a").edge, small);
    assert!(h.item("a").missing.is_empty());
}

/// The edge target of the robot of `key`, built from the genome of `seed`,
/// at its place in the latest frame, through that frame's camera: within
/// its reach box when `staged`, within the box that holds it in the plaza.
fn target_in_frame(h: &Harness, key: &str, seed: u32, staged: bool) -> u32 {
    warm_reach(&genome(seed));
    let robot = robot(&genome(seed));
    let frame = h.last().unwrap();
    let view = frame.view.expect("a frame drawing robots has a camera");
    let bounds = if staged { robot.reach() } else { robot.bound() };
    let canvas = if staged {
        EdgeCanvas::Largest
    } else {
        EdgeCanvas::Face
    };
    edge_target(
        &robot,
        canvas,
        bounds,
        &view,
        frame.item(key).unwrap().offset,
        frame.height_px,
    )
}

#[test]
fn staging_one_robot_changes_no_hidden_robots_edge() {
    let robot = reaching_robot();
    let s512 = square_for(&robot, 512);
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(s512, s512, 1.0).unwrap();
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.step(0.1);
    let b = h.drawn_generation("b").unwrap();
    // In the plaza each robot is aimed at the edge its place needs.
    for _ in 0..30 {
        h.step(0.1);
    }
    let (plaza_a, plaza_b) = (
        target_in_frame(&h, "a", 1, false),
        target_in_frame(&h, "b", 2, false),
    );
    assert_eq!((h.item("a").edge, h.item("b").edge), (plaza_a, plaza_b));
    let calls = h.builder.texture_calls().len();

    h.stage.set_view(StageView::Stage { key: "a".into() });
    for _ in 0..30 {
        h.step(0.1);
    }
    assert_eq!(h.item("a").edge, 512);
    assert_eq!(h.fake.layers("b", b).unwrap().edge, plaza_b);
    assert!(h.builder.texture_calls()[calls..]
        .iter()
        .all(|c| c.key == "a"));

    // Back in the plaza, `a` shrinks to its place's edge once that has
    // stayed at or below half its edge for SHRINK_AFTER; `b` never moved.
    h.stage.set_view(StageView::Plaza);
    for _ in 0..30 {
        h.step(0.1);
    }
    let back_a = if 2 * plaza_a <= 512 { plaza_a } else { 512 };
    assert_eq!((h.item("a").edge, h.item("b").edge), (back_a, plaza_b));
}

#[test]
fn a_plaza_robot_shown_large_is_raised_above_the_first_edge() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    // One robot on a large frame fills it.
    h.stage.resize(1600, 1600, 1.0).unwrap();
    h.stage.set_creatures(&[spec("a", 1)]);
    h.step(0.1);
    let target = target_in_frame(&h, "a", 1, false);
    assert!(target > FIRST_EDGE, "{target}");
    h.until("a raised to its target", |h| h.item("a").edge == target);
    assert!(h.item("a").missing.is_empty());
    // A key first listed now is built at the edge the plaza's robots were
    // aimed at.
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.step(0.1);
    assert_eq!(h.builder.calls_for("b")[0].px, target);
}

#[test]
fn plaza_robots_shown_small_stay_at_or_below_the_first_edge() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    let keys = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    let cast: Vec<_> = keys.iter().zip(1..).map(|(k, s)| spec(k, s)).collect();
    h.stage.set_creatures(&cast);
    // Past SHRINK_AFTER, so a target at or below half an edge has moved it.
    for _ in 0..40 {
        h.step(0.1);
    }
    for (key, seed) in keys.iter().zip(1..) {
        let target = target_in_frame(&h, key, seed, false);
        assert!(target <= FIRST_EDGE, "{key}: {target}");
        assert_eq!(h.item(key).edge, target, "{key}");
    }
}

#[test]
fn the_staged_robot_is_aimed_through_the_orbited_and_zoomed_camera() {
    let robot = reaching_robot();
    let s512 = square_for(&robot, 512);
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(s512, s512, 1.0).unwrap();
    h.stage.set_creatures(&[spec("a", 1)]);
    h.stage.set_view(StageView::Stage { key: "a".into() });
    h.until("a at 512", |h| h.item("a").edge == 512);
    // Four times as far, it needs a smaller edge, and moves to it once the
    // target has stayed there for SHRINK_AFTER.
    h.stage.zoom(4.0).unwrap();
    h.step(0.1);
    let target = target_in_frame(&h, "a", 1, true);
    assert!(target <= 128, "{target}");
    for _ in 0..30 {
        h.step(0.1);
    }
    assert_eq!(h.item("a").edge, target);
}

/// The smallest power of two from 64 to 512 at least `px`.
fn edge_at_least(px: f64) -> u32 {
    let mut edge = 64;
    while edge < 512 && f64::from(edge) < px {
        edge *= 2;
    }
    edge
}

/// A canvas `extent` projection units wide on `model`, projected through
/// `view` at the depth of the nearest corner of `bounds`, on a frame `h`
/// device pixels high, in device pixels.
fn projected(model: &Model, extent: u32, bounds: Bounds, view: &View, h: u32) -> f64 {
    let projector = view.projector();
    let depth = (0..8)
        .map(|i| {
            let corner: [f64; 3] = std::array::from_fn(|k| {
                if i >> k & 1 == 0 {
                    bounds.lo[k]
                } else {
                    bounds.hi[k]
                }
            });
            projector.project(corner).expect("in front of the camera")[2]
        })
        .fold(f64::INFINITY, f64::min);
    let unit = if model.wild.is_some() {
        avatar_3d::wild::SCALE
    } else {
        avatar_3d::robot::UNIT
    };
    let half = 0.5 * view.fov_y_degrees.to_radians();
    f64::from(extent) * unit * f64::from(h) * cos(half) / (2.0 * depth * sin(half))
}

/// The largest canvas edge of `model`'s bindings of the faces and stalk
/// eyes, or with `faces` false of every binding.
fn largest_canvas(model: &Model, faces: bool) -> Option<u32> {
    model
        .textures
        .iter()
        .filter(|t| {
            !faces
                || matches!(
                    t.binding.content,
                    TextureContent::Face { .. } | TextureContent::StalkEye { .. }
                )
        })
        .map(|t| t.binding.extent)
        .max()
}

/// Sized by [`EdgeCanvas::Face`], as the plaza sizes, the edge follows the
/// face's canvas, the largest of the face and stalk-eye bindings, so a Wild
/// creature's whole-canvas marks and hide do not raise it, and a creature
/// without a face follows its largest canvas; sized by
/// [`EdgeCanvas::Largest`], as the single-creature stage sizes, it follows
/// the largest canvas of every binding. Every layer shares the edge.
#[test]
fn the_edge_is_sized_by_the_canvas_asked_for() {
    // Probe 2 drawn without a face keeps its hide pattern on its marks.
    let spotted = probe_genome(2);
    let faceless = Layout::new_without_face(&decode_genome(&spotted), Generation::V3).unwrap();
    let creatures = [
        ("wild probe/7", fresh(WILD, 3, &probe_genome(7))),
        (
            "robot of seed 31",
            fresh(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(31)),
        ),
        (
            "faceless wild probe/2",
            avatar_3d::wild::build_layout(&faceless, &spotted, BuildOptions::untextured()).unwrap(),
        ),
    ];
    let mut wild_smaller = false;
    for (label, model) in &creatures {
        let bounds = model.bound();
        let camera = frame_box(bounds.lo, bounds.hi, AZIMUTH, ELEVATION, 1.0, 1.0);
        let view = View::from(&camera);
        let face = largest_canvas(model, true);
        let all = largest_canvas(model, false).expect("every creature here has a texture");
        assert_eq!(face.is_none(), label.starts_with("faceless"), "{label}");
        for h in (1..=60).map(|k| 20 * k) {
            let sized_by = face.unwrap_or(all);
            let want = edge_at_least(projected(model, sized_by, bounds, &view, h));
            let target = |canvas| edge_target(model, canvas, bounds, &view, [0.0; 3], h);
            assert_eq!(target(EdgeCanvas::Face), want, "{label} at {h} px");
            let largest = edge_at_least(projected(model, all, bounds, &view, h));
            assert_eq!(target(EdgeCanvas::Largest), largest, "{label} at {h} px");
            wild_smaller |= label.starts_with("wild") && want < largest;
        }
    }
    assert!(
        wild_smaller,
        "the Wild creature's face canvas sets a smaller edge than its marks would"
    );
}
