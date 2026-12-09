//! A creature fitted to its picture turning in from straight on
//! (`Stage::turn_in`): the first frame after the call is the fit seen from
//! yaw 0, each frame of the turn is the fit at the eased yaw and keeps the
//! picture's ground line and centre, the frame at the end is the fit at
//! rest bit for bit, anchors follow, a later call starts again, a new or
//! cleared square ends the turn, the plaza ignores it, and no `Settled`
//! goes out until it has ended.

use std::f64::consts::PI;

use avatar_3d::model::camera::{frame_box, AZIMUTH, ELEVATION};
use avatar_3d::model::fit::{rest_points, PictureFit};
use avatar_3d::model::Model;
use avatar_3d::motion::Rest;
use avatar_3d_stage::{
    picture_fit, picture_view, BuildMode, CreatureSpec, Event, InvalidArgument, PictureSquare,
    StageView, Target, View, MAX_TURN_IN, SMALL_ROBOTS, SMALL_ROBOTS_VERSION, WILD, WILD_AZIMUTH,
};
use avatar_small_robots::Mood;
use avatar_svg::wild::{math, probe_genome};

use crate::fitted::{projected, reach_corners};
use crate::support::{genome, harness, model, spec, Harness};

/// The frame the tests draw: 400 by 600 device pixels at two pixels a
/// point, so 200 by 300 points.
const FRAME: (u32, u32, f64) = (400, 600, 2.0);

/// Where the picture sits, in points.
const SQUARE: PictureSquare = PictureSquare {
    x: 40.0,
    y: 150.0,
    edge: 120.0,
};

/// The turn's length in seconds: 15 frames at 60 Hz.
const TURN: f64 = 0.25;

/// A creature of the cast, as the stage builds it, with its own type's
/// yaw.
struct Cast {
    key: &'static str,
    model: Model,
    own: f64,
}

/// The small robot of seed 5, `r`.
fn robot() -> Cast {
    Cast {
        key: "r",
        model: model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5)),
        own: AZIMUTH,
    }
}

/// The Wild creature of probe genome 4 at version 3, `w`.
fn wild() -> Cast {
    Cast {
        key: "w",
        model: model(WILD, 3, &probe_genome(4)),
        own: WILD_AZIMUTH,
    }
}

/// A harness drawing `FRAME`, building inline, with `r` and `w` in the
/// cast, showing `key` alone fitted to the picture in `SQUARE`.
fn fitted_harness(key: &str) -> Harness {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(FRAME.0, FRAME.1, FRAME.2).unwrap();
    h.stage.set_creatures(&[
        spec("r", 5),
        CreatureSpec::wild("w", probe_genome(4).to_vec(), 3),
    ]);
    h.until_drawn(&["r", "w"]);
    h.stage.set_view(StageView::Stage { key: key.into() });
    h.stage.set_picture(Some(SQUARE)).unwrap();
    h.until(&format!("{key} alone"), |h| {
        h.last()
            .is_some_and(|f| f.items.len() == 1 && f.items[0].key == key)
    });
    h
}

/// The view the stage fits `model` to the picture in `square` with, seen
/// from `yaw` degrees, or from its own type's yaw, the fit at rest, with
/// `None`.
fn view_at(model: &Model, yaw: Option<f64>, square: PictureSquare) -> View {
    let fit = picture_fit(model).expect("the creature has a picture");
    let fit = match yaw {
        Some(yaw) => fit.turned(model, yaw),
        None => fit,
    };
    picture_view(&fit, FRAME.0, FRAME.1, FRAME.2, square).expect("the creature fits")
}

/// The ease of a turn a share `s` of the way through its time.
fn ease(s: f64) -> f64 {
    s * s * (3.0 - 2.0 * s)
}

/// The latest frame's camera and stage time.
fn latest(h: &Harness) -> (View, f64) {
    let frame = h.last().expect("a frame was drawn");
    (
        frame.view.expect("the frame has a camera"),
        frame.stage_time,
    )
}

/// The `Settled` events of `key` so far, with their times.
fn settled(h: &Harness, key: &str) -> Vec<f64> {
    h.events
        .iter()
        .filter_map(|e| match e {
            Event::Settled { key: k, time, .. } if k == key => Some(*time),
            _ => None,
        })
        .collect()
}

