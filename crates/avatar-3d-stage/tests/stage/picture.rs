//! The stage camera fitted to a creature's own 2D picture, and the margins
//! round the picture its reach needs, for every type and version the
//! stage draws: the corpus genomes of `vectors/wild/` and 16 random
//! genomes each, at three square sizes, in views from the square grown by
//! the margins up to ten times its width and its height, with the square at
//! the centre, each corner and the middle of each edge. Every projection
//! is the renderer's own (`View::projector`); the ink box is checked
//! against the picture `avatar::render_image` draws.
//!
//! The reach box holds every vertex of every pose it samples
//! (`Model::reach`), and a perspective projection keeps a box's points
//! within the outline of its projected corners, so the corners inside the
//! grown square put every sampled vertex inside it. For a few creatures of
//! each type and version the sampled vertices themselves are posed and
//! checked too, and give how much the reported margins exceed what those
//! vertices need.

use avatar::{render_image, Alpha, GroundShadow, ImageOptions};
use avatar_3d::model::camera::{posed, reach_poses};
use avatar_3d::model::fit::{rest_points, Margins};
use avatar_3d::model::Model;
use avatar_3d_stage::{
    picture_fit, picture_view, PictureSquare, View, KNITTED_TOYS, PIXEL_CRITTERS, SMALL_ROBOTS,
    SPROUTS, WILD, WILD_PLUS,
};
use avatar_small_robots::Mood;

use crate::support::{fresh, genome};

/// The square edges checked, in view pixels at a scale of 1.
const EDGES: [u32; 3] = [96, 288, 864];

/// The view widths and heights checked, as multiples of the square grown
/// by the margins: the smallest, sizes the margins do not sample
/// themselves, the largest height they sample and a view beyond it, toward
/// the far limit they also hold for.
const SIZES: [f64; 5] = [1.0, 1.6, 2.7, 4.0, 10.0];

/// The genomes, by their place in [`genomes`], whose every sampled vertex
/// is posed and checked: a corpus genome, its flipped twin and a random
/// one.
const POSED: [usize; 3] = [0, 13, 25];

/// Where the square sits in the room the view leaves round the grown
/// square, across and down: at either end and in the middle.
const PLACES: [f64; 3] = [0.0, 0.5, 1.0];

/// The fit's largest error in view pixels on a 288-pixel square, scaled
/// with the square.
const FIT_TOLERANCE_AT_288: f64 = 1.0;

/// The random genomes' seeds.
const RANDOM: std::ops::Range<u32> = 7_000..7_016;

/// The corpus genomes of `vectors/wild/`, by file name, then the random
/// genomes.
fn genomes() -> Vec<(String, Vec<u8>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("the corpus directory reads")
        .map(|e| e.expect("a corpus entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "hex"))
        .collect();
    files.sort();
    let mut out: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(p).expect("a corpus genome reads");
            let text = text.trim();
            let bytes = (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&text[i..i + 2], 16).expect("hex"))
                .collect();
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            (name, bytes)
        })
        .collect();
    assert_eq!(out.len(), 25, "the corpus has 25 genomes");
    out.extend(RANDOM.map(|seed| (format!("random-{seed}"), genome(seed))));
    out
}

