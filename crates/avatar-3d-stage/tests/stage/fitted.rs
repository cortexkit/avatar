//! The stage camera fitted to a creature's 2D picture through the stage:
//! a square set on the stage view fits the creature shown alone, seen from
//! straight on as its picture is, orbit and zoom wait while it is set,
//! clearing it restores the framing exactly, the
//! plaza ignores it, a creature's picture margins arrive once a worker
//! has fitted it, and a view that leaves less room round the square than
//! a creature's margins need shrinks the creature into it.

use avatar_3d::model::camera::frame_box;
use avatar_3d::model::fit::{rest_points, PictureFit, Square};
use avatar_3d_stage::{
    picture_fit, picture_view, BuildMode, InvalidArgument, PictureSquare, StageView, Target, View,
    SMALL_ROBOTS, SMALL_ROBOTS_VERSION, WILD,
};
use avatar_3d_wgpu::frame::{drawn_reach, rest_bounds};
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

    // A square moved, still leaving the room the robot's margins need,
    // moves the creature with it, seen the same.
    let moved = PictureSquare {
        x: 10.0,
        y: 100.0,
        ..SQUARE
    };
    let m = picture_fit(&model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5)))
        .unwrap()
        .margins
        .unwrap();
    for square in [SQUARE, moved] {
        let (width, height) = (f64::from(FRAME.0) / FRAME.2, f64::from(FRAME.1) / FRAME.2);
        assert!(
            m.top * square.edge <= square.y
                && m.left * square.edge <= square.x
                && (1.0 + m.right) * square.edge <= width - square.x
                && (1.0 + m.bottom) * square.edge <= height - square.y,
            "{m:?} round {square:?}"
        );
    }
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
fn a_creature_fitted_to_its_picture_is_seen_from_straight_on_whatever_its_type() {
    // The direction from the point a camera looks at to its eye, of unit
    // length.
    let toward_eye = |view: &View| {
        let d: [f64; 3] = std::array::from_fn(|k| view.eye[k] - view.target[k]);
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        d.map(|v| v / length)
    };
    // The stage camera's direction from yaw 0 and pitch 0, straight on and
    // level, as the picture is drawn; the box it frames moves the eye along
    // that direction only.
    let straight = toward_eye(&View::from(&frame_box(
        [-1.0; 3], [1.0; 3], 0.0, 0.0, 1.0, 1.0,
    )));
    let mut h = staged_harness();
    // A robot and a Wild creature: without a square each is seen from its
    // own type's yaw, the Wild creature's further round than the robot's.
    for key in ["r", "w"] {
        h.stage.set_picture(None).unwrap();
        h.stage.set_view(StageView::Stage { key: key.into() });
        h.until(&format!("{key} alone"), |h| {
            h.last()
                .is_some_and(|f| f.items.len() == 1 && f.items[0].key == key)
        });
        let framed = toward_eye(&h.last().unwrap().view.unwrap());
        assert!(
            framed[0] > 0.1,
            "{key} is framed from its own yaw: {framed:?}"
        );

        h.stage.set_picture(Some(SQUARE)).unwrap();
        h.frame().unwrap();
        let view = h.last().unwrap().view.unwrap();
        assert_ne!(view.shift, [0.0, 0.0], "{key} is fitted to its picture");
        let fitted = toward_eye(&view);
        assert!(
            (0..3).all(|k| (fitted[k] - straight[k]).abs() < 1e-12),
            "{key} is seen along {fitted:?}, not straight on along {straight:?}"
        );
    }
}

