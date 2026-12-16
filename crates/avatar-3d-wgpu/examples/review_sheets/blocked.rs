//! The Blocked review sheets: each type's 3D creatures in the Blocked mood
//! at the version before the one that draws Blocked as worried waiting
//! rather than anger, beside the same creatures at that version, and the
//! later version's seven moods.
//!
//! For each type there are two sheets, each with a TSV of the same name
//! listing every cell's genome, version, view and mood:
//!
//! - `blocked-<type>`: four corpus genomes, one row each, in the Blocked
//!   mood: from the three-quarter view at the earlier and then the later
//!   version, then from the front at the earlier and then the later
//!   version;
//! - `blocked-<type>-moods`: the first of those genomes at the later
//!   version in the seven moods in `MOODS` order, from the three-quarter
//!   view in the first row and from the front in the second.
//!
//! A third sheet, `blocked-sprouts-daisies`, shows Sprout
//! `wild-port-0007` in Blocked at version 3: its 2D picture, the 3D Sprout
//! fitted to that picture facing front, and the two at 50% over each
//! other, each [`BIG`] px square, so its two half-open daisies can be
//! compared by eye.
//!
//! Each type also has two film strips (`blocked-<type>-films` selects
//! them): `blocked-<type>-reaction`, eight frames of the blocked reaction,
//! and `blocked-<type>-loop`, eight frames of one cycle of the blocked
//! loop, for two corpus genomes at the earlier and the later version (see
//! `films`).
//!
//! The types and their versions are small robots 2 and 3, Wild 4 and 5,
//! and Wild++, Pixel critters, Sprouts and Knitted toys 2 and 3. Each
//! genome is a corpus row of the later version, read from
//! `vectors/wild/<id>.hex`. Every frame is posed with the idle layer off at
//! time 0, so a still shows the mood's posture and face exactly, and is
//! seen through the stage camera the creature starts with, turned to the
//! view.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Actor, Reaction, StatusLoop};
use avatar_3d::{knitted_toys, pixel_critters, robot, sprouts, wild, wild_plus};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, Item, Renderer, Scene};
use avatar_small_robots::{mood_name, Mood, GENOME_LEN, MOODS};
use avatar_svg::wild::Generation;

use crate::picture_fit::{blend, fit};
use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The edge of a frame.
const EDGE: u32 = 288;

/// The edge of a frame of the daisies' sheet.
const BIG: u32 = 640;

/// The Sprout whose half-open daisies the daisies' sheet shows.
const DAISIES: &str = "wild-port-0007";

/// The knit detail size a Knitted toy is drawn at, as its other sheets
/// draw it.
const KNIT_DETAIL: u32 = 256;

/// How many corpus genomes each type's Blocked sheet shows.
const GENOMES: usize = 4;

/// The views: name, azimuth and elevation in degrees.
const THREE_QUARTER: (&str, f64, f64) = ("three-quarter", 28.0, 12.0);
const FRONT: (&str, f64, f64) = ("front", 0.0, 4.0);

/// A creature type's sheets: its name in file names, its corpus folder
/// under `vectors/`, its earlier and later version, and its builder.
struct Kind {
    name: &'static str,
    corpus: &'static str,
    versions: [u32; 2],
    build: fn(&[u8; GENOME_LEN], u32) -> Model,
    /// The knit detail size the shader draws at; 0 for a type with no
    /// knit.
    knit_detail_px: f64,
}

fn robot_at(genome: &[u8; GENOME_LEN], version: u32) -> Model {
    let version = robot::Version::of(version).expect("a version the 3D robots draw");
    robot::build_at(genome, version, BuildOptions::default())
}

fn wild_at(genome: &[u8; GENOME_LEN], version: u32) -> Model {
    let generation = match version {
        4 => Generation::V4,
        _ => Generation::V5,
    };
    wild::build_with(genome, generation, BuildOptions::default()).expect("a corpus genome builds")
}

fn wild_plus_at(genome: &[u8; GENOME_LEN], version: u32) -> Model {
    let version = match version {
        2 => avatar_wild_plus::Version::V2,
        _ => avatar_wild_plus::Version::V3,
    };
    wild_plus::build_with(genome, version, BuildOptions::default()).expect("a corpus genome builds")
}

fn pixel_critters_at(genome: &[u8; GENOME_LEN], version: u32) -> Model {
    let version = match version {
        2 => pixel_critters::Version::V2,
        _ => pixel_critters::Version::V3,
    };
    pixel_critters::build_with(genome, version, BuildOptions::default())
}

fn sprouts_at(genome: &[u8; GENOME_LEN], version: u32) -> Model {
    let version = match version {
        2 => avatar_sprouts::Version::V2,
        _ => avatar_sprouts::Version::V3,
    };
    sprouts::build_with(genome, version, BuildOptions::default()).expect("a corpus genome builds")
}

