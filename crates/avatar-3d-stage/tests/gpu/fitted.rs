//! A creature fitted to its 2D picture, drawn on the GPU: the frame's
//! alpha box is the box of its rest pose's silhouette as the fitted camera
//! projects it, and, for every type the stage draws, settled in a phone's
//! square, it takes the top, bottom and horizontal centre of its picture's
//! ink box.

use std::path::PathBuf;

use avatar_3d::model::fit::rest_points;
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::Rest;
use avatar_3d::robot::{build_at, Version};
use avatar_3d_stage::{
    picture_fit, picture_view, Alpha, Background, BuildMode, CreatureSpec, Event, Image,
    PictureSquare, Stage, StageOptions, StageView, WgpuRenderer, KNITTED_TOYS, PIXEL_CRITTERS,
    SMALL_ROBOTS, SPROUTS, WILD, WILD_PLUS,
};
use avatar_3d_wgpu::frame::{border_reach, rest_bounds};
use avatar_small_robots::{Mood, GENOME_LEN};

use crate::frames::root;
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
    let drawn_box = within(drawn_box, border_beyond(&model, &view, width, height));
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

/// How far the borders round `model`'s parts at rest reach past its
/// silhouette, left, top, right and bottom, in pixels right and down, as
/// the camera `view` shows it in a frame `width` by `height` pixels. A part
/// the drawing strokes no line round, such as a whisker, has none.
fn border_beyond(model: &Model, view: &avatar_3d_stage::View, width: u32, height: u32) -> [f64; 4] {
    let [lo, hi] = rest_bounds(model);
    let middle = [0, 1, 2].map(|k| 0.5 * (lo[k] + hi[k]));
    let line = model.border.map_or(0.0, |border| {
        border_reach(border, middle, view, height) * f64::from(height)
            / (2.0 * view.projector().tan_half_fov())
    });
    let mut points = rest_points(model).into_iter();
    let nothing = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let (mut bare, mut bordered) = (nothing, nothing);
    let hold =
        |b: [f64; 4], [l, t, r, d]: [f64; 4]| [b[0].min(l), b[1].min(t), b[2].max(r), b[3].max(d)];
    for part in &model.parts {
        let own: Vec<[f64; 3]> = points.by_ref().take(part.mesh.positions.len()).collect();
        let [l, t, r, d] = screen_box(view, &own, width, height);
        let line = if model.materials[part.material].ink.is_some() {
            line
        } else {
            0.0
        };
        bare = hold(bare, [l, t, r, d]);
        bordered = hold(bordered, [l - line, t - line, r + line, d + line]);
    }
    std::array::from_fn(|k| bordered[k] - bare[k])
}