/// Over its picture a creature's ground shadow lies where the picture has
/// it, also when the view shrinks the creature toward its feet; without a
/// picture, and in the plaza, it is the creature's own.
#[test]
fn the_ground_shadow_takes_the_pictures_place_while_a_square_is_set() {
    let mut h = staged_harness();
    let robot = model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5));
    let own = robot.ground_shadow;
    assert!(own.is_some(), "a robot's drawing has a shadow");
    assert_eq!(h.item("r").ground_shadow, own, "in the plaza");
    h.stage.set_view(StageView::Stage { key: "r".into() });
    h.until("r alone", |h| {
        h.last()
            .is_some_and(|f| f.items.len() == 1 && f.items[0].key == "r")
    });
    assert_eq!(h.item("r").ground_shadow, own, "without a square");

    let picture = picture_fit(&robot).unwrap().picture;
    let [cx, cy, rx, ry] = picture.shadow.unwrap();
    let [lo, hi] = rest_bounds(&robot);
    let ink = picture.ink_in_square(None);
    let feet = [0.5 * (ink[0] + ink[2]), ink[3]];
    for (square, shrinks) in [(SQUARE, false), (PictureSquare { y: 0.0, ..SQUARE }, true)] {
        h.stage.set_picture(Some(square)).unwrap();
        h.frame().unwrap();
        let view = h.last().unwrap().view.unwrap();
        let (in_px, picture_px) = in_pixels(square, FRAME.2);
        let (width, height) = (f64::from(FRAME.0), f64::from(FRAME.1));
        let fit = picture_fit(&robot).unwrap();
        let scale = fit
            .fit_within(width, height, in_px, picture_px)
            .unwrap()
            .scale();
        assert_eq!(scale < 1.0, shrinks, "scale {scale}");
        // Where the picture has the point `p` of its canvas, in pixels.
        let there = |p: [f64; 2]| -> [f64; 2] {
            let at = [in_px.x, in_px.y];
            [0, 1].map(|k| {
                let share = feet[k] + (p[k] / picture.canvas - feet[k]) * scale;
                at[k] + share * in_px.edge
            })
        };
        let placed = h.item("r").ground_shadow.unwrap();
        let depth = 0.5 * (lo[2] + hi[2]);
        for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            let p = [
                placed.centre[0] + dx * placed.radii[0],
                placed.centre[1] - dy * placed.radii[1],
                depth,
            ];
            let got = view.to_screen(p, FRAME.0, FRAME.1).unwrap();
            let want = there([cx + dx * rx, cy + dy * ry]);
            assert!(
                (got[0] - want[0]).abs() < 1e-6 && (got[1] - want[1]).abs() < 1e-6,
                "{square:?}: {got:?} against {want:?}"
            );
        }
    }

    h.stage.set_picture(None).unwrap();
    h.frame().unwrap();
    assert_eq!(h.item("r").ground_shadow, own, "with the square cleared");
}

#[test]
fn the_plaza_ignores_the_square() {
    let mut h = staged_harness();
    let plaza = h.last().unwrap().view.unwrap();
    h.stage.set_picture(Some(SQUARE)).unwrap();
    h.frame().unwrap();
    assert_eq!(h.last().unwrap().view.unwrap(), plaza);
    let own = model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5)).ground_shadow;
    assert_eq!(h.item("r").ground_shadow, own);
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

/// The corpus genomes of `vectors/wild/` the shrink is checked on, built as
/// small robots.
const CORPUS: [&str; 3] = ["wild-port-0000", "wild-port-0005", "wild-port-0021"];

/// The seeds ([`genome`]) whose small robots, over seeds 0 to 1,999, reach
/// furthest above, beside (1546 both left and right) and below their
/// picture's square.
const WORST: [u32; 3] = [1001, 1546, 504];

/// Fixed margins a host may size its view by before the first frame, top,
/// left, right and bottom, as shares of the square's edge.
const PHONE: [f64; 4] = [0.40, 0.31, 0.31, 0.20];

/// The square's edge the shrink is checked at, in pixels at a scale of 1.
const EDGE: f64 = 288.0;

/// A small robot the shrink is checked on, with what the checks project.
struct Case {
    name: String,
    fit: PictureFit,
    /// Every vertex of its neutral rest pose.
    rest: Vec<[f64; 3]>,
    /// The corners of its reach box with its border, and of the box its
    /// ground shadow may cover ([`drawn_reach`]).
    reach: Vec<[f64; 3]>,
}