fn knitted_toys_at(genome: &[u8; GENOME_LEN], version: u32) -> Model {
    let version = match version {
        2 => avatar_knitted_toys::layout::Version::V2,
        _ => avatar_knitted_toys::layout::Version::V3,
    };
    knitted_toys::build_detail(genome, version, BuildOptions::default(), KNIT_DETAIL)
        .expect("a corpus genome builds")
}

/// Every type, in the order the stage lists them.
const KINDS: [Kind; 6] = [
    Kind {
        name: "small-robots",
        corpus: "small-robots",
        versions: [2, 3],
        build: robot_at,
        knit_detail_px: 0.0,
    },
    Kind {
        name: "wild",
        corpus: "wild",
        versions: [4, 5],
        build: wild_at,
        knit_detail_px: 0.0,
    },
    Kind {
        name: "wild-plus",
        corpus: "wild-plus",
        versions: [2, 3],
        build: wild_plus_at,
        knit_detail_px: 0.0,
    },
    Kind {
        name: "pixel-critters",
        corpus: "pixel-critters",
        versions: [2, 3],
        build: pixel_critters_at,
        knit_detail_px: 0.0,
    },
    Kind {
        name: "sprouts",
        corpus: "sprouts",
        versions: [2, 3],
        build: sprouts_at,
        knit_detail_px: 0.0,
    },
    Kind {
        name: "knitted-toys",
        corpus: "knitted-toys",
        versions: [2, 3],
        build: knitted_toys_at,
        knit_detail_px: KNIT_DETAIL as f64,
    },
];

/// The repository's `vectors/` directory.
fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

/// The ids of the corpus rows of `corpus` at `version`, in `corpus.tsv`
/// order, each once.
fn corpus_ids(corpus: &str, version: u32) -> Result<Vec<String>, String> {
    let path = vectors().join(corpus).join("corpus.tsv");
    let text = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut ids: Vec<String> = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.get(2).map(|v| v.trim()) == Some(&version.to_string()[..])
            && !ids.iter().any(|id| id == columns[0])
        {
            ids.push(columns[0].to_owned());
        }
    }
    Ok(ids)
}

/// The genome stored as `vectors/wild/<id>.hex`.
fn genome(id: &str) -> Result<Box<[u8; GENOME_LEN]>, String> {
    let path = vectors().join(format!("wild/{id}.hex"));
    let hex = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let hex = hex.trim();
    if hex.len() != 2 * GENOME_LEN {
        return Err(format!("{} does not hold one genome", path.display()));
    }
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(genome)
}

/// One frame of `model` in `mood` from `view`, posed with the idle off.
fn frame(
    renderer: &Renderer,
    kind: &Kind,
    model: &Model,
    mood: Mood,
    view: (&str, f64, f64),
) -> Result<avatar_3d_wgpu::Image, String> {
    let gpu = renderer.upload(model);
    let pose = Actor::new(model, mood).without_idle().evaluate(0.0);
    let stage = View::from(&model.camera());
    renderer
        .render(&Scene {
            view: stage.orbit(view.1, view.2),
            width: EDGE,
            height: EDGE,
            background: Background::Opaque(BACKGROUND),
            shadows: true,
            items: &[Item {
                robot: model,
                gpu: &gpu,
                pose: &pose,
                offset: [0.0; 3],
                knit_detail_px: kind.knit_detail_px,
            }],
        })
        .map_err(|e| format!("render {}: {e}", kind.name))
}

/// Writes a sheet and its TSV as `<name>.png` and `<name>.tsv` in `dir`.
fn write(dir: &Path, name: &str, sheet: &Sheet, tsv: &str) -> Result<(), String> {
    sheet.write_png(&dir.join(format!("{name}.png")))?;
    fs::write(dir.join(format!("{name}.tsv")), tsv)
        .map_err(|e| format!("write {name}.tsv: {e}"))?;
    println!("wrote {name}.png");
    Ok(())
}