/// The corners of the convex hull of `points`' (a, b) pairs, by Andrew's
/// monotone chain, each with the index of its point.
fn hull_indices(points: &[[f64; 2]]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&i, &j| {
        let (a, b) = (points[i], points[j]);
        a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1]))
    });
    order.dedup_by(|i, j| points[*i] == points[*j]);
    if order.len() < 3 {
        return order;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut out: Vec<usize> = Vec::new();
    for pass in [false, true] {
        let start = out.len();
        let ordered: Vec<usize> = if pass {
            order.iter().rev().copied().collect()
        } else {
            order.clone()
        };
        for i in ordered {
            while out.len() >= start + 2 {
                let (o, a) = (points[out[out.len() - 2]], points[out[out.len() - 1]]);
                if cross(o, a, points[i]) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(i);
        }
        out.pop();
    }
    out
}

/// Of `points`, those that can be the leftmost, rightmost, highest or
/// lowest of their projection through any camera looking along `view`'s
/// directions: the corners of the convex hulls of their (right, forward)
/// and (up, forward) coordinates. A projection's extreme across or up is
/// a linear-fractional function of those coordinates, so it lies at a
/// corner.
fn reduce(points: &[[f64; 3]], view: &View) -> Vec<[f64; 3]> {
    let [r, u, f] = view.basis();
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let across: Vec<[f64; 2]> = points.iter().map(|p| [dot(*p, r), dot(*p, f)]).collect();
    let upward: Vec<[f64; 2]> = points.iter().map(|p| [dot(*p, u), dot(*p, f)]).collect();
    let mut keep: Vec<usize> = hull_indices(&across);
    keep.extend(hull_indices(&upward));
    keep.sort_unstable();
    keep.dedup();
    keep.into_iter().map(|i| points[i]).collect()
}

/// The box round `points` projected through `view` into a frame `width` by
/// `height`, in pixels from the top-left: left, top, right, bottom.
fn projected(view: &View, points: &[[f64; 3]], width: u32, height: u32) -> [f64; 4] {
    let projector = view.projector();
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in points {
        let [x, y, _] = projector.project(*p).expect("in front of the camera");
        let (x, y) = (
            (x + 1.0) * 0.5 * f64::from(width),
            (1.0 - y) * 0.5 * f64::from(height),
        );
        out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
    }
    out
}

/// Every vertex the reach box holds: the rest vertices and each vertex in
/// every pose the reach box samples.
fn sampled_vertices(model: &Model, view: &View) -> Vec<[f64; 3]> {
    let mut points: Vec<[f64; 3]> = model
        .parts
        .iter()
        .flat_map(|p| p.mesh.positions.iter().copied())
        .collect();
    reach_poses(model, |pose| {
        for part in &model.parts {
            for i in 0..part.mesh.positions.len() {
                points.push(posed(model, part, i, pose));
            }
        }
        // Kept small as it grows: only the hulls' corners can be extremes.
        if points.len() > 200_000 {
            points = reduce(&points, view);
        }
    });
    reduce(&points, view)
}

/// The margins `points` need in the view that is a 288-pixel square grown
/// by them, the square at its own place: grown from none until the
/// projection of `points` in the view they make needs no more.
fn self_consistent(fit: &avatar_3d::model::fit::PictureFit, points: &[[f64; 3]]) -> Margins {
    let edge = 288.0;
    let mut m = Margins::default();
    for _ in 0..64 {
        let width = ((1.0 + m.left + m.right) * edge).ceil();
        let height = ((1.0 + m.top + m.bottom) * edge).ceil();
        let square = PictureSquare {
            x: m.left * edge,
            y: m.top * edge,
            edge,
        };
        let view = picture_view(fit, width as u32, height as u32, 1.0, square).expect("fits");
        let [l, t, r, b] = projected(&view, points, width as u32, height as u32);
        let next = Margins {
            top: ((square.y - t) / edge).max(0.0),
            left: ((square.x - l) / edge).max(0.0),
            right: ((r - square.x - edge) / edge).max(0.0),
            bottom: ((b - square.y - edge) / edge).max(0.0),
        };
        let moved = (next.top - m.top).abs()
            + (next.left - m.left).abs()
            + (next.right - m.right).abs()
            + (next.bottom - m.bottom).abs();
        m = next;
        if moved < 1e-9 {
            break;
        }
    }
    m
}

/// What one type and version showed over its genomes.
#[derive(Default)]
struct Findings {
    /// The fit's largest error, in pixels of a 288-pixel square.
    fit_error: f64,
    /// Each creature's margins, top, left, right, bottom.
    margins: Vec<[f64; 4]>,
    /// Each posed creature's margins less the exact self-consistent
    /// margins of its sampled vertices.
    excess: Vec<[f64; 4]>,
    /// Each posed creature's self-consistent margins of its reach box's
    /// corners less those of its sampled vertices.
    corner_excess: Vec<[f64; 4]>,
    /// The largest distance from an edge of the ink box to the same edge
    /// of the drawn picture's alpha box, in pixels at 288.
    ink_to_pixels: f64,
}

fn sides(m: Margins) -> [f64; 4] {
    [m.top, m.left, m.right, m.bottom]
}

/// The median and the largest of each side.
fn spread(rows: &[[f64; 4]]) -> [(f64, f64); 4] {
    std::array::from_fn(|k| {
        let mut v: Vec<f64> = rows.iter().map(|r| r[k]).collect();
        v.sort_by(f64::total_cmp);
        (v[v.len() / 2], v[v.len() - 1])
    })
}

/// The alpha box of the drawn picture at `size` pixels, its ground shadow
/// left out: left, top, right, bottom, each the pixel edge.
fn alpha_box(genome: &[u8], avatar_type: &str, version: u32, size: u32) -> [f64; 4] {
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Straight,
    };
    let image = render_image(genome, avatar_type, version, Mood::Neutral, size, &options)
        .expect("the picture draws");
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for y in 0..size {
        for x in 0..size {
            if image.pixels[((y * size + x) * 4 + 3) as usize] > 0 {
                let (x, y) = (f64::from(x), f64::from(y));
                out = [
                    out[0].min(x),
                    out[1].min(y),
                    out[2].max(x + 1.0),
                    out[3].max(y + 1.0),
                ];
            }
        }
    }
    out
}