/// Checks that `view` shows `cast`'s rest pose standing on its picture's
/// ground line in `SQUARE`, centred on its ink box and no taller than it,
/// as the fit at rest does.
fn keeps_the_picture(cast: &Cast, view: &View, at: &str) {
    let fit = picture_fit(&cast.model).unwrap();
    let edge_px = SQUARE.edge * FRAME.2;
    let ink = fit.picture.ink_in_square(Some(edge_px.round() as u32));
    let [l, t, r, b] = projected(view, &rest_points(&cast.model), FRAME.0, FRAME.1);
    let want_bottom = (SQUARE.y + ink[3] * SQUARE.edge) * FRAME.2;
    let want_centre = (SQUARE.x + 0.5 * (ink[0] + ink[2]) * SQUARE.edge) * FRAME.2;
    let slack = 1e-6 * edge_px;
    assert!(
        (b - want_bottom).abs() < slack,
        "{at}: bottom {b}, not {want_bottom}"
    );
    assert!(
        (0.5 * (l + r) - want_centre).abs() < slack,
        "{at}: centre {}, not {want_centre}",
        0.5 * (l + r)
    );
    assert!(
        b - t <= (ink[3] - ink[1]) * edge_px + slack,
        "{at}: {} px tall",
        b - t
    );
}

#[test]
fn a_turn_starts_straight_on_follows_the_ease_and_ends_on_the_fit_bit_for_bit() {
    for cast in [robot(), wild()] {
        let mut h = fitted_harness(cast.key);
        let at_rest = view_at(&cast.model, None, SQUARE);
        assert_eq!(latest(&h).0, at_rest);

        h.stage.turn_in(TURN).unwrap();
        h.frame().unwrap();
        let (first, start) = latest(&h);
        // The fit seen straight on is the whole fit at yaw 0, as
        // `PictureFit::new` works it out there.
        let fit = picture_fit(&cast.model).unwrap();
        let corners = reach_corners(&cast.model);
        let straight = PictureFit::new(&cast.model, 0.0, ELEVATION, &corners[8..]).unwrap();
        assert_eq!(fit.turned(&cast.model, 0.0), straight, "{}", cast.key);
        assert_eq!(fit.turned(&cast.model, cast.own), fit, "{}", cast.key);
        assert_eq!(
            Some(first),
            picture_view(&straight, FRAME.0, FRAME.1, FRAME.2, SQUARE),
            "{}: the first frame is the fit from straight on",
            cast.key
        );
        assert_eq!(first.eye[0], first.target[0], "seen from straight ahead");

        // Each frame of the turn is the fit at the eased yaw, seen from
        // that yaw, until the frame at or after the end draws the fit at
        // rest itself.
        let mut turning = 0;
        loop {
            let (view, time) = latest(&h);
            let s = (time - start) / TURN;
            let at = format!("{} at {s:.3} of the turn", cast.key);
            keeps_the_picture(&cast, &view, &at);
            if s >= 1.0 {
                assert_eq!(view, at_rest, "{at}");
                break;
            }
            let yaw = ease(s) * cast.own;
            assert_eq!(view, view_at(&cast.model, Some(yaw), SQUARE), "{at}");
            // The eye stands round from the front by the yaw: across the
            // direction of that yaw it lies on the line through the target.
            let (dx, dz) = (view.eye[0] - view.target[0], view.eye[2] - view.target[2]);
            let a = yaw * PI / 180.0;
            let off = dx * math::cos(a) - dz * math::sin(a);
            assert!(off.abs() < 1e-9 * (dx * dx + dz * dz).sqrt(), "{at}: {off}");
            assert!(dx * math::sin(a) + dz * math::cos(a) > 0.0, "{at}");
            turning += usize::from(s > 0.0);
            h.frame().unwrap();
        }
        assert!(turning >= 10, "{}: {turning} frames mid-turn", cast.key);

        // After the turn the frames are the fit at rest.
        for _ in 0..5 {
            h.frame().unwrap();
            assert_eq!(latest(&h).0, at_rest);
        }
    }
}