/// The robots of [`CORPUS`] and [`WORST`], fitted once for every test.
fn cases() -> &'static [Case] {
    static CASES: std::sync::OnceLock<Vec<Case>> = std::sync::OnceLock::new();
    CASES.get_or_init(|| {
        let corpus = CORPUS.map(|name| (name.to_owned(), corpus_genome(name)));
        let worst = WORST.map(|seed| (format!("seed {seed}"), genome(seed)));
        let named: Vec<(String, Vec<u8>)> = corpus.into_iter().chain(worst).collect();
        std::thread::scope(|scope| {
            let jobs: Vec<_> = named
                .iter()
                .map(|(name, genome)| {
                    scope.spawn(move || {
                        let robot = model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, genome);
                        Case {
                            name: name.clone(),
                            fit: picture_fit(&robot).expect("a robot has a picture"),
                            rest: rest_points(&robot),
                            reach: drawn_reach(&robot),
                        }
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().expect("the robot is fitted"))
                .collect()
        })
    })
}

/// The corpus genome of `vectors/wild/` named `name`.
fn corpus_genome(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vectors/wild")
        .join(format!("{name}.hex"));
    let text = std::fs::read_to_string(path).expect("the corpus genome reads");
    let text = text.trim();
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
        .collect()
}

/// The box round `points` projected through `view` into a frame `width` by
/// `height` pixels, from its top-left corner: left, top, right, bottom.
fn projected(view: &View, points: &[[f64; 3]], width: u32, height: u32) -> [f64; 4] {
    let projector = view.projector();
    let (w, h) = (f64::from(width), f64::from(height));
    points.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            let [x, y, _] = projector.project(*p).expect("in front of the camera");
            let (x, y) = ((x + 1.0) * 0.5 * w, (1.0 - y) * 0.5 * h);
            [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
        },
    )
}

/// The square `picture_view` fits to, in pixels, for `square` in points at
/// `scale` pixels a point, and the picture's size in pixels.
fn in_pixels(square: PictureSquare, scale: f64) -> (Square, Option<u32>) {
    let edge = square.edge * scale;
    let square = Square {
        x: square.x * scale,
        y: square.y * scale,
        edge,
    };
    (square, Some(edge.round() as u32))
}

#[test]
fn a_view_that_holds_the_margins_keeps_the_fit_bit_for_bit() {
    for case in cases() {
        let fit = &case.fit;
        let m = fit.margins.expect("the robot's margins are worked out");
        // Exactly the square grown by the margins, in unrounded frame
        // units, the square at its own place in it.
        let (width, height) = (
            (1.0 + m.left + m.right) * EDGE,
            (1.0 + m.top + m.bottom) * EDGE,
        );
        let square = Square {
            x: m.left * EDGE,
            y: m.top * EDGE,
            edge: EDGE,
        };
        let unshrunk = fit.fit(width, height, square, Some(288)).unwrap();
        let within = fit.fit_within(width, height, square, Some(288)).unwrap();
        assert_eq!(within, unshrunk, "{}", case.name);
        assert_eq!(within.scale(), 1.0, "{}", case.name);

        // The same in whole device pixels at three scales, and in a view
        // half as large again, the square with the margins' room round it.
        for (scale, edge) in [(1.0, 288.0), (2.0, 120.0), (3.0, 97.0)] {
            for k in [1.0, 1.5] {
                let px = edge * scale;
                let grown = [(1.0 + m.left + m.right) * px, (1.0 + m.top + m.bottom) * px];
                let (width, height) = ((k * grown[0]).ceil(), (k * grown[1]).ceil());
                let square = PictureSquare {
                    x: (m.left * px + 0.5 * (width - grown[0])) / scale,
                    y: (m.top * px + 0.5 * (height - grown[1])) / scale,
                    edge,
                };
                let (in_px, picture_px) = in_pixels(square, scale);
                let unshrunk = fit.fit(width, height, in_px, picture_px).unwrap();
                assert_eq!(
                    picture_view(fit, width as u32, height as u32, scale, square),
                    Some(View::from(&unshrunk.camera())),
                    "{} in {width}x{height} at scale {scale}",
                    case.name
                );
            }
        }
    }
}