fn check(avatar_type: &str, version: u32) -> Findings {
    let mut findings = Findings::default();
    for (index, (name, genome)) in genomes().into_iter().enumerate() {
        let model = fresh(avatar_type, version, &genome);
        let fit = picture_fit(&model).expect("every type the stage draws has a picture");
        let margins = fit.margins.expect("the creature is fitted in every view");
        let m = sides(margins);
        assert!(
            m.iter().all(|v| v.is_finite() && *v >= 0.0),
            "{name}: {margins:?}"
        );

        // The ink box against the picture drawn at 288 pixels.
        let ink = fit.picture.ink_in_square(Some(288)).map(|v| v * 288.0);
        let alpha = alpha_box(&genome, avatar_type, version, 288);
        for k in 0..4 {
            findings.ink_to_pixels = findings.ink_to_pixels.max((ink[k] - alpha[k]).abs());
        }

        // One view gives the camera's directions, which every fitted view
        // shares, so the vertices are reduced once.
        let probe = picture_view(
            &fit,
            288,
            288,
            1.0,
            PictureSquare {
                x: 0.0,
                y: 0.0,
                edge: 288.0,
            },
        )
        .expect("fits");
        let rest = reduce(&rest_points(&model), &probe);
        let box_ = model.reach();
        let corners: Vec<[f64; 3]> = (0..8)
            .map(|i| {
                [0, 1, 2].map(|k| {
                    if i >> k & 1 == 0 {
                        box_.lo[k]
                    } else {
                        box_.hi[k]
                    }
                })
            })
            .collect();
        let posed = POSED
            .contains(&index)
            .then(|| sampled_vertices(&model, &probe));

        for edge in EDGES {
            let e = f64::from(edge);
            let ink = fit.picture.ink_in_square(Some(edge));
            let tolerance = FIT_TOLERANCE_AT_288 * e / 288.0;
            let grown = [(1.0 + m[1] + m[2]) * e, (1.0 + m[0] + m[3]) * e];
            for kw in SIZES {
                for kh in SIZES {
                    let (width, height) = ((kw * grown[0]).ceil(), (kh * grown[1]).ceil());
                    for fx in PLACES {
                        for fy in PLACES {
                            let square = PictureSquare {
                                x: m[1] * e + fx * (width - grown[0]),
                                y: m[0] * e + fy * (height - grown[1]),
                                edge: e,
                            };
                            let (w, h) = (width as u32, height as u32);
                            let view = picture_view(&fit, w, h, 1.0, square)
                                .unwrap_or_else(|| panic!("{name} fits in {w}x{h}"));
                            let [l, t, r, b] = projected(&view, &rest, w, h);
                            let want_height = (ink[3] - ink[1]) * e;
                            let want_bottom = square.y + ink[3] * e;
                            let want_centre = square.x + 0.5 * (ink[0] + ink[2]) * e;
                            let error = ((b - t) - want_height)
                                .abs()
                                .max((b - want_bottom).abs())
                                .max((0.5 * (l + r) - want_centre).abs());
                            assert!(
                                error <= tolerance,
                                "{name} at edge {edge} in {w}x{h}, square {square:?}: \
                                 the rest pose is {error} px off its picture"
                            );
                            findings.fit_error = findings.fit_error.max(error * 288.0 / e);
                            let held = std::iter::once(&corners).chain(posed.as_ref());
                            for (what, points) in ["reach box", "sampled vertices"].iter().zip(held)
                            {
                                let [l, t, r, b] = projected(&view, points, w, h);
                                let slack = 1e-6 * e;
                                assert!(
                                    l >= square.x - m[1] * e - slack
                                        && t >= square.y - m[0] * e - slack
                                        && r <= square.x + (1.0 + m[2]) * e + slack
                                        && b <= square.y + (1.0 + m[3]) * e + slack,
                                    "{name} at edge {edge} in {w}x{h}, square {square:?}: \
                                     the {what} spans {:?} beyond margins {margins:?}",
                                    [
                                        (square.x - l) / e,
                                        (square.y - t) / e,
                                        (r - square.x) / e - 1.0,
                                        (b - square.y) / e - 1.0,
                                    ]
                                );
                            }
                        }
                    }
                }
            }
        }

        findings.margins.push(m);
        if let Some(posed) = &posed {
            let exact = sides(self_consistent(&fit, posed));
            let boxed = sides(self_consistent(&fit, &corners));
            findings
                .excess
                .push(std::array::from_fn(|k| m[k] - exact[k]));
            findings
                .corner_excess
                .push(std::array::from_fn(|k| boxed[k] - exact[k]));
        }
    }
    let [mt, ml, mr, mb] = spread(&findings.margins);
    let [et, el, er, eb] = spread(&findings.excess);
    let [ct, cl, cr, cb] = spread(&findings.corner_excess);
    eprintln!(
        "{avatar_type} v{version}: fit error {:.4} px at 288; ink to pixels {:.2} px at 288; \
         margins median/max top {:.3}/{:.3} left {:.3}/{:.3} right {:.3}/{:.3} bottom {:.3}/{:.3}; \
         excess over exact median/max top {:.3}/{:.3} left {:.3}/{:.3} right {:.3}/{:.3} bottom {:.3}/{:.3}; \
         of it the reach box's corners top {:.3}/{:.3} left {:.3}/{:.3} right {:.3}/{:.3} bottom {:.3}/{:.3}",
        findings.fit_error,
        findings.ink_to_pixels,
        mt.0, mt.1, ml.0, ml.1, mr.0, mr.1, mb.0, mb.1,
        et.0, et.1, el.0, el.1, er.0, er.1, eb.0, eb.1,
        ct.0, ct.1, cl.0, cl.1, cr.0, cr.1, cb.0, cb.1,
    );
    findings
}