#[test]
fn a_turn_is_refused_without_a_square_or_outside_its_seconds() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(FRAME.0, FRAME.1, FRAME.2).unwrap();
    h.stage.set_creatures(&[spec("r", 5)]);
    h.until_drawn(&["r"]);
    h.stage.set_view(StageView::Stage { key: "r".into() });
    h.until("r alone", |h| {
        h.last()
            .is_some_and(|f| f.items.len() == 1 && f.items[0].key == "r")
    });
    assert_eq!(h.stage.turn_in(TURN), Err(InvalidArgument));

    h.stage.set_picture(Some(SQUARE)).unwrap();
    for seconds in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -0.0,
        -1.0,
        MAX_TURN_IN + 1e-9,
        60.0,
    ] {
        assert_eq!(h.stage.turn_in(seconds), Err(InvalidArgument), "{seconds}");
    }
    // Refused calls changed nothing: the frames draw the fit at rest.
    let r = robot();
    h.frame().unwrap();
    assert_eq!(latest(&h).0, view_at(&r.model, None, SQUARE));
    assert_eq!(h.stage.turn_in(MAX_TURN_IN), Ok(()));
    h.frame().unwrap();
    assert_eq!(latest(&h).0, view_at(&r.model, Some(0.0), SQUARE));

    // A refused square leaves the one set; clearing it refuses a turn.
    let none = PictureSquare {
        edge: 0.0,
        ..SQUARE
    };
    assert_eq!(h.stage.set_picture(Some(none)), Err(InvalidArgument));
    assert_eq!(h.stage.turn_in(TURN), Ok(()));
    h.stage.set_picture(None).unwrap();
    assert_eq!(h.stage.turn_in(TURN), Err(InvalidArgument));
}

#[test]
fn a_later_turn_starts_again_and_a_new_or_cleared_square_ends_it() {
    let r = robot();
    let mut h = fitted_harness("r");
    h.stage.turn_in(TURN).unwrap();
    for _ in 0..6 {
        h.frame().unwrap();
    }
    let straight = view_at(&r.model, Some(0.0), SQUARE);
    assert_ne!(latest(&h).0, straight, "mid-turn");
    h.stage.turn_in(TURN).unwrap();
    h.frame().unwrap();
    let (view, start) = latest(&h);
    assert_eq!(view, straight, "a later call starts from straight on");

    // The same square again leaves the turn running.
    h.stage.set_picture(Some(SQUARE)).unwrap();
    h.frame().unwrap();
    let (view, time) = latest(&h);
    let s = (time - start) / TURN;
    assert!(s > 0.0 && s < 1.0, "{s}");
    assert_eq!(view, view_at(&r.model, Some(ease(s) * r.own), SQUARE));

    // Another square ends it: the next frame is the fit at rest there.
    let moved = PictureSquare {
        x: 10.0,
        y: 100.0,
        ..SQUARE
    };
    h.stage.set_picture(Some(moved)).unwrap();
    h.frame().unwrap();
    assert_eq!(latest(&h).0, view_at(&r.model, None, moved));

    // Clearing the square ends one too, framing the creature as without a
    // square; set again, it draws the fit at rest, the turn gone.
    h.stage.turn_in(TURN).unwrap();
    h.frame().unwrap();
    assert_eq!(latest(&h).0, view_at(&r.model, Some(0.0), moved));
    h.stage.set_picture(None).unwrap();
    h.frame().unwrap();
    let reach = r.model.reach();
    let aspect = f64::from(FRAME.0) / f64::from(FRAME.1);
    let framed = View::from(&frame_box(
        reach.lo, reach.hi, AZIMUTH, ELEVATION, aspect, 1.0,
    ));
    assert_eq!(latest(&h).0, framed);
    h.stage.set_picture(Some(moved)).unwrap();
    h.frame().unwrap();
    assert_eq!(latest(&h).0, view_at(&r.model, None, moved));
}