#[test]
fn a_view_with_less_room_than_the_margins_shrinks_the_creature_into_it() {
    const SIDES: [&str; 4] = ["top", "left", "right", "bottom"];
    let mut shrinks = Vec::new();
    for case in cases() {
        let fit = &case.fit;
        let m = fit.margins.expect("the robot's margins are worked out");
        let needed = [m.top, m.left, m.right, m.bottom];
        // The room the view leaves on each side, top, left, right and
        // bottom, as shares of the edge: half the margin on one side and
        // a little more than the margin on the others, half on every side,
        // and none above or below (a view exactly as tall as the square),
        // each short of what the robot reaches in that view; then the fixed
        // margins, which may hold it as fitted.
        let mut rooms: Vec<(String, [f64; 4], bool)> = (0..4)
            .filter(|side| needed[*side] > 0.02)
            .map(|side| {
                let room = std::array::from_fn(|k| {
                    if k == side {
                        0.5 * needed[k]
                    } else {
                        needed[k] + 0.05
                    }
                });
                (format!("half the {} margin", SIDES[side]), room, true)
            })
            .collect();
        rooms.push(("half every margin".into(), needed.map(|v| 0.5 * v), true));
        rooms.push((
            "a view as tall as the square".into(),
            [0.0, needed[1] + 0.05, needed[2] + 0.05, 0.0],
            true,
        ));
        rooms.push(("the fixed margins".into(), PHONE, false));
        for (what, room, short) in rooms {
            let width = ((1.0 + room[1] + room[2]) * EDGE).ceil();
            let height = ((1.0 + room[0] + room[3]) * EDGE).ceil();
            let (w, h) = (width as u32, height as u32);
            let square = PictureSquare {
                x: room[1] * EDGE,
                y: room[0] * EDGE,
                edge: EDGE,
            };
            let (in_px, picture_px) = in_pixels(square, 1.0);
            let fitted = fit.fit_within(width, height, in_px, picture_px).unwrap();
            let view = picture_view(fit, w, h, 1.0, square).expect("the robot fits");
            assert_eq!(view, View::from(&fitted.camera()));
            let scale = fitted.scale();
            let at = format!("{} in {w}x{h} with {what}", case.name);
            let unshrunk = View::from(&fit.fit(width, height, in_px, picture_px).unwrap().camera());
            if short {
                assert!(scale < 1.0, "{at}: scale {scale}");
            } else if needed.iter().zip(&room).all(|(need, room)| need <= room) {
                assert_eq!(view, unshrunk, "{at}");
            }
            assert_eq!(scale == 1.0, view == unshrunk, "{at}: scale {scale}");

            // Every corner of the reach box and of the shadow's box lies in
            // the view, and when shrunk, one reaches its edge: the least
            // shrink that holds them.
            let slack = 1e-6 * EDGE;
            let [l, t, r, b] = projected(&view, &case.reach, w, h);
            assert!(
                l >= -slack && t >= -slack && r <= width + slack && b <= height + slack,
                "{at}: the reach spans {:?}",
                [l, t, r, b]
            );
            if scale < 1.0 {
                let gap = l.min(t).min(width - r).min(height - b);
                assert!(gap < slack, "{at}: the reach stops {gap} px short");
            }

            // The rest pose stands on the picture's ground line, centred on
            // its ink box, `scale` of the ink box's height.
            let ink = fit.picture.ink_in_square(picture_px);
            let [l, t, r, b] = projected(&view, &case.rest, w, h);
            let want_bottom = square.y + ink[3] * EDGE;
            let want_centre = square.x + 0.5 * (ink[0] + ink[2]) * EDGE;
            let want_height = scale * (ink[3] - ink[1]) * EDGE;
            assert!((b - want_bottom).abs() < slack, "{at}: bottom {b}");
            assert!(
                (0.5 * (l + r) - want_centre).abs() < slack,
                "{at}: centre {}",
                0.5 * (l + r)
            );
            assert!(
                ((b - t) - want_height).abs() < slack,
                "{at}: height {} for {want_height}",
                b - t
            );
            shrinks.push((scale, at));
        }
    }
    shrinks.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (scale, at) in &shrinks {
        eprintln!("{at}: scale {scale:.4}");
    }
}

