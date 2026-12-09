//! A creature fitted to its 2D picture, drawn on the GPU: the frame's
//! alpha box is the box of its rest pose's silhouette as the fitted camera
//! projects it.

use avatar_3d::model::fit::rest_points;
use avatar_3d::model::BuildOptions;
use avatar_3d::motion::Rest;
use avatar_3d::robot::{build_at, Version};
use avatar_3d_stage::{picture_fit, picture_view, Alpha, Background, PictureSquare, StageView};
use avatar_small_robots::GENOME_LEN;

use crate::{drawn, genome, inline_stage, renderer, robot_spec, until_ready, TICK};

/// How far each edge of the drawn alpha box may lie from the projected
/// silhouette's, in pixels: half a pixel for where the coverage crosses
/// half, and the rest for the triangles' edges between their vertices.
const TOLERANCE_PX: f64 = 1.5;

#[test]
#[ignore = "needs a GPU adapter"]
fn a_fitted_creature_is_drawn_where_its_rest_silhouette_projects() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let (width, height) = (288_u32, 432_u32);
    let stage = inline_stage(renderer, width, height);
    stage.set_creatures(&[robot_spec("a", 7)]);
    stage.set_view(StageView::Stage { key: "a".into() });
    let square = PictureSquare {
        x: 40.0,
        y: 150.0,
        edge: 200.0,
    };
    stage.set_picture(Some(square)).unwrap();
    stage.settle_instantly("a", Rest::Awake);
    let mut t = 10.0;
    until_ready(&stage, &["a"], &mut t, TICK);
    let image = drawn(stage.render_to_image(t + 1.0));

    // Coverage above half: the creature, not the ground shadow, whose
    // opacity never reaches a third.
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for y in 0..image.height {
        for x in 0..image.width {
            if image.pixels[((y * image.width + x) * 4 + 3) as usize] >= 128 {
                lo = [lo[0].min(f64::from(x)), lo[1].min(f64::from(y))];
                hi = [hi[0].max(f64::from(x + 1)), hi[1].max(f64::from(y + 1))];
            }
        }
    }
    let drawn_box = [lo[0], lo[1], hi[0], hi[1]];

    let genome: [u8; GENOME_LEN] = genome(503, 7).try_into().unwrap();
    let model = build_at(&genome, Version::V1, BuildOptions::untextured());
    let fit = picture_fit(&model).expect("a robot has a picture");
    let view = picture_view(&fit, width, height, 1.0, square).expect("the robot fits");
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in rest_points(&model) {
        let [x, y] = view.to_screen(p, width, height).expect("in front");
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x), hi[1].max(y)];
    }
    let silhouette = [lo[0], lo[1], hi[0], hi[1]];
    for k in 0..4 {
        assert!(
            (drawn_box[k] - silhouette[k]).abs() <= TOLERANCE_PX,
            "the drawn box {drawn_box:?} against the fitted silhouette {silhouette:?}"
        );
    }
    // And the silhouette is where the picture puts the ink.
    let ink = fit.picture.ink_in_square(Some(200));
    let bottom = square.y + ink[3] * square.edge;
    assert!(
        (silhouette[3] - bottom).abs() < 1e-6,
        "{silhouette:?} against bottom {bottom}"
    );
}

/// The box round the pixels of `image` covered above half: the creature,
/// not the ground shadow, whose opacity never reaches a third.
fn alpha_box(image: &avatar_3d_stage::Image) -> [f64; 4] {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for y in 0..image.height {
        for x in 0..image.width {
            if image.pixels[((y * image.width + x) * 4 + 3) as usize] >= 128 {
                lo = [lo[0].min(f64::from(x)), lo[1].min(f64::from(y))];
                hi = [hi[0].max(f64::from(x + 1)), hi[1].max(f64::from(y + 1))];
            }
        }
    }
    [lo[0], lo[1], hi[0], hi[1]]
}

/// The box round `points` as `view` places them in a frame `width` by
/// `height` pixels.
fn screen_box(
    view: &avatar_3d_stage::View,
    points: &[[f64; 3]],
    width: u32,
    height: u32,
) -> [f64; 4] {
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in points {
        let [x, y] = view.to_screen(*p, width, height).expect("in front");
        lo = [lo[0].min(x), lo[1].min(y)];
        hi = [hi[0].max(x), hi[1].max(y)];
    }
    [lo[0], lo[1], hi[0], hi[1]]
}

#[test]
#[ignore = "needs a GPU adapter"]
fn the_first_frame_of_a_turn_in_is_drawn_where_the_fit_from_straight_on_puts_it() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let (width, height) = (288_u32, 432_u32);
    let stage = inline_stage(renderer, width, height);
    stage.set_creatures(&[robot_spec("a", 7)]);
    stage.set_view(StageView::Stage { key: "a".into() });
    let square = PictureSquare {
        x: 40.0,
        y: 150.0,
        edge: 200.0,
    };
    stage.set_picture(Some(square)).unwrap();
    stage.settle_instantly("a", Rest::Awake);
    let mut t = 10.0;
    until_ready(&stage, &["a"], &mut t, TICK);
    stage.turn_in(0.25).unwrap();
    let drawn_box = alpha_box(&drawn(stage.render_to_image(t + 1.0)));

    let genome: [u8; GENOME_LEN] = genome(503, 7).try_into().unwrap();
    let model = build_at(&genome, Version::V1, BuildOptions::untextured());
    let fit = picture_fit(&model).expect("a robot has a picture");
    let points = rest_points(&model);
    let straight = picture_view(&fit.turned(&model, 0.0), width, height, 1.0, square)
        .expect("the robot fits from straight on");
    let predicted = screen_box(&straight, &points, width, height);
    let at_rest = picture_view(&fit, width, height, 1.0, square).expect("the robot fits");
    let fitted = screen_box(&at_rest, &points, width, height);
    eprintln!(
        "drawn {drawn_box:?}, predicted from straight on {predicted:?}, fitted at rest {fitted:?}"
    );
    for k in 0..4 {
        assert!(
            (drawn_box[k] - predicted[k]).abs() <= TOLERANCE_PX,
            "the drawn box {drawn_box:?} against the silhouette from straight on {predicted:?}"
        );
    }
    // The fit at rest, from the robot's own yaw, puts some edge further off
    // than the tolerance, so only the view from straight on matches.
    assert!(
        (0..4).any(|k| (drawn_box[k] - fitted[k]).abs() > TOLERANCE_PX),
        "the drawn box {drawn_box:?} also matches the fit at rest {fitted:?}"
    );
}