/// The box `drawn` less what the borders add to it.
fn within(drawn: [f64; 4], beyond: [f64; 4]) -> [f64; 4] {
    std::array::from_fn(|k| drawn[k] - beyond[k])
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

/// Every type and version the stage draws in 3D.
const EVERY_TYPE: [(&str, u32); 12] = [
    (SMALL_ROBOTS, 1),
    (SMALL_ROBOTS, 2),
    (WILD, 3),
    (WILD, 4),
    (WILD_PLUS, 1),
    (WILD_PLUS, 2),
    (PIXEL_CRITTERS, 1),
    (PIXEL_CRITTERS, 2),
    (SPROUTS, 1),
    (SPROUTS, 2),
    (KNITTED_TOYS, 1),
    (KNITTED_TOYS, 2),
];

/// The genomes drawn as each type, by their file names in `vectors/wild/`
/// less `.hex`: rows of every type's corpus.
const CORPUS: [&str; 2] = ["wild-port-0005", "wild-port-0031"];

/// Device pixels per point, as on a phone.
const PHONE_SCALE: f64 = 3.0;

/// Where a phone shows a creature's picture, in points: a square 96
/// points across, with an edge's room on either side of it and one and a
/// half edges' above and below, more than any creature's margins.
const PHONE_SQUARE: PictureSquare = PictureSquare {
    x: 96.0,
    y: 144.0,
    edge: 96.0,
};

/// The view round [`PHONE_SQUARE`], in points.
const PHONE_VIEW: [f64; 2] = [288.0, 384.0];

/// The host's time between frames while a creature settles: six frames at
/// 60 Hz, under the stage's cap on one frame's step.
const SETTLE_STEP: f64 = 6.0 * TICK;

/// How far each edge of the drawn alpha box may lie from the ink box
/// mapped into the square, in pixels: [`TOLERANCE_PX`] for the drawn box
/// against the projected silhouette, and a pixel at 288 for the fit
/// itself, which places the silhouette's height and bottom on the ink
/// box's within a pixel.
const INK_TOLERANCE_PX: f64 = TOLERANCE_PX + 1.0;

/// A stored genome of `vectors/wild/`, by its file name less `.hex`.
fn corpus_genome(name: &str) -> Vec<u8> {
    let path = root().join(format!("vectors/wild/{name}.hex"));
    let hex = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let hex = hex.trim();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digits"))
        .collect();
    assert_eq!(bytes.len(), GENOME_LEN, "{name}: a stored genome's length");
    bytes
}

/// The untextured creature `genome` builds as `avatar_type` at
/// `version`, whose geometry and picture are those the stage draws.
fn untextured(avatar_type: &str, version: u32, genome: &[u8]) -> Model {
    let genome: &[u8; GENOME_LEN] = genome.try_into().expect("a full genome");
    let options = BuildOptions::untextured();
    let first = version == 1;
    match avatar_type {
        SMALL_ROBOTS => build_at(
            genome,
            if first { Version::V1 } else { Version::V2 },
            options,
        ),
        WILD => {
            use avatar_svg::wild::Generation;
            let generation = if version == 3 {
                Generation::V3
            } else {
                Generation::V4
            };
            avatar_3d::wild::build_with(genome, generation, options).expect("the Wild creature")
        }
        WILD_PLUS => {
            use avatar_wild_plus::Version;
            let version = if first { Version::V1 } else { Version::V2 };
            avatar_3d::wild_plus::build_with(genome, version, options).expect("the Wild++ creature")
        }
        PIXEL_CRITTERS => {
            use avatar_3d::pixel_critters::Version;
            let version = if first { Version::V1 } else { Version::V2 };
            avatar_3d::pixel_critters::build_with(genome, version, options)
        }
        SPROUTS => {
            use avatar_sprouts::Version;
            let version = if first { Version::V1 } else { Version::V2 };
            avatar_3d::sprouts::build_with(genome, version, options).expect("the Sprout")
        }
        KNITTED_TOYS => {
            use avatar_knitted_toys::layout::Version;
            let version = if first { Version::V1 } else { Version::V2 };
            avatar_3d::knitted_toys::build_with(genome, version, options).expect("the Knitted toy")
        }
        other => panic!("the stage draws no {other}"),
    }
}

/// Renders frames `step` seconds apart from `*t` until `key` reports
/// [`Event::Settled`], then returns a frame drawn a second later, which
/// holds the same still pose.
fn until_settled(stage: &Stage<WgpuRenderer>, key: &str, t: &mut f64, step: f64) -> Image {
    for _ in 0..1000 {
        *t += step;
        drawn(stage.render_to_image(*t));
        let settled = stage
            .events()
            .into_iter()
            .any(|e| matches!(e, Event::Settled { key: ref k, .. } if k == key));
        if settled {
            *t += 1.0;
            return drawn(stage.render_to_image(*t));
        }
    }
    panic!("{key} did not settle within 1000 frames");
}

/// One frame of a fitted creature, measured: its drawn alpha box, the ink
/// box mapped into the square and the rest pose's projected silhouette,
/// each left, top, right and bottom in pixels. The drawn box is the
/// creature's own, without the border drawn round it.
struct Measured {
    what: String,
    /// Whether the frame holds the settled pose, rather than the first
    /// frame drawn, whose idle layer is already running.
    settled: bool,
    drawn: [f64; 4],
    ink: [f64; 4],
    silhouette: [f64; 4],
}

impl Measured {
    /// How far each edge of the drawn box lies from the ink box's, left,
    /// top, right and bottom, in pixels: positive to the right and down.
    fn off_ink(&self) -> [f64; 4] {
        std::array::from_fn(|k| self.drawn[k] - self.ink[k])
    }

    /// The same against the projected rest silhouette.
    fn off_silhouette(&self) -> [f64; 4] {
        std::array::from_fn(|k| self.drawn[k] - self.silhouette[k])
    }
}

/// Every type and version, fitted to its picture in a phone's square, is
/// drawn on the picture's ink box once settled: the drawn alpha box takes
/// the ink box's top, bottom and horizontal centre, as a host crossfading
/// from the picture needs, and every edge of it is the projected rest
/// silhouette's. The fit sets only the height, so the width is the 3D
/// body's own, seen straight on as the picture is; how far its left and
/// right edges lie from the ink box's is printed, not checked. Each
/// creature is drawn twice: in the first frame after the square is set,
/// and once it reports `Settled`. Every frame's edges are printed against
/// the ink box and the projected rest silhouette; only the settled frames
/// are checked, as the first frame's idle layer (breathing and sway) moves
/// the top by up to a few pixels, and the fit measures the rest pose
/// without it.
#[test]
#[ignore = "needs a GPU adapter"]
fn every_type_fitted_in_a_phone_square_is_drawn_on_its_pictures_ink_box() {
    let [width, height] = PHONE_VIEW.map(|v| (v * PHONE_SCALE) as u32);
    let edge_px = (PHONE_SQUARE.edge * PHONE_SCALE).round();
    let [square_x, square_y] = [PHONE_SQUARE.x, PHONE_SQUARE.y].map(|v| v * PHONE_SCALE);
    // Set to a folder, the frames are also written there beside their
    // pictures, for a look.
    let images = std::env::var_os("FITTED_IMAGES_DIR").map(PathBuf::from);
    let mut measured = Vec::new();
    for (avatar_type, version) in EVERY_TYPE {
        for name in CORPUS {
            let bytes = corpus_genome(name);
            let model = untextured(avatar_type, version, &bytes);
            let fit = picture_fit(&model).expect("every type the stage draws has a picture");
            let margins = fit.margins.expect("the creature is fitted in every view");
            assert!(
                margins.left <= 1.0
                    && margins.right <= 1.0
                    && margins.top <= 1.5
                    && margins.bottom <= 1.5,
                "{avatar_type} v{version} {name}: margins {margins:?} need more room than the \
                 view leaves, so its fit would be shrunk"
            );
            let view = picture_view(&fit, width, height, PHONE_SCALE, PHONE_SQUARE)
                .expect("the creature fits");
            let silhouette = screen_box(&view, &rest_points(&model), width, height);
            let beyond = border_beyond(&model, &view, width, height);
            let ink = fit.picture.ink_in_square(Some(edge_px as u32));
            let ink = [
                square_x + ink[0] * edge_px,
                square_y + ink[1] * edge_px,
                square_x + ink[2] * edge_px,
                square_y + ink[3] * edge_px,
            ];

            let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
                return;
            };
            let options = StageOptions {
                build: BuildMode::Inline,
                build_threads: 1,
            };
            let stage =
                Stage::new(renderer, width, height, PHONE_SCALE, options).expect("a valid scale");
            stage.set_creatures(&[CreatureSpec {
                key: name.to_owned(),
                genome: bytes.clone(),
                avatar_type: avatar_type.to_owned(),
                avatar_version: version,
            }]);
            stage.set_view(StageView::Stage {
                key: name.to_owned(),
            });
            stage.set_picture(Some(PHONE_SQUARE)).unwrap();
            let mut t = 10.0;
            let at_rest = until_ready(&stage, &[name], &mut t, TICK);
            stage.settle(name, Rest::Awake);
            let settled = until_settled(&stage, name, &mut t, SETTLE_STEP);

            for (moment, image) in [("at rest", &at_rest), ("settled", &settled)] {
                let what = format!("{avatar_type} v{version} {name} {moment}");
                if let Some(dir) = &images {
                    let picture = picture_image(&bytes, avatar_type, version, edge_px as u32);
                    let file = format!(
                        "{}-v{version}-{name}-{}.png",
                        avatar_type.trim_start_matches("creature."),
                        moment.replace(' ', "-")
                    );
                    write_beside(&dir.join(file), &picture, image, [square_x, square_y], ink);
                }
                measured.push(Measured {
                    what,
                    settled: moment == "settled",
                    drawn: within(alpha_box(image), beyond),
                    ink,
                    silhouette,
                });
            }
        }
    }

    eprintln!(
        "drawn box less the ink box, then less the rest silhouette, in pixels \
         (left, top, right, bottom; positive is right and down), and the drawn width \
         against the ink box's, square {edge_px} px:"
    );
    for m in &measured {
        let [il, it, ir, ib] = m.off_ink();
        let [sl, st, sr, sb] = m.off_silhouette();
        let ink_width = m.ink[2] - m.ink[0];
        eprintln!(
            "{:<52} ink height {:6.1}: ink {il:+6.1} {it:+6.1} {ir:+6.1} {ib:+6.1} | \
             silhouette {sl:+6.1} {st:+6.1} {sr:+6.1} {sb:+6.1} | \
             width {:+5.1}% of {ink_width:.1}",
            m.what,
            m.ink[3] - m.ink[1],
            100.0 * (ir - il) / ink_width,
        );
    }
    // The top, the bottom and the middle of the width are the ink box's;
    // the width itself is the 3D body's, so every edge is the silhouette's.
    let off: Vec<&Measured> = measured
        .iter()
        .filter(|m| m.settled)
        .filter(|m| {
            let [left, top, right, bottom] = m.off_ink();
            let centre = 0.5 * (left + right);
            let off_ink = [top, bottom, centre]
                .iter()
                .any(|v| v.abs() > INK_TOLERANCE_PX);
            let off_silhouette = m.off_silhouette().iter().any(|v| v.abs() > TOLERANCE_PX);
            off_ink || off_silhouette
        })
        .collect();
    assert!(
        off.is_empty(),
        "settled off their ink box's top, bottom or centre, or off their silhouette: {:?}",
        off.iter().map(|m| &m.what).collect::<Vec<_>>()
    );
}