#[test]
fn a_square_at_the_views_edge_shrinks_the_creature_and_its_anchors_and_taps_follow() {
    let mut h = staged_harness();
    h.stage.set_view(StageView::Stage { key: "r".into() });
    h.until("r alone", |h| {
        h.last()
            .is_some_and(|f| f.items.len() == 1 && f.items[0].key == "r")
    });
    // Against the view's top edge, the square leaves no room for what the
    // robot reaches above it.
    let square = PictureSquare { y: 0.0, ..SQUARE };
    let robot = model(SMALL_ROBOTS, SMALL_ROBOTS_VERSION, &genome(5));
    let fit = picture_fit(&robot).unwrap();
    assert!(fit.margins.unwrap().top > 0.0);
    h.stage.set_picture(Some(square)).unwrap();
    h.frame().unwrap();
    let frame = h.last().unwrap();
    let view = frame.view.unwrap();
    assert_eq!(view, fitted(square));
    let (in_px, picture_px) = in_pixels(square, FRAME.2);
    let (width, height) = (f64::from(FRAME.0), f64::from(FRAME.1));
    let unshrunk = View::from(&fit.fit(width, height, in_px, picture_px).unwrap().camera());
    let [_, t, ..] = projected(&unshrunk, &drawn_reach(&robot), FRAME.0, FRAME.1);
    assert!(t < 0.0, "unshrunk, the robot reaches out of the view");
    let [l, t, r, b] = projected(&view, &drawn_reach(&robot), FRAME.0, FRAME.1);
    let slack = 1e-6;
    assert!(l >= -slack && t >= -slack && r <= width + slack && b <= height + slack);

    // The anchors are the frame's pose through the shrunk camera, in
    // points, and the head's top lies lower than the unshrunk camera puts
    // it.
    let item = &frame.items[0];
    let anchors = h.stage.anchors();
    assert_eq!(anchors.len(), avatar_3d_stage::ANCHOR_NAMES.len());
    for anchor in &anchors {
        let p = avatar_3d_wgpu::frame::anchor(&robot, &item.pose, anchor.name).unwrap();
        let p = [0, 1, 2].map(|k| p[k] + item.offset[k]);
        let [x, y] = view.to_screen(p, FRAME.0, FRAME.1).unwrap();
        assert!(
            (anchor.x - x / FRAME.2).abs() < 1e-9 && (anchor.y - y / FRAME.2).abs() < 1e-9,
            "{anchor:?} against {:?}",
            [x / FRAME.2, y / FRAME.2]
        );
        assert!(anchor.visible, "{anchor:?}");
        if anchor.name == "headTop" {
            let [_, unshrunk_y] = unshrunk.to_screen(p, FRAME.0, FRAME.1).unwrap();
            assert!(y > unshrunk_y + 1.0, "{y} against {unshrunk_y}");
        }
    }

    // A tap at the middle of the shrunk rest pose hits the robot.
    let [l, t, r, b] = projected(&view, &rest_points(&robot), FRAME.0, FRAME.1);
    let middle = (0.5 * (l + r) / FRAME.2, 0.5 * (t + b) / FRAME.2);
    assert_eq!(h.stage.hit(middle.0, middle.1).as_deref(), Some("r"));
}
