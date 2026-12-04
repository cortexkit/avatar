//! Robots at work: each of the sixteen random robots of seed 509 at a
//! workstation fitted to it (see the `station` module), typing (see the
//! `typing` module), seen from the side and from a three-quarter view.
//!
//! - `side.png` and `three-quarter.png`: four by four sheets of the
//!   sixteen robots, genomes 0 to 15 of seed 509 derived as the `random`
//!   sheets derive them, at twice a sheet cell's size, each robot mid-tap
//!   [`STILL`] seconds into its typing, with the idle layer on. The side
//!   view looks from +x, at a yaw of 90° and a pitch of 6°; the
//!   three-quarter view from a yaw of 55° and a pitch of 10°, from the
//!   robot's front right. Each frame is fitted, as the stage camera is, to
//!   the box holding the posed robot and its station.
//! - `desk-film.mp4` with `desk-film.tsv`, 1080 px square, from the
//!   three-quarter view: three of the robots in turn, [`SHOT`] seconds
//!   each, typing, with a glance at the camera, the last ending with the
//!   done reaction. Each shot's frame holds every pose of the shot.
//! - `desk-fit.tsv`: what each station's fit found.

mod pads;
mod station;
mod typing;

use std::fs;
use std::path::Path;

use avatar_3d::model::camera::frame_box;
use avatar_3d::model::Model;
use avatar_3d::motion::{Actor, Pose, Reaction, StatusLoop, LOOP_BLEND};
use avatar_3d::robot::extension;
use avatar_3d_wgpu::plaza::footprint;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Image, Item, Renderer, Scene};
use avatar_small_robots::Mood;

use crate::film::{find_ffmpeg, record, Cue, FPS};
use crate::sheet::Sheet;
use crate::{Built, BACKGROUND, FRAME, RANDOM_SEEDS};
use station::{Input, Kind, Postures, Station};
use typing::{Glance, Rig, Script, Typist, GLANCE_YAW};

/// A sheet cell's edge: twice the other sheets'.
const CELL: u32 = 2 * FRAME;
/// The film's frame edge.
const FILM_EDGE: u32 = 1080;
/// Seconds into the typing each sheet's still is taken: the left hand
/// resting on a key, the right one lifted between two.
const STILL: f64 = 1.872;
/// Seconds each robot of the film is on screen.
const SHOT: f64 = 6.7;
/// The two framings: name, yaw and pitch in degrees.
const FRAMINGS: [(&str, f64, f64); 2] = [("side", 90.0, 6.0), ("three-quarter", 55.0, 10.0)];
/// How often a shot's poses are sampled for its framing, a second.
const FRAMING_SAMPLES: f64 = 10.0;

/// A robot with its station.
struct Worker<'b> {
    built: &'b Built,
    rig: Rig,
    station: Station,
    gpu: GpuRobot,
}

impl<'b> Worker<'b> {
    fn new(renderer: &Renderer, built: &'b Built) -> Self {
        let robot = &built.robot;
        let rig = Rig::new(robot);
        let rest = Actor::new(robot, Mood::Working)
            .without_idle()
            .evaluate(0.0);
        let typing = rig.typing(&rest);
        let leaning = rig.leaning(&rest);
        let mut turned = leaning.clone();
        rig.glance(&mut turned, GLANCE_YAW);
        let postures = Postures {
            typing: &typing,
            leaning: &leaning,
            turned: &turned,
        };
        let station = Station::fit(robot, &rig, &postures);
        let gpu = renderer.upload(&station.robot);
        Self {
            built,
            rig,
            station,
            gpu,
        }
    }

