//! The stage camera fitted to a creature's 2D picture through the stage:
//! a square set on the stage view fits the creature shown alone, orbit and
//! zoom wait while it is set, clearing it restores the framing exactly, the
//! plaza ignores it, and a creature's picture margins arrive once a worker
//! has fitted it.

use avatar_3d::model::camera::frame_box;
use avatar_3d_stage::{
    picture_fit, picture_view, BuildMode, InvalidArgument, PictureSquare, StageView, Target, View,
    SMALL_ROBOTS, SMALL_ROBOTS_VERSION, WILD,
};
use avatar_svg::wild::probe_genome;

use crate::support::{genome, harness, model, spec, Harness};

/// The frame the tests draw: 400 by 600 device pixels at two pixels a
/// point, so 200 by 300 points.
const FRAME: (u32, u32, f64) = (400, 600, 2.0);

/// Where the picture sits, in points: 120 points across, 150 down from
/// the top, its left edge 40 points in.
const SQUARE: PictureSquare = PictureSquare {
    x: 40.0,
    y: 150.0,
    edge: 120.0,
};

/// A harness drawing `FRAME`, building inline, with a small robot `r` and
/// a Wild creature `w` in the cast.
fn staged_harness() -> Harness {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.resize(FRAME.0, FRAME.1, FRAME.2).unwrap();
    h.stage.set_creatures(&[
        spec("r", 5),
        avatar_3d_stage::CreatureSpec::wild("w", probe_genome(4).to_vec(), 3),
    ]);
    h.until_drawn(&["r", "w"]);
    h
}

/// The view the stage fits `r`, the robot of seed 5, to the picture in
/// `square`.
fn fitted(square: PictureSquare) -> View {
    let fit = picture_fit(&model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5)))
        .expect("a robot has a picture");
    picture_view(&fit, FRAME.0, FRAME.1, FRAME.2, square).expect("the robot fits")
}

#[test]
fn a_square_fits_the_creature_shown_alone_and_orbit_and_zoom_wait_until_it_is_cleared() {
    let mut h = staged_harness();
    h.stage.set_view(StageView::Stage { key: "r".into() });
    h.until("r alone", |h| {
        h.last()
            .is_some_and(|f| f.items.len() == 1 && f.items[0].key == "r")
    });
    let framed = h.last().unwrap().view.unwrap();

    h.stage.set_picture(Some(SQUARE)).unwrap();
    h.frame().unwrap();
    let view = h.last().unwrap().view.unwrap();
    assert_eq!(view, fitted(SQUARE));
    assert_ne!(view, framed);
    assert_ne!(
        view.shift,
        [0.0, 0.0],
        "the square is placed by the lens shift"
    );

    // The anchors and taps follow the fitted camera: the creature is hit
    // where its picture stands, and nothing far outside the square is.
    let anchors = h.stage.anchors();
    let ground = anchors.iter().find(|a| a.name == "ground").unwrap();
    assert!(
        ground.x > SQUARE.x && ground.x < SQUARE.x + SQUARE.edge,
        "the ground anchor at {} lies across the square",
        ground.x
    );
    assert!(ground.y > SQUARE.y && ground.y < SQUARE.y + 1.2 * SQUARE.edge);
    let fit = picture_fit(&model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5))).unwrap();
    let ink = fit.picture.ink_in_square(None);
    let middle = (
        SQUARE.x + 0.5 * (ink[0] + ink[2]) * SQUARE.edge,
        SQUARE.y + 0.5 * (ink[1] + ink[3]) * SQUARE.edge,
    );
    assert_eq!(h.stage.hit(middle.0, middle.1).as_deref(), Some("r"));
    assert_eq!(h.stage.hit(5.0, 5.0), None);

    // Orbit and zoom are kept but do not move the camera while the square
    // is set.
    h.stage.orbit(40.0, 30.0).unwrap();
    h.stage.zoom(2.0).unwrap();
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().view.unwrap(), view);

    // A square moved moves the creature with it, seen the same.
    let moved = PictureSquare {
        x: 10.0,
        y: 20.0,
        ..SQUARE
    };
    h.stage.set_picture(Some(moved)).unwrap();
    h.frame().unwrap();
    let there = h.last().unwrap().view.unwrap();
    assert_eq!(there, fitted(moved));
    assert_eq!((there.eye, there.target), (view.eye, view.target));

    // Cleared, the stage frames the creature through the orbit and zoom
    // it kept, bit for bit as a stage never given a square.
    h.stage.set_picture(None).unwrap();
    h.frame().unwrap();
    let robot = model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5));
    let reach = robot.reach();
    let aspect = f64::from(FRAME.0) / f64::from(FRAME.1);
    let orbit = View::from(&frame_box(reach.lo, reach.hi, 40.0, 30.0, aspect, 2.0));
    assert_eq!(h.last().unwrap().view.unwrap(), orbit);
    assert_eq!(orbit.shift, [0.0, 0.0]);
}

#[test]
fn the_plaza_ignores_the_square() {
    let mut h = staged_harness();
    let plaza = h.last().unwrap().view.unwrap();
    h.stage.set_picture(Some(SQUARE)).unwrap();
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().view.unwrap(), plaza);
}

#[test]
fn a_square_that_is_not_finite_or_has_no_edge_is_refused() {
    let h = staged_harness();
    for square in [
        PictureSquare {
            x: f64::NAN,
            ..SQUARE
        },
        PictureSquare {
            y: f64::INFINITY,
            ..SQUARE
        },
        PictureSquare {
            edge: 0.0,
            ..SQUARE
        },
        PictureSquare {
            edge: -1.0,
            ..SQUARE
        },
    ] {
        assert_eq!(h.stage.set_picture(Some(square)), Err(InvalidArgument));
    }
    assert_eq!(h.stage.set_picture(None), Ok(()));
}

#[test]
fn margins_arrive_once_a_worker_has_fitted_the_creature() {
    let mut h = staged_harness();
    // Built for the plaza, neither creature is fitted, so asking starts the
    // work and returns nothing yet.
    assert_eq!(h.stage.picture_margins("r"), None);
    assert_eq!(h.stage.picture_margins("nobody"), None);
    let before = h.builder.frames().0.len();
    h.frame().unwrap();
    // The request asked one framing job, which, inline, landed in that
    // render call.
    assert_eq!(h.builder.frames().0.len(), before + 1);
    let want = picture_fit(&model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5)))
        .unwrap()
        .margins
        .unwrap();
    assert_eq!(h.stage.picture_margins("r"), Some(want));
    assert_eq!(h.stage.picture_margins("nobody"), None);
    assert!(want.top >= 0.0 && want.left >= 0.0 && want.right >= 0.0 && want.bottom >= 0.0);

    // The Wild creature was not asked for and stays unfitted until it is.
    assert!(h.builder.frames().0.iter().all(|(key, _)| key == "r"));
    assert_eq!(h.stage.picture_margins("w"), None);
    h.frame().unwrap();
    assert_eq!(h.builder.frames().0.len(), before + 2);
    let wild = picture_fit(&model(WILD, 3, &probe_genome(4)))
        .unwrap()
        .margins
        .unwrap();
    assert_eq!(h.stage.picture_margins("w"), Some(wild));

    // A key dropped from the cast has none.
    h.stage.set_creatures(&[spec("r", 5)]);
    h.frame().unwrap();
    assert_eq!(h.stage.picture_margins("w"), None);
    assert_eq!(h.stage.picture_margins("r"), Some(want));
}