/// Draws `kind`'s two sheets into `dir`.
fn sheets(renderer: &Renderer, dir: &Path, kind: &Kind) -> Result<(), String> {
    let [before, after] = kind.versions;
    let ids: Vec<String> = corpus_ids(kind.corpus, after)?
        .into_iter()
        .take(GENOMES)
        .collect();
    let mut sheet = Sheet::grid(4, ids.len() as u32, EDGE, EDGE);
    let mut tsv = String::from("cell\tgenome\tversion\tview\tmood\n");
    for (row, id) in ids.iter().enumerate() {
        let genome = genome(id)?;
        let models = [(kind.build)(&genome, before), (kind.build)(&genome, after)];
        let cells = [
            (THREE_QUARTER, 0),
            (THREE_QUARTER, 1),
            (FRONT, 0),
            (FRONT, 1),
        ];
        for (column, (view, which)) in cells.into_iter().enumerate() {
            let image = frame(renderer, kind, &models[which], Mood::Blocked, view)?;
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, EDGE, EDGE);
            sheet.blit(&image, x, y);
            let cell = row * 4 + column;
            sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            tsv.push_str(&format!(
                "{cell:02}\t{id}\t{}\t{}\tblocked\n",
                kind.versions[which], view.0
            ));
        }
    }
    write(dir, &format!("blocked-{}", kind.name), &sheet, &tsv)?;

    let id = ids
        .first()
        .ok_or_else(|| format!("no {} corpus row", kind.name))?;
    let model = (kind.build)(&*genome(id)?, after);
    let mut sheet = Sheet::grid(MOODS.len() as u32, 2, EDGE, EDGE);
    let mut tsv = String::from("cell\tgenome\tversion\tview\tmood\n");
    for (row, view) in [THREE_QUARTER, FRONT].into_iter().enumerate() {
        for (column, &mood) in MOODS.iter().enumerate() {
            let image = frame(renderer, kind, &model, mood, view)?;
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, EDGE, EDGE);
            sheet.blit(&image, x, y);
            let cell = row * MOODS.len() + column;
            sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            tsv.push_str(&format!(
                "{cell:02}\t{id}\t{after}\t{}\t{}\n",
                view.0,
                mood_name(mood)
            ));
        }
    }
    write(dir, &format!("blocked-{}-moods", kind.name), &sheet, &tsv)
}

/// Draws the daisies' sheet: [`DAISIES`] as a Sprout at version 3 in the
/// Blocked mood, in 2D, in 3D fitted to its picture facing front, and the
/// two blended.
fn daisies(renderer: &Renderer, dir: &Path) -> Result<(), String> {
    let genome = genome(DAISIES)?;
    let tree = avatar_sprouts::render_tree_v3(&genome, Mood::Blocked);
    let raster = avatar_raster::rasterize_tree(&tree, BIG, &avatar_raster::ImageOptions::default())
        .map_err(|e| format!("draw {DAISIES} in 2D: {e:?}"))?;
    let back = [BACKGROUND.r, BACKGROUND.g, BACKGROUND.b];
    let mut pixels = Vec::with_capacity(raster.pixels.len());
    for px in raster.pixels.as_chunks::<4>().0 {
        // The raster is premultiplied: lay it over the background.
        let uncovered = 255 - u32::from(px[3]);
        for (c, b) in px[..3].iter().zip(back) {
            let over = u32::from(*c) + (u32::from(b) * uncovered + 127) / 255;
            pixels.push(over.min(255) as u8);
        }
        pixels.push(255);
    }
    let picture = avatar_3d_wgpu::Image {
        width: BIG,
        height: BIG,
        pixels,
    };
    let model = sprouts_at(&genome, 3);
    let square = avatar_3d::model::fit::Square {
        x: 0.0,
        y: 0.0,
        edge: f64::from(BIG),
    };
    let fitted = fit(&model)
        .fit(f64::from(BIG), f64::from(BIG), square, Some(BIG))
        .ok_or_else(|| format!("{DAISIES} does not fit its picture"))?;
    let gpu = renderer.upload(&model);
    let pose = Actor::new(&model, Mood::Blocked)
        .without_idle()
        .evaluate(0.0);
    let solid = renderer
        .render(&Scene {
            view: View::from(&fitted.camera()),
            width: BIG,
            height: BIG,
            background: Background::Opaque(BACKGROUND),
            shadows: true,
            items: &[Item {
                robot: &model,
                gpu: &gpu,
                pose: &pose,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            }],
        })
        .map_err(|e| format!("render {DAISIES}: {e}"))?;
    let both = blend(&picture, &solid);
    let mut sheet = Sheet::grid(3, 1, BIG, BIG);
    let mut tsv = String::from("cell\tgenome\tversion\tdrawing\tmood\n");
    for (column, (image, drawing)) in [(&picture, "2D"), (&solid, "3D"), (&both, "blend")]
        .into_iter()
        .enumerate()
    {
        let (x, y) = Sheet::cell_origin(column as u32, 0, BIG, BIG);
        sheet.blit(image, x, y);
        sheet.label(
            &format!("{column:02}"),
            i64::from(x) + 2,
            i64::from(y) + 2,
            2,
        );
        tsv.push_str(&format!("{column:02}\t{DAISIES}\t3\t{drawing}\tblocked\n"));
    }
    write(dir, "blocked-sprouts-daisies", &sheet, &tsv)
}

/// The edge of a film strip's frame.
const FILM_EDGE: u32 = 224;

/// The view films are drawn from: straight in front and a little above,
/// so a head turn shows as the face moving toward the side it turns to,
/// beside the face's own glance.
const FILM_VIEW: (&str, f64, f64) = ("film", 0.0, 8.0);