    fn robot(&self) -> &'b Model {
        &self.built.robot
    }

    fn name(&self) -> String {
        format!("{}/{}", self.built.seed, self.built.index)
    }

    /// The robot working: in the working mood with its status loop
    /// already faded in, idle motion on.
    fn actor(&self) -> Actor<'b> {
        let mut actor = Actor::new(self.robot(), Mood::Working);
        actor.set_loop(-LOOP_BLEND, Some(StatusLoop::Working));
        actor
    }

    /// The robot's typist, with `script` for its glances and reactions.
    fn typist(&self, script: Script) -> Typist<'_> {
        let seed = u32::try_from(self.built.index).expect("a small index");
        let mut typist = Typist::new(self.robot(), &self.rig, &self.station, seed);
        typist.script = script;
        typist
    }

    /// The box holding the robot in `pose` and its station.
    fn bounds(&self, pose: &Pose) -> ([f64; 3], [f64; 3]) {
        let print = footprint(self.robot(), pose);
        let s = &self.station;
        (
            [0, 1, 2].map(|k| print.lo[k].min(s.lo[k])),
            [0, 1, 2].map(|k| print.hi[k].max(s.hi[k])),
        )
    }

    /// Draws the robot in `pose` at its station posed for `t`, with the
    /// keys `typist` presses then.
    fn render(
        &self,
        renderer: &Renderer,
        typist: &Typist<'_>,
        pose: &Pose,
        t: f64,
        view: View,
        edge: u32,
    ) -> Image {
        let desk = self.station.pose(pose, t, &typist.presses(t));
        let items = [
            Item {
                robot: self.robot(),
                gpu: &self.built.gpu,
                pose,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            },
            Item {
                robot: &self.station.robot,
                gpu: &self.gpu,
                pose: &desk,
                offset: [0.0; 3],
                knit_detail_px: 0.0,
            },
        ];
        renderer
            .render(&Scene {
                view,
                width: edge,
                height: edge,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &items,
            })
            .unwrap_or_else(|e| panic!("render {} at its desk: {e}", self.name()))
    }
}

/// The stage camera's framing of the box from `lo` to `hi` (see
/// [`frame_box`]), but looking at the box's middle in depth too, since the
/// station stands in front of the robot.
fn framing(lo: [f64; 3], hi: [f64; 3], yaw: f64, pitch: f64) -> View {
    let mid = 0.5 * (lo[2] + hi[2]);
    let camera = frame_box(
        [lo[0], lo[1], lo[2] - mid],
        [hi[0], hi[1], hi[2] - mid],
        yaw,
        pitch,
        1.0,
        1.0,
    );
    let mut view = View::from(&camera);
    view.eye[2] += mid;
    view.target[2] += mid;
    view
}

/// The sheet still's time: [`STILL`], moved on by 3.6 s (ten of one
/// hand's taps, so the hands stay in the same phase) at a time, up to four
/// times, while the robot blinks then, so the still shows the face.
fn still(typist: &Typist<'_>, actor: &Actor<'_>) -> (f64, Pose) {
    let mut t = STILL;
    let mut pose = typist.pose(actor, t);
    for _ in 0..4 {
        if pose.blink < 0.5 {
            break;
        }
        t += 3.6;
        pose = typist.pose(actor, t);
    }
    (t, pose)
}