/// The picture `render_image` draws for the creature at `size` pixels in
/// the neutral mood, its ground shadow left out, with straight alpha.
fn picture_image(genome: &[u8], avatar_type: &str, version: u32, size: u32) -> Image {
    let options = avatar::ImageOptions {
        ground_shadow: avatar::GroundShadow::Drop,
        alpha: avatar::Alpha::Straight,
    };
    let image = avatar::render_image(genome, avatar_type, version, Mood::Neutral, size, &options)
        .expect("the picture draws");
    Image {
        width: size,
        height: size,
        pixels: image.pixels,
    }
}

/// Writes the picture and the frame round the square at `corner` side by
/// side over white, each with the square grown by a quarter of its edge,
/// and the ink box's top and bottom drawn across both as red lines.
fn write_beside(
    path: &std::path::Path,
    picture: &Image,
    frame: &Image,
    corner: [f64; 2],
    ink: [f64; 4],
) {
    let edge = picture.width;
    let pad = edge / 4;
    let panel = edge + 2 * pad;
    let (out_w, out_h) = (2 * panel, panel);
    let mut out = vec![255_u8; (out_w * out_h * 4) as usize];
    let mut put = |x: u32, y: u32, rgba: &[u8]| {
        let at = ((y * out_w + x) * 4) as usize;
        let a = u32::from(rgba[3]);
        for c in 0..3 {
            let under = u32::from(out[at + c]);
            out[at + c] = ((u32::from(rgba[c]) * a + under * (255 - a)) / 255) as u8;
        }
    };
    for y in 0..edge {
        for x in 0..edge {
            let at = ((y * edge + x) * 4) as usize;
            put(x + pad, y + pad, &picture.pixels[at..at + 4]);
        }
    }
    let [fx, fy] = corner.map(|v| v as i64 - i64::from(pad));
    for y in 0..panel {
        for x in 0..panel {
            let (sx, sy) = (fx + i64::from(x), fy + i64::from(y));
            if sx < 0 || sy < 0 || sx >= i64::from(frame.width) || sy >= i64::from(frame.height) {
                continue;
            }
            let at = ((sy as u32 * frame.width + sx as u32) * 4) as usize;
            put(x + panel, y, &frame.pixels[at..at + 4]);
        }
    }
    for line in [ink[1], ink[3]] {
        let y = (line - corner[1]).round() as i64 + i64::from(pad);
        if (0..i64::from(out_h)).contains(&y) {
            for x in 0..out_w {
                put(x, y as u32, &[255, 0, 0, 160]);
            }
        }
    }
    let file = std::fs::File::create(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), out_w, out_h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("the PNG header");
    writer.write_image_data(&out).expect("the PNG's pixels");
}