/// The picture box against the drawn picture: within two pixels at 288 on
/// every side, for antialiasing and the stroke's joins.
const INK_TO_PIXELS: f64 = 2.0;

fn holds(avatar_type: &str, version: u32) {
    let findings = check(avatar_type, version);
    assert!(
        findings.ink_to_pixels <= INK_TO_PIXELS,
        "{avatar_type} v{version}: the ink box is {} px off the drawn picture",
        findings.ink_to_pixels
    );
}

#[test]
fn small_robots_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(SMALL_ROBOTS, 1);
}

#[test]
fn small_robots_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(SMALL_ROBOTS, 2);
}

#[test]
fn wild_v3_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(WILD, 3);
}

#[test]
fn wild_v4_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(WILD, 4);
}

#[test]
fn wild_plus_v1_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(WILD_PLUS, 1);
}

#[test]
fn wild_plus_v2_creatures_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(WILD_PLUS, 2);
}

#[test]
fn pixel_critters_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(PIXEL_CRITTERS, 1);
}

#[test]
fn pixel_critters_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(PIXEL_CRITTERS, 2);
}

#[test]
fn sprouts_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(SPROUTS, 1);
}

#[test]
fn sprouts_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(SPROUTS, 2);
}

#[test]
fn knitted_toys_v1_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(KNITTED_TOYS, 1);
}

#[test]
fn knitted_toys_v2_are_fitted_to_their_picture_and_their_margins_hold() {
    holds(KNITTED_TOYS, 2);
}