#[test]
fn a_turn_holds_back_settled_until_it_has_ended() {
    let r = robot();
    let mut h = fitted_harness("r");
    h.stage.settle_instantly("r", Rest::Awake);
    h.frame().unwrap();
    let first = h.t;
    assert_eq!(settled(&h, "r"), [first]);
    // At rest, a gap advances no time.
    let rested = latest(&h).1;
    h.step(10.0);
    assert_eq!(latest(&h).1, rested);

    // The frame that takes the turn follows the rest, so it takes no step
    // either, and shows the creature from straight on; the turn then runs
    // on stage time with no `Settled` until the frame at its end.
    h.stage.turn_in(TURN).unwrap();
    h.step(3.0);
    let (view, start) = latest(&h);
    assert_eq!(start, rested);
    assert_eq!(view, view_at(&r.model, Some(0.0), SQUARE));
    loop {
        h.frame().unwrap();
        let (view, time) = latest(&h);
        assert!(time > start, "time runs through the turn");
        if time - start >= TURN {
            assert_eq!(view, view_at(&r.model, None, SQUARE));
            break;
        }
        assert_eq!(settled(&h, "r").len(), 1, "no Settled mid-turn");
    }
    assert_eq!(
        settled(&h, "r"),
        [first, h.t],
        "settled again on the turn's last frame"
    );
    // At rest again: a gap advances nothing.
    let after = latest(&h).1;
    h.step(10.0);
    assert_eq!(latest(&h).1, after);

    // An instant settle given with a turn, which would report on the next
    // frame alone, reports only once the turn has ended.
    h.stage.set_state("r", Mood::Neutral, None);
    for _ in 0..30 {
        h.frame().unwrap();
    }
    let before = settled(&h, "r").len();
    h.stage.settle_instantly("r", Rest::Awake);
    h.stage.turn_in(TURN).unwrap();
    h.frame().unwrap();
    let start = latest(&h).1;
    loop {
        h.frame().unwrap();
        let time = latest(&h).1;
        if time - start >= TURN {
            break;
        }
        assert_eq!(settled(&h, "r").len(), before, "no Settled mid-turn");
    }
    assert_eq!(settled(&h, "r").len(), before + 1);
    assert_eq!(settled(&h, "r")[before], h.t);
}

#[test]
fn anchors_and_taps_follow_each_frame_of_the_turn() {
    let r = robot();
    let mut h = fitted_harness("r");
    h.stage.turn_in(TURN).unwrap();
    for _ in 0..5 {
        h.frame().unwrap();
    }
    let frame = h.last().unwrap();
    let view = frame.view.unwrap();
    assert_ne!(view, view_at(&r.model, None, SQUARE), "mid-turn");
    let item = &frame.items[0];
    let anchors = h.stage.anchors();
    assert_eq!(anchors.len(), avatar_3d_stage::ANCHOR_NAMES.len());
    let at_rest = view_at(&r.model, None, SQUARE);
    let mut moved = false;
    for anchor in &anchors {
        let p = avatar_3d_wgpu::frame::anchor(&r.model, &item.pose, anchor.name).unwrap();
        let p = [0, 1, 2].map(|k| p[k] + item.offset[k]);
        let [x, y] = view.to_screen(p, FRAME.0, FRAME.1).unwrap();
        assert!(
            (anchor.x - x / FRAME.2).abs() < 1e-9 && (anchor.y - y / FRAME.2).abs() < 1e-9,
            "{anchor:?} against {:?}",
            [x / FRAME.2, y / FRAME.2]
        );
        let [rx, ry] = at_rest.to_screen(p, FRAME.0, FRAME.1).unwrap();
        moved |= (rx - x).abs() > 1e-6 || (ry - y).abs() > 1e-6;
    }
    assert!(
        moved,
        "the anchors lie elsewhere than through the fit at rest"
    );

    // A tap at the middle of the rest pose through the frame's camera hits
    // the creature.
    let [l, t, r_, b] = projected(&view, &rest_points(&r.model), FRAME.0, FRAME.1);
    let middle = (0.5 * (l + r_) / FRAME.2, 0.5 * (t + b) / FRAME.2);
    assert_eq!(h.stage.hit(middle.0, middle.1).as_deref(), Some("r"));
}

#[test]
fn the_plaza_ignores_a_turn() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(FRAME.0, FRAME.1, FRAME.2).unwrap();
    h.stage.set_creatures(&[spec("r", 5)]);
    h.until_drawn(&["r"]);
    h.stage.set_picture(Some(SQUARE)).unwrap();
    h.frame().unwrap();
    let plaza = latest(&h).0;
    assert_eq!(h.stage.turn_in(TURN), Ok(()));
    for _ in 0..3 {
        h.frame().unwrap();
        assert_eq!(latest(&h).0, plaza);
    }
}