/// How many corpus genomes each type's films show.
const FILM_GENOMES: usize = 2;

/// The share of the stage camera's field of view the films keep.
const FILM_ZOOM: f64 = 0.75;

/// The times, in seconds after the blocked reaction starts, of its film's
/// frames: through both of the angry clip's stomps and its shake, its
/// peak at 0.46 s (0.42 s for a robot), and the slump or sigh after.
const REACTION_TIMES: [f64; 8] = [0.12, 0.24, 0.36, 0.46, 0.7, 0.95, 1.25, 1.5];

/// The times, in seconds into one cycle of the 2.8 s blocked loop, of its
/// film's frames: the angry loop shakes from 1.6 s to 2.2 s, the waiting
/// one glances aside from 0.4 s to 2.4 s.
const LOOP_TIMES: [f64; 8] = [0.0, 0.6, 1.1, 1.6, 1.75, 1.9, 2.05, 2.4];

/// Where the films' loop cycle starts: two whole cycles after the loop is
/// set, so it has long faded in.
const LOOP_START: f64 = 5.6;

/// Draws `kind`'s two film sheets into `dir`: `blocked-<type>-reaction`,
/// the blocked reaction played from the Blocked mood, and
/// `blocked-<type>-loop`, one cycle of the blocked loop in the Blocked
/// mood. Each has a row per genome and version, the earlier version above
/// the later, and a column per time ([`REACTION_TIMES`], [`LOOP_TIMES`]),
/// with the idle off, seen from [`FILM_VIEW`].
fn films(renderer: &Renderer, dir: &Path, kind: &Kind) -> Result<(), String> {
    let [before, after] = kind.versions;
    let ids: Vec<String> = corpus_ids(kind.corpus, after)?
        .into_iter()
        .take(FILM_GENOMES)
        .collect();
    for (clip, times) in [("reaction", REACTION_TIMES), ("loop", LOOP_TIMES)] {
        let rows = (ids.len() * 2) as u32;
        let mut sheet = Sheet::grid(times.len() as u32, rows, FILM_EDGE, FILM_EDGE);
        let mut tsv = String::from("cell\tgenome\tversion\tclip\ttime\n");
        for (g, id) in ids.iter().enumerate() {
            let genome = genome(id)?;
            for (v, version) in [before, after].into_iter().enumerate() {
                let model = (kind.build)(&genome, version);
                let gpu = renderer.upload(&model);
                let mut actor = Actor::new(&model, Mood::Blocked).without_idle();
                if clip == "reaction" {
                    actor.play(0.0, Reaction::Blocked);
                } else {
                    actor.set_loop(0.0, Some(StatusLoop::Blocked));
                }
                let mut view = View::from(&model.camera()).orbit(FILM_VIEW.1, FILM_VIEW.2);
                // The stage camera leaves room for every reaction; the
                // blocked clips move little, so the films look closer.
                view.fov_y_degrees *= FILM_ZOOM;
                let row = g * 2 + v;
                for (column, &t) in times.iter().enumerate() {
                    let at = if clip == "loop" { LOOP_START + t } else { t };
                    let pose = actor.evaluate(at);
                    let image = renderer
                        .render(&Scene {
                            view,
                            width: FILM_EDGE,
                            height: FILM_EDGE,
                            background: Background::Opaque(BACKGROUND),
                            shadows: true,
                            items: &[Item {
                                robot: &model,
                                gpu: &gpu,
                                pose: &pose,
                                offset: [0.0; 3],
                                knit_detail_px: kind.knit_detail_px,
                            }],
                        })
                        .map_err(|e| format!("render {}: {e}", kind.name))?;
                    let (x, y) =
                        Sheet::cell_origin(column as u32, row as u32, FILM_EDGE, FILM_EDGE);
                    sheet.blit(&image, x, y);
                    let cell = row * times.len() + column;
                    sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
                    tsv.push_str(&format!("{cell:02}\t{id}\t{version}\t{clip}\t{t:.2}\n"));
                }
            }
        }
        write(dir, &format!("blocked-{}-{clip}", kind.name), &sheet, &tsv)?;
    }
    Ok(())
}

/// Draws the Blocked sheets of every type whose `blocked-<type>` name
/// `wanted` accepts into `dir`, its films when it accepts
/// `blocked-<type>-films`, and the daisies' sheet when it accepts
/// `blocked-sprouts-daisies`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    for kind in &KINDS {
        if wanted(&format!("blocked-{}", kind.name)) {
            sheets(&renderer, dir, kind)?;
        }
        if wanted(&format!("blocked-{}-films", kind.name)) {
            films(&renderer, dir, kind)?;
        }
    }
    if wanted("blocked-sprouts-daisies") {
        daisies(&renderer, dir)?;
    }
    Ok(())
}