fn sheet(renderer: &Renderer, workers: &[Worker<'_>], yaw: f64, pitch: f64) -> Sheet {
    let mut sheet = Sheet::grid(4, 4, CELL, CELL);
    for (i, w) in workers.iter().enumerate() {
        let typist = w.typist(Script::default());
        let actor = w.actor();
        let (t, pose) = still(&typist, &actor);
        let (lo, hi) = w.bounds(&pose);
        let image = w.render(
            renderer,
            &typist,
            &pose,
            t,
            framing(lo, hi, yaw, pitch),
            CELL,
        );
        let (column, row) = (i as u32 % 4, i as u32 / 4);
        let (x, y) = Sheet::cell_origin(column, row, CELL, CELL);
        sheet.blit(&image, x, y);
        sheet.label(&format!("{i:02}"), i64::from(x) + 4, i64::from(y) + 4, 4);
    }
    sheet
}

/// The film's three robots: one at a stand whose hands type, on its
/// keyboard if one does; one at a desk typing on pads brought to its hands;
/// and last one at a desk typing on its keyboard, which ends its shot with
/// the done reaction. A want no robot meets takes any other robot with a
/// hand on keys. Among the robots that fit a want, the one whose head may
/// turn furthest toward the camera is taken, so its glance reads; the
/// first such of them on a tie.
fn film_picks(workers: &[Worker<'_>]) -> Vec<usize> {
    let types = |w: &Worker<'_>| w.station.homes.iter().any(Option::is_some);
    let mut picks: Vec<usize> = Vec::new();
    let take = |picks: &mut Vec<usize>, test: &dyn Fn(&Worker<'_>) -> bool| {
        let best = (0..workers.len())
            .filter(|i| !picks.contains(i) && test(&workers[*i]))
            .fold(None, |best: Option<usize>, i| match best {
                Some(b) if workers[b].station.glance >= workers[i].station.glance => Some(b),
                _ => Some(i),
            });
        if let Some(i) = best {
            picks.push(i);
            true
        } else {
            false
        }
    };
    let wants: [&dyn Fn(&Worker<'_>) -> bool; 4] = [
        &|w| w.station.fit.kind == Kind::Stand && w.station.fit.input == Input::Keyboard,
        &|w| w.station.fit.kind == Kind::Stand && types(w),
        &|w| w.station.fit.kind == Kind::Desk && w.station.fit.input == Input::Pads,
        &|w| w.station.fit.kind == Kind::Desk && w.station.fit.input == Input::Keyboard,
    ];
    // The stand's two wants are one pick: the second only when the first
    // finds nobody.
    if !take(&mut picks, wants[0]) && !take(&mut picks, wants[1]) {
        take(&mut picks, &|w| types(w));
    }
    for want in &wants[2..] {
        if !take(&mut picks, *want) {
            take(&mut picks, &|w| types(w));
        }
    }
    while picks.len() < 3 && take(&mut picks, &|_| true) {}
    // The done reaction goes to a robot with a hand on keys, at the end.
    if let Some(at) = picks.iter().rposition(|i| types(&workers[*i])) {
        let last = picks.remove(at);
        picks.push(last);
    }
    picks
}

/// The film: each pick for [`SHOT`] seconds, typing, glancing down at the
/// keys at 1.2 s and at the camera at 2.8 s; the last plays done so that
/// it ends 0.35 s before its shot does.
fn desk_film(renderer: &Renderer, out: &Path, workers: &[Worker<'_>]) -> Result<(), String> {
    let ffmpeg = find_ffmpeg()?;
    let picks = film_picks(workers);
    let (_, yaw, pitch) = FRAMINGS[1];
    let mut cues = Vec::new();
    let mut shots = Vec::new();
    for (n, &i) in picks.iter().enumerate() {
        let w = &workers[i];
        let start = n as f64 * SHOT;
        let mut actor = w.actor();
        let mut script = Script {
            glances: vec![
                Glance {
                    start: 1.2,
                    length: 0.8,
                    pitch: 3.0,
                    yaw: -6.0,
                },
                Glance {
                    start: 2.8,
                    length: 1.5,
                    pitch: -2.0,
                    yaw: w.station.glance,
                },
            ],
            reactions: Vec::new(),
        };
        let cue = |time: f64, event: String| Cue {
            time: start + time,
            robot: w.name(),
            event,
        };
        cues.push(cue(0.0, format!("on screen, {}", describe(w))));
        cues.push(cue(1.2, "glance at the keys".to_owned()));
        cues.push(cue(2.8, "glance at the camera".to_owned()));
        if n + 1 == picks.len() {
            let length = w.robot().motion.reaction(Reaction::Done).duration;
            let at = SHOT - 0.35 - length;
            actor.play(at, Reaction::Done);
            script.reactions.push((at, at + length));
            cues.push(cue(at, "reaction done".to_owned()));
        }
        shots.push((w, actor, script));
    }
    let views: Vec<View> = shots
        .iter()
        .map(|(w, actor, script)| {
            let typist = w.typist(script.clone());
            let samples = (SHOT * FRAMING_SAMPLES) as usize;
            let (mut lo, mut hi) = w.bounds(&typist.pose(actor, 0.0));
            for k in 1..=samples {
                let (l, h) = w.bounds(&typist.pose(actor, k as f64 / FRAMING_SAMPLES));
                lo = [0, 1, 2].map(|j| lo[j].min(l[j]));
                hi = [0, 1, 2].map(|j| hi[j].max(h[j]));
            }
            framing(lo, hi, yaw, pitch)
        })
        .collect();
    record(&ffmpeg, out, "desk-film", &cues, |frames| {
        let mut n = 0;
        for ((w, actor, script), view) in shots.iter().zip(&views) {
            let typist = w.typist(script.clone());
            let count = (SHOT * f64::from(FPS)).round() as usize;
            for f in 0..count {
                let t = f as f64 / f64::from(FPS);
                let pose = typist.pose(actor, t);
                let image = w.render(renderer, &typist, &pose, t, *view, FILM_EDGE);
                Sheet::of(&image).write_png(&frames.join(format!("{n:05}.png")))?;
                n += 1;
            }
        }
        Ok(n)
    })?;
    Ok(())
}

/// One line on what a robot works at and how its hands meet the keys.
fn describe(w: &Worker<'_>) -> String {
    let fit = &w.station.fit;
    let at = match fit.kind {
        Kind::Desk => "desk",
        Kind::Stand => "stand",
    };
    let hands = fit.reaches.iter().filter(|r| **r).count();
    let input = match fit.input {
        Input::Keyboard => format!("the {at}'s keyboard"),
        Input::Pads if fit.pads == 1 && hands > 1 => "one tray".to_owned(),
        Input::Pads if fit.pads == 1 => "one pad".to_owned(),
        Input::Pads => format!("{} pads", fit.pads),
        Input::Radio => format!("the {at}'s keyboard, by radio"),
    };
    format!(
        "{} gear at a {at}, {hands} of {} hands on keys, typing on {input}",
        extension(w.robot()).gear.kind,
        fit.reaches.len()
    )
}

/// The fit of every station, as a TSV: heights in model units, how far a
/// glance may turn the head in degrees, and the antennas and eye stalks,
/// which twitch when the robot has no hand on keys.
fn fit_table(workers: &[Worker<'_>]) -> String {
    let mut text = String::from(
        "cell\tseed\tgenome\tgear\tstation\tinput\tpads\tsupports\tarms\thands_on_keys\thands_hang\tkey_top\tdesk_top\tface\tscreen\theight\tglance\ttwitches\n",
    );
    for (i, w) in workers.iter().enumerate() {
        let f = &w.station.fit;
        text.push_str(&format!(
            "{i:02}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.0}\t{}\n",
            w.built.seed,
            w.built.index,
            extension(w.robot()).gear.kind,
            match f.kind {
                Kind::Desk => "desk",
                Kind::Stand => "stand",
            },
            match f.input {
                Input::Keyboard => "keyboard",
                Input::Pads => "pads",
                Input::Radio => "radio",
            },
            f.pads,
            match f.supports.join(",") {
                s if s.is_empty() => "-".to_owned(),
                s => s,
            },
            f.reaches.len(),
            f.reaches.iter().filter(|r| **r).count(),
            f.hands_hang.map_or("-".to_owned(), |y| format!("{y:.3}")),
            f.key_top,
            f.desk_top,
            f.face,
            f.screen,
            f.height,
            w.station.glance,
            match w.rig.twitcher_names(w.robot()).join(",") {
                names if names.is_empty() => "-".to_owned(),
                names => names,
            },
        ));
    }
    text
}

/// Draws the desk sheets and the film into `out`.
pub fn run(out: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("create {}: {e}", out.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let built: Vec<Built> = (0..16)
        .map(|i| Built::new(&renderer, RANDOM_SEEDS[1], i))
        .collect();
    let workers: Vec<Worker<'_>> = built.iter().map(|b| Worker::new(&renderer, b)).collect();
    for (i, w) in workers.iter().enumerate() {
        eprintln!("review_sheets: desk {i:02} ({}): {}", w.name(), describe(w));
    }
    let table = out.join("desk-fit.tsv");
    fs::write(&table, fit_table(&workers))
        .map_err(|e| format!("write {}: {e}", table.display()))?;
    for (name, yaw, pitch) in FRAMINGS {
        if !wanted(name) {
            continue;
        }
        let png = out.join(format!("{name}.png"));
        let sheet = sheet(&renderer, &workers, yaw, pitch);
        sheet.write_png(&png)?;
        eprintln!(
            "review_sheets: wrote {} ({}x{})",
            png.display(),
            sheet.width,
            sheet.height
        );
    }
    if wanted("film") {
        desk_film(&renderer, out, &workers)?;
    }
    Ok(())
}
