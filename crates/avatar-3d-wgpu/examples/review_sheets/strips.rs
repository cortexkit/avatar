//! Motion strips of one creature of a type the stage does not draw yet,
//! shared by the Sprouts and Knitted toys sheets, as Pixel critters' are
//! drawn (`pixel_critters.rs`).
//!
//! Each strip is a row of six frames at the strips' frame size, labelled by
//! cell, with a TSV listing every cell's creature, strip, view, time and
//! face: each reaction from the three-quarter view, then hello and done
//! from the side; each status loop, its frames a sixth of its period
//! apart once it has faded in; the change from neutral into the happy and
//! the sad moods at 0.2 s; the creature settling down at 0.5 s from the
//! working status loop (`Actor::settle`), once to rest awake and once to
//! fall asleep; and talking. Reactions, loops and mood
//! changes are posed with the idle layer off; the settles, whose idle
//! fades out, and talking with it on.

use avatar_3d::model::Model;
use avatar_3d::motion::{Actor, Rest, REACTIONS, STATUS_LOOPS};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_small_robots::{mood_name, Mood};

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The edge of a strip frame.
pub const EDGE: u32 = 288;

/// How long a status loop takes to fade in, in seconds: its frames start
/// after it.
const LOOP_BLEND: f64 = 0.5;

/// The voice levels the talking strip speaks with, one every 0.1 s from
/// 0.1 s, then silence.
const LEVELS: [f64; 14] = [
    0.2, 0.6, 0.9, 0.4, 0.8, 1.0, 0.3, 0.7, 0.5, 0.9, 0.6, 0.2, 0.8, 0.4,
];

/// The views: name, azimuth and elevation in degrees.
const THREE_QUARTER: (&str, f64, f64) = ("three-quarter", 28.0, 12.0);
const SIDE: (&str, f64, f64) = ("side", 90.0, 8.0);

/// A creature to draw the strips of: built with every mood's textures and
/// uploaded, with its talking faces for the neutral mood resident.
pub struct Subject<'a> {
    pub label: String,
    pub model: &'a Model,
    pub gpu: &'a GpuRobot,
    /// The knit detail size the shader draws at; 0 for a creature with no
    /// knit.
    pub knit_detail_px: f64,
}

/// A reaction's strip times: a quarter, a half and all of the way to the
/// peak, then a quarter, a half and three quarters of the way on to the
/// end.
fn reaction_times(peak: f64, end: f64) -> Vec<f64> {
    vec![
        0.25 * peak,
        0.5 * peak,
        peak,
        peak + 0.25 * (end - peak),
        peak + 0.5 * (end - peak),
        peak + 0.75 * (end - peak),
    ]
}

/// One strip: its name, view, actor and frame times.
type Row<'a> = (String, (&'static str, f64, f64), Actor<'a>, Vec<f64>);

/// The strips of `subject`; see the module documentation.
pub fn strips(renderer: &Renderer, subject: &Subject) -> (Sheet, String) {
    let model = subject.model;
    let still = || Actor::new(model, Mood::Neutral).without_idle();
    let mut rows: Vec<Row> = Vec::new();
    for r in REACTIONS {
        let clip = model.motion.reaction(r);
        let mut actor = still();
        actor.play(0.0, r);
        let times = reaction_times(clip.peak.expect("a peak"), clip.duration);
        rows.push((r.name().into(), THREE_QUARTER, actor, times));
    }
    for r in [REACTIONS[0], REACTIONS[2]] {
        let clip = model.motion.reaction(r);
        let mut actor = still();
        actor.play(0.0, r);
        let times = reaction_times(clip.peak.expect("a peak"), clip.duration);
        rows.push((r.name().into(), SIDE, actor, times));
    }
    for l in STATUS_LOOPS {
        let period = model.motion.status_loop(l).duration;
        let mut actor = still();
        actor.set_loop(0.0, Some(l));
        let times = (0..6)
            .map(|k| LOOP_BLEND + period * f64::from(k) / 6.0)
            .collect();
        rows.push((format!("loop.{}", l.name()), THREE_QUARTER, actor, times));
    }
    for mood in [Mood::Happy, Mood::Sad] {
        let mut actor = still();
        actor.set_mood(0.2, mood);
        let times = vec![0.2, 0.3, 0.42, 0.55, 0.8, 1.4];
        rows.push((
            format!("mood.{}", mood_name(mood)),
            THREE_QUARTER,
            actor,
            times,
        ));
    }
    for rest in [Rest::Awake, Rest::Asleep] {
        let mut actor = Actor::new(model, Mood::Neutral);
        actor.set_loop(0.0, Some(STATUS_LOOPS[0]));
        actor.settle(0.5, rest);
        let times = vec![0.25, 0.75, 1.25, 1.75, 2.5, 4.0];
        rows.push((
            format!("settle.{}", rest.name()),
            THREE_QUARTER,
            actor,
            times,
        ));
    }
    let mut talking = Actor::new(model, Mood::Neutral);
    for (i, level) in LEVELS.iter().enumerate() {
        talking.speak(0.1 * (i + 1) as f64, *level);
    }
    talking.speak(0.1 * (LEVELS.len() + 1) as f64, 0.0);
    let times = vec![0.3, 0.55, 0.8, 1.05, 1.3, 2.4];
    rows.push(("talking".into(), THREE_QUARTER, talking, times));

    let stage = View::from(&model.camera());
    let mut sheet = Sheet::grid(6, rows.len() as u32, EDGE, EDGE);
    let mut tsv = String::from("cell\tcreature\tstrip\tview\ttime\tface\tblink\tspeech\n");
    for (row, (name, view, actor, times)) in rows.iter().enumerate() {
        for (column, &t) in times.iter().enumerate() {
            let pose = actor.evaluate(t);
            let image: Image = renderer
                .render(&Scene {
                    view: stage.orbit(view.1, view.2),
                    width: EDGE,
                    height: EDGE,
                    background: Background::Opaque(BACKGROUND),
                    shadows: true,
                    items: &[Item {
                        robot: model,
                        gpu: subject.gpu,
                        pose: &pose,
                        offset: [0.0; 3],
                        knit_detail_px: subject.knit_detail_px,
                    }],
                })
                .unwrap_or_else(|e| panic!("render {}: {e}", subject.label));
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, EDGE, EDGE);
            sheet.blit(&image, x, y);
            let cell = row * 6 + column;
            sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            tsv.push_str(&format!(
                "{cell:02}\t{}\t{name}\t{}\t{t:.3}\t{}\t{:.2}\t{:.2}\n",
                subject.label,
                view.0,
                mood_name(pose.face),
                pose.blink,
                pose.speech
            ));
        }
    }
    (sheet, tsv)
}
