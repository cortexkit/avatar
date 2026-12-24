//! The review sheets of the 3D Pixel critters, drawn with
//! `--pixel-critters DIR`.
//!
//! Each sheet is a PNG with a TSV of the same name listing every cell's
//! critter, version, colour scheme, mood, view, zoom and turned parts.
//! Critters are probe genomes (`probe/<seed>`,
//! `avatar_svg::wild::probe_genome`), each built at version 2 in the
//! colours its own genome picks: bit 0 of byte 16,002 clear draws today's
//! colours, set the TOG colours (`avatar_svg::wild::tog`). The eye
//! fixtures are built with the bit set. No stored agent genome is drawn.
//! Every frame is posed at rest in its mood with the idle layer off, at
//! [`SMALL`] px unless it says otherwise, framed by the critter's own
//! stage camera, from these views:
//!
//! - `plaza`: the plaza camera's direction (straight on, 28 degrees up,
//!   `avatar_3d_wgpu::plaza::ELEVATION`);
//! - `three-quarter`: the stage's solo three-quarter view, as Wild's and
//!   Wild++'s sheets take it;
//! - `front`, `side` and `back`, and `back-top`, from behind and well
//!   above.
//!
//! A zoomed frame looks at one joint, the hinge of a moving part, from
//! the side that part is on, with the field of view narrowed by the zoom
//! factor. A turned frame turns the named parts' bones (and whatever rides
//! them) by [`TURN`] degrees about their hinges, which the critters' rest
//! postures never do: `raise` about the z axis, lifting the part's tip
//! away from the body, and `swing` about the x axis, bringing a part below
//! its hinge forward. Turns show what a joint looks like in motion: the
//! joint cap, the faces hidden at rest where the part meets its host, and
//! any wedge a cap left out opens.
//!
//! - `pixel-critters-random-a` and `pixel-critters-random-b`: probe
//!   genomes 0 to 7 and 8 to 15, one row each, from the plaza, the
//!   three-quarter view, the side and the back;
//! - `pixel-critters-moods`: the stalk-eyed and the frog-eyed fixture in
//!   the seven moods, from the three-quarter view;
//! - `pixel-critters-fixtures`: the frog-eyed and the stalk-eyed fixture
//!   from the plaza, the three-quarter view, the front, the side and the
//!   back;
//! - `pixel-critters-caps`: the first probe critters whose arm or leg lost
//!   its joint cap (two with an arm, one with a leg), at rest from the
//!   three-quarter view, then zoomed on that part's hinge from the
//!   three-quarter view and the side, at rest and turned;
//! - `pixel-critters-close-up`: at [`CLOSE`] px, the first probe critter
//!   whose arm keeps its joint cap, zoomed on the arm's hinge at rest and
//!   raised, from the three-quarter view, the plaza and the side, then the
//!   arm alone at rest, its joint cap showing, from the three-quarter view
//!   and from behind and above: the cap's faces, each direction in its own
//!   colour;
//! - `pixel-critters-anatomy`: the first probe critter with wings and a
//!   tail, and the first whose sprite has crab legs (thin legs drawn as
//!   lines), from the three-quarter view, the side, the back and behind
//!   and above, then zoomed on the tail's or a leg's hinge;
//! - `pixel-critters-strips-<critter>`: [`STRIP_SEEDS`] in motion, in the
//!   neutral mood, six frames a row from the three-quarter view (see
//!   [`strips`]): each reaction, then hello and done from the side, each
//!   status loop, a settle awake and a settle asleep, talking, and the hop
//!   into the happy mood, then the camera-side hand zoomed on its joint at
//!   rest and at each reaction's peak. These frames are posed by the
//!   actor, idle included where noted, not at rest, and their critters keep
//!   every mood's faces, so a reaction's face shows.

use std::f64::consts::PI;
use std::fs;
use std::path::Path;

use avatar_3d::model::{texture_slots, BuildOptions, Model, MoodSet, TEXTURE_PX};
use avatar_3d::motion::math::{compose, m_mul, q_from_axis_angle, M4};
use avatar_3d::motion::{Actor, Pose, Rest, LOOP_BLEND, REACTIONS, STATUS_LOOPS};
use avatar_3d::pixel_critters::{self, Version};
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Item, Renderer, Scene};
use avatar_pixel_critters::{decode_v2, EyePlan, LegKind, PartKind, GENOME_LEN};
use avatar_small_robots::{mood_name, Mood, MOODS};
use avatar_svg::wild::probe_genome;

use crate::robots::BACKGROUND;
use crate::sheet::Sheet;

/// The edge of a frame.
const SMALL: u32 = 288;
/// The edge of a close-up frame.
const CLOSE: u32 = 576;
/// How far a turned part turns, in degrees.
const TURN: f64 = 45.0;
/// How many probe genomes, from seed 0, a sheet's critter is looked for in.
const SEARCH: u64 = 10_000;

/// The probe critters `pixel-critters-strips-*` shows: an arm for a hand,
/// a fallback hand (a wing or a part on top), a part with no mirror
/// partner for a hand, and no hand at all (the motion tests' hand
/// fixtures), then probe 3, whose arm lies flush with its body's front and
/// comes forward as it turns.
const STRIP_SEEDS: [u64; 5] = [1, 0, 150, 16, 3];

/// The voice levels the talking strip speaks with, one every 0.1 s from
/// 0.1 s, then silence.
const STRIP_LEVELS: [f64; 14] = [
    0.2, 0.6, 0.9, 0.4, 0.8, 1.0, 0.3, 0.7, 0.5, 0.9, 0.6, 0.2, 0.8, 0.4,
];

/// The views: name, azimuth and elevation in degrees. The plaza's is the
/// plaza camera's: straight on, from its elevation.
const PLAZA: (&str, f64, f64) = ("plaza", 0.0, avatar_3d_wgpu::plaza::ELEVATION);
const THREE_QUARTER: (&str, f64, f64) = ("three-quarter", 28.0, 12.0);
const FRONT: (&str, f64, f64) = ("front", 0.0, 4.0);
const SIDE: (&str, f64, f64) = ("side", 90.0, 8.0);
const BACK: (&str, f64, f64) = ("back", 180.0, 12.0);
/// From behind and above, where the tail and wings or the legs show.
const BACK_TOP: (&str, f64, f64) = ("back-top", 150.0, 55.0);

/// The version every critter is built at.
const VERSION: Version = Version::V2;
/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BYTE: usize = 16_002;

/// How a turned part turns about its hinge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// About the z axis, its tip lifting away from the body.
    Raise,
    /// About the x axis, a tip below the hinge coming forward.
    Swing,
}

/// One frame of a critter: its view, its edge, the joint it zooms on with
/// the zoom factor, and how the zoomed part is turned.
#[derive(Clone, Copy)]
struct Shot {
    view: (&'static str, f64, f64),
    px: u32,
    zoom: Option<(usize, f64)>,
    turn: Option<Turn>,
}

impl Shot {
    /// The whole critter from `view` at [`SMALL`] px.
    fn whole(view: (&'static str, f64, f64)) -> Self {
        Self {
            view,
            px: SMALL,
            zoom: None,
            turn: None,
        }
    }

    /// Zoomed `factor` times on the hinge of grid part `part`.
    fn zoomed(view: (&'static str, f64, f64), part: usize, factor: f64) -> Self {
        Self {
            view,
            px: SMALL,
            zoom: Some((part, factor)),
            turn: None,
        }
    }

    fn turned(self, turn: Turn) -> Self {
        Self {
            turn: Some(turn),
            ..self
        }
    }

    fn at(self, px: u32) -> Self {
        Self { px, ..self }
    }
}

/// A Pixel critter built with one mood's faces and uploaded.
struct Critter {
    label: String,
    genome: Box<[u8; GENOME_LEN]>,
    mood: Mood,
    model: Model,
    gpu: GpuRobot,
    /// The critter's own stage camera, which frames every shot.
    stage: View,
}

impl Critter {
    /// `genome`, labelled `label`, at [`VERSION`] with the faces of `mood`.
    fn new(renderer: &Renderer, label: String, genome: Box<[u8; GENOME_LEN]>, mood: Mood) -> Self {
        let options = BuildOptions::default().with_moods(MoodSet::NONE.with(mood));
        let model = pixel_critters::build_with(&genome, VERSION, options);
        let gpu = renderer.upload(&model);
        let stage = View::from(&model.camera());
        Self {
            label,
            genome,
            mood,
            model,
            gpu,
            stage,
        }
    }

    /// Probe genome `seed`, neutral, with only grid part `part`'s model
    /// parts in view: every other part is lifted far above the frame, so
    /// the part's joint cap, which lies inside its host at rest, shows.
    /// Shots keep the whole critter's stage camera.
    fn alone(renderer: &Renderer, seed: u64, part: usize) -> Self {
        let whole = Self::probe(renderer, seed);
        let mut model = whole.model;
        let keep = pixel_critters::extension(&model).anatomy[part]
            .parts
            .clone();
        for (i, p) in model.parts.iter_mut().enumerate() {
            if !keep.contains(&i) {
                p.mesh.positions.iter_mut().for_each(|q| q[1] += 1000.0);
            }
        }
        let gpu = renderer.upload(&model);
        Self {
            label: format!("{} ({} alone)", whole.label, whole_name(&model, part)),
            model,
            gpu,
            ..whole
        }
    }

    /// Probe genome `seed`, neutral, with every mood's faces, for the
    /// strips.
    fn moving(renderer: &Renderer, seed: u64) -> Self {
        let genome = Box::new(probe_genome(seed));
        let options = BuildOptions::default().with_moods(MoodSet::ALL);
        let model = pixel_critters::build_with(&genome, VERSION, options);
        let gpu = renderer.upload(&model);
        let stage = View::from(&model.camera());
        Self {
            label: format!("probe/{seed}"),
            genome,
            mood: Mood::Neutral,
            model,
            gpu,
            stage,
        }
    }

    /// Makes `mood`'s talking faces resident in the talking slots.
    fn talk(&mut self, renderer: &Renderer, mood: Mood) {
        let faces = pixel_critters::talking_faces(&self.genome, VERSION, mood, TEXTURE_PX);
        let base = self.model.textures.len();
        let keep: Vec<usize> = (0..base)
            .filter(|i| self.model.textures[*i].pixels.is_some())
            .collect();
        let fresh: Vec<(usize, Vec<u8>)> = faces.into_iter().map(|(i, p)| (base + i, p)).collect();
        assert!(fresh
            .iter()
            .all(|(slot, _)| *slot < texture_slots(&self.model)));
        renderer.restock(&mut self.gpu, TEXTURE_PX, &keep, fresh);
    }

    /// The whole critter in `pose` from `view` at [`SMALL`] px.
    fn render_pose(
        &self,
        renderer: &Renderer,
        pose: &Pose,
        view: (&str, f64, f64),
    ) -> avatar_3d_wgpu::Image {
        self.render_in(renderer, pose, self.stage.orbit(view.1, view.2))
    }

    /// The critter in `pose` from `view`, zoomed `factor` times on the
    /// rest joint of `bone`, looking from the side it is on, at [`SMALL`]
    /// px.
    fn render_zoomed(
        &self,
        renderer: &Renderer,
        pose: &Pose,
        view: (&str, f64, f64),
        bone: usize,
        factor: f64,
    ) -> avatar_3d_wgpu::Image {
        let target = self.model.bones[bone].joint;
        let azimuth = if target[0] < 0.0 { -view.1 } else { view.1 };
        let zoomed = View {
            target,
            fov_y_degrees: self.stage.fov_y_degrees / factor,
            ..self.stage
        };
        self.render_in(renderer, pose, zoomed.orbit(azimuth, view.2))
    }

    fn render_in(&self, renderer: &Renderer, pose: &Pose, view: View) -> avatar_3d_wgpu::Image {
        renderer
            .render(&Scene {
                view,
                width: SMALL,
                height: SMALL,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.model,
                    gpu: &self.gpu,
                    pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render {}: {e}", self.label))
    }

    /// Probe genome `seed`, neutral.
    fn probe(renderer: &Renderer, seed: u64) -> Self {
        Self::new(
            renderer,
            format!("probe/{seed}"),
            Box::new(probe_genome(seed)),
            Mood::Neutral,
        )
    }

    /// The colour scheme its genome picks.
    fn scheme(&self) -> &'static str {
        if self.genome[SCHEME_BYTE] & 1 == 1 {
            "tog"
        } else {
            "today"
        }
    }

    /// The grid part `part`'s name.
    fn part_name(&self, part: usize) -> &str {
        &pixel_critters::extension(&self.model).anatomy[part].name
    }

    /// Grid part `part`'s hinge at rest in model space: its bone's joint.
    fn hinge(&self, part: usize) -> [f64; 3] {
        let bone = pixel_critters::extension(&self.model).anatomy[part].bone;
        self.model.bones[bone].joint
    }

    /// The pose at rest in its mood, eyes open, mouth as the mood draws it,
    /// with grid part `part`'s bone turned by `turn` if one is given.
    fn pose(&self, turned: Option<(usize, Turn)>) -> Pose {
        let mut pose = Actor::new(&self.model, self.mood)
            .without_idle()
            .evaluate(0.0);
        pose.face = self.mood;
        pose.blink = 0.0;
        pose.speech = 0.0;
        if let Some((part, turn)) = turned {
            self.turn(&mut pose, part, turn);
        }
        pose
    }

    /// Turns grid part `part`'s bone, and every bone below it, by [`TURN`]
    /// degrees about the bone's posed joint: about z the way that lifts the
    /// part's tip, or about x the way that brings a tip below the joint
    /// forward.
    fn turn(&self, pose: &mut Pose, part: usize, turn: Turn) {
        let ext = pixel_critters::extension(&self.model);
        let bone = ext.anatomy[part].bone;
        let joint = self.model.bones[bone].joint;
        let tip = ext.anatomy[part].tip;
        let angle = TURN * PI / 180.0;
        let (axis, angle) = match turn {
            // A positive turn about +z lifts a point on the +x side.
            Turn::Raise => (
                [0.0, 0.0, 1.0],
                if tip[0] >= joint[0] { angle } else { -angle },
            ),
            // A negative turn about +x brings a point below the joint
            // toward +z, the front.
            Turn::Swing => (
                [1.0, 0.0, 0.0],
                if tip[1] <= joint[1] { -angle } else { angle },
            ),
        };
        let m = pose.bones[bone];
        let p = [m[12], m[13], m[14]];
        let unturned = q_from_axis_angle([1.0, 0.0, 0.0], 0.0);
        let about: M4 = m_mul(
            &compose(p, q_from_axis_angle(axis, angle), [1.0; 3]),
            &compose([-p[0], -p[1], -p[2]], unturned, [1.0; 3]),
        );
        let bones = &self.model.bones;
        let below = |b: usize| {
            let mut a = Some(b);
            while let Some(i) = a {
                if i == bone {
                    return true;
                }
                a = bones[i].parent;
            }
            false
        };
        for (b, m) in pose.bones.iter_mut().enumerate() {
            if below(b) {
                *m = m_mul(&about, m);
            }
        }
    }

    fn render(&self, renderer: &Renderer, shot: Shot) -> avatar_3d_wgpu::Image {
        let stage = self.stage;
        let (_, azimuth, elevation) = shot.view;
        let view = match shot.zoom {
            None => stage.orbit(azimuth, elevation),
            Some((part, factor)) => {
                let target = self.hinge(part);
                // Look from the side the part is on.
                let azimuth = if target[0] < 0.0 { -azimuth } else { azimuth };
                View {
                    target,
                    fov_y_degrees: stage.fov_y_degrees / factor,
                    ..stage
                }
                .orbit(azimuth, elevation)
            }
        };
        let pose = self.pose(shot.zoom.zip(shot.turn).map(|((p, _), t)| (p, t)));
        renderer
            .render(&Scene {
                view,
                width: shot.px,
                height: shot.px,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &[Item {
                    robot: &self.model,
                    gpu: &self.gpu,
                    pose: &pose,
                    offset: [0.0; 3],
                    knit_detail_px: 0.0,
                }],
            })
            .unwrap_or_else(|e| panic!("render {}: {e}", self.label))
    }
}

/// A reaction's strip times: a quarter, a half and all of the way to the
/// peak, then a quarter, a half and three quarters of the way on to the
/// end.
fn strip_times(peak: f64, end: f64) -> Vec<f64> {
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
type StripRow<'a> = (String, (&'static str, f64, f64), Actor<'a>, Vec<f64>);

/// One critter's motion strips, as Wild's are drawn; see the module
/// documentation. Reactions, loops and the hop are posed with the idle
/// layer off; the settles, whose idle fades out, and talking with it on. A
/// loop's frames are a sixth of its period apart once it has faded in; the
/// settles start at 0.5 s over the working loop; talking speaks
/// [`STRIP_LEVELS`]; the hop enters the happy mood at 0.2 s.
fn strips(renderer: &Renderer, critter: &mut Critter) -> (Sheet, String) {
    critter.talk(renderer, Mood::Neutral);
    let model = &critter.model;
    let still = || Actor::new(model, Mood::Neutral).without_idle();
    let mut rows: Vec<StripRow> = Vec::new();
    for r in REACTIONS {
        let clip = model.motion.reaction(r);
        let mut actor = still();
        actor.play(0.0, r);
        let times = strip_times(clip.peak.expect("a peak"), clip.duration);
        rows.push((r.name().into(), THREE_QUARTER, actor, times));
    }
    for r in [REACTIONS[0], REACTIONS[2]] {
        let clip = model.motion.reaction(r);
        let mut actor = still();
        actor.play(0.0, r);
        let times = strip_times(clip.peak.expect("a peak"), clip.duration);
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
    for (i, level) in STRIP_LEVELS.iter().enumerate() {
        talking.speak(0.1 * (i + 1) as f64, *level);
    }
    talking.speak(0.1 * (STRIP_LEVELS.len() + 1) as f64, 0.0);
    let times = vec![0.3, 0.55, 0.8, 1.05, 1.3, 2.4];
    rows.push(("talking".into(), THREE_QUARTER, talking, times));
    let mut hop = still();
    hop.set_mood(0.2, Mood::Happy);
    let times = vec![0.2, 0.3, 0.42, 0.5, 0.62, 1.0];
    rows.push(("happy".into(), THREE_QUARTER, hop, times));

    // The camera-side hand, zoomed on its joint: at rest, then at the peak
    // of each reaction.
    let hand = model.anchor("hand.R").and_then(|a| a.bone);
    let mut close: Vec<(String, Actor, f64)> = vec![("rest".into(), still(), 0.0)];
    for r in REACTIONS {
        let mut actor = still();
        actor.play(0.0, r);
        let peak = model.motion.reaction(r).peak.expect("a peak");
        close.push((format!("{} hand", r.name()), actor, peak));
    }
    let extra = u32::from(hand.is_some());
    let mut sheet = Sheet::grid(6, rows.len() as u32 + extra, SMALL, SMALL);
    let mut tsv = String::from("cell\tcritter\tstrip\tview\ttime\tface\tblink\tspeech\n");
    if let Some(bone) = hand {
        let row = rows.len();
        for (column, (name, actor, t)) in close.iter().enumerate() {
            let pose = actor.evaluate(*t);
            let image = critter.render_zoomed(renderer, &pose, THREE_QUARTER, bone, 3.0);
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, SMALL, SMALL);
            sheet.blit(&image, x, y);
            let cell = row * 6 + column;
            sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            tsv.push_str(&format!(
                "{cell:02}\t{}\t{name}\tthree-quarter, the hand zoomed 3 times\t{t:.3}\t{}\t{:.2}\t{:.2}\n",
                critter.label,
                mood_name(pose.face),
                pose.blink,
                pose.speech
            ));
        }
    }
    for (row, (name, view, actor, times)) in rows.iter().enumerate() {
        for (column, &t) in times.iter().enumerate() {
            let pose = actor.evaluate(t);
            let image = critter.render_pose(renderer, &pose, *view);
            let (x, y) = Sheet::cell_origin(column as u32, row as u32, SMALL, SMALL);
            sheet.blit(&image, x, y);
            let cell = row * 6 + column;
            sheet.label(&format!("{cell:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
            tsv.push_str(&format!(
                "{cell:02}\t{}\t{name}\t{}\t{t:.3}\t{}\t{:.2}\t{:.2}\n",
                critter.label,
                view.0,
                mood_name(pose.face),
                pose.blink,
                pose.speech
            ));
        }
    }
    (sheet, tsv)
}

/// Grid part `part`'s name in `model`.
fn whole_name(model: &Model, part: usize) -> String {
    pixel_critters::extension(model).anatomy[part].name.clone()
}

/// Draws `cells`, each a critter and a shot, in rows of `columns` cells
/// `edge` px square, labelled by index, with its TSV.
fn sheet(
    renderer: &Renderer,
    cells: &[(&Critter, Shot)],
    columns: u32,
    edge: u32,
) -> (Sheet, String) {
    let rows = (cells.len() as u32).div_ceil(columns);
    let mut sheet = Sheet::grid(columns, rows, edge, edge);
    let mut tsv = String::from("cell\tcritter\tversion\tscheme\tmood\tview\tzoom\tturn\n");
    for (i, (critter, shot)) in cells.iter().enumerate() {
        let image = critter.render(renderer, *shot);
        let (column, row) = (i as u32 % columns, i as u32 / columns);
        let (x, y) = Sheet::cell_origin(column, row, edge, edge);
        sheet.blit(&image, x, y);
        sheet.label(&format!("{i:02}"), i64::from(x) + 2, i64::from(y) + 2, 2);
        let zoom = match shot.zoom {
            Some((part, factor)) => format!("{factor}x on {}", critter.part_name(part)),
            None => "-".into(),
        };
        let turn = match (shot.zoom, shot.turn) {
            (Some((part, _)), Some(turn)) => {
                format!("{} {:?} {TURN} degrees", critter.part_name(part), turn)
            }
            _ => "-".into(),
        };
        tsv.push_str(&format!(
            "{i:02}\t{}\t2\t{}\t{}\t{}\t{zoom}\t{turn}\n",
            critter.label,
            critter.scheme(),
            mood_name(critter.mood),
            shot.view.0,
        ));
    }
    (sheet, tsv)
}

/// An eye fixture: the first probe genome, from seed 0, that version 2
/// with bit 0 of byte 16,002 set draws with its eyes laid out as `plan`
/// on eye mounts, with that bit set; and its seed. This is the choice the
/// Pixel critters pins make (`crates/avatar-3d/examples/pixel_critters_pins/pins.rs`).
fn fixture(plan: EyePlan) -> (u64, Box<[u8; GENOME_LEN]>) {
    (0..SEARCH)
        .find_map(|seed| {
            let mut genome = Box::new(probe_genome(seed));
            genome[SCHEME_BYTE] |= 1;
            let creature = decode_v2(&genome);
            if creature.genes.face.plan != plan || creature.drawn_face().eye_plan != plan {
                return None;
            }
            let mounted = creature
                .grid()
                .parts()
                .iter()
                .any(|p| p.kind == PartKind::EyeMount);
            mounted.then_some((seed, genome))
        })
        .unwrap_or_else(|| panic!("a probe genome draws its eyes as {plan:?} on mounts"))
}

/// The eye fixture for `plan`, labelled, in `mood`.
fn fixture_critter(renderer: &Renderer, name: &str, plan: EyePlan, mood: Mood) -> Critter {
    let (seed, genome) = fixture(plan);
    Critter::new(
        renderer,
        format!("fixture/{name}/probe-{seed}"),
        genome,
        mood,
    )
}

/// The first probe seeds from 0 whose version 2 critter `keep` accepts,
/// `n` of them, with the grid part `keep` picked in each.
fn first_probes(n: usize, keep: impl Fn(&Model) -> Option<usize>) -> Vec<(u64, usize)> {
    (0..SEARCH)
        .filter_map(|seed| {
            let model = pixel_critters::build_with(
                &probe_genome(seed),
                VERSION,
                BuildOptions::untextured(),
            );
            keep(&model).map(|part| (seed, part))
        })
        .take(n)
        .collect()
}

/// The first grid part of `model` of one of `kinds` that `keep` accepts.
fn part_of_kind(model: &Model, kinds: &[PartKind], keep: impl Fn(usize) -> bool) -> Option<usize> {
    let ext = pixel_critters::extension(model);
    (0..ext.anatomy.len()).find(|&i| kinds.contains(&ext.anatomy[i].kind) && keep(i))
}

/// Draws every Pixel critters sheet into `dir`.
pub fn run(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let renderer = Renderer::new().map_err(|e| e.to_string())?;
    eprintln!(
        "review_sheets: {} on {:?}",
        renderer.adapter().name,
        renderer.adapter().backend
    );
    let mut out: Vec<(String, (Sheet, String))> = Vec::new();
    for (name, seeds) in [
        ("pixel-critters-random-a", 0..8),
        ("pixel-critters-random-b", 8..16),
    ] {
        if wanted(name) {
            let critters: Vec<Critter> = seeds.map(|s| Critter::probe(&renderer, s)).collect();
            let cells: Vec<_> = critters
                .iter()
                .flat_map(|c| [PLAZA, THREE_QUARTER, SIDE, BACK].map(|v| (c, Shot::whole(v))))
                .collect();
            out.push((name.into(), sheet(&renderer, &cells, 4, SMALL)));
        }
    }
    if wanted("pixel-critters-moods") {
        let critters: Vec<Critter> = [("stalks", EyePlan::Stalks), ("frog", EyePlan::Frog)]
            .iter()
            .flat_map(|&(name, plan)| {
                MOODS
                    .iter()
                    .map(|&m| fixture_critter(&renderer, name, plan, m))
                    .collect::<Vec<_>>()
            })
            .collect();
        let cells: Vec<_> = critters
            .iter()
            .map(|c| (c, Shot::whole(THREE_QUARTER)))
            .collect();
        out.push((
            "pixel-critters-moods".into(),
            sheet(&renderer, &cells, 7, SMALL),
        ));
    }
    if wanted("pixel-critters-fixtures") {
        let critters = [
            fixture_critter(&renderer, "frog", EyePlan::Frog, Mood::Neutral),
            fixture_critter(&renderer, "stalks", EyePlan::Stalks, Mood::Neutral),
        ];
        let cells: Vec<_> = critters
            .iter()
            .flat_map(|c| [PLAZA, THREE_QUARTER, FRONT, SIDE, BACK].map(|v| (c, Shot::whole(v))))
            .collect();
        out.push((
            "pixel-critters-fixtures".into(),
            sheet(&renderer, &cells, 5, SMALL),
        ));
    }
    if wanted("pixel-critters-caps") {
        let omitted = |kinds: &'static [PartKind]| {
            move |model: &Model| {
                let ext = pixel_critters::extension(model);
                part_of_kind(model, kinds, |i| ext.caps_omitted.contains(&i))
            }
        };
        let mut picks = first_probes(2, omitted(&[PartKind::Arm]));
        picks.extend(first_probes(
            1,
            omitted(&[PartKind::Leg, PartKind::ForeLeg, PartKind::HindLeg]),
        ));
        let critters: Vec<(Critter, usize)> = picks
            .iter()
            .map(|&(seed, part)| (Critter::probe(&renderer, seed), part))
            .collect();
        let cells: Vec<_> = critters
            .iter()
            .flat_map(|(c, part)| {
                let turn = if c.hinge(*part)[1]
                    > pixel_critters::extension(&c.model).anatomy[*part].tip[1]
                {
                    Turn::Swing
                } else {
                    Turn::Raise
                };
                [
                    Shot::whole(THREE_QUARTER),
                    Shot::zoomed(THREE_QUARTER, *part, 3.0),
                    Shot::zoomed(SIDE, *part, 3.0),
                    Shot::zoomed(THREE_QUARTER, *part, 3.0).turned(Turn::Raise),
                    Shot::zoomed(SIDE, *part, 3.0).turned(turn),
                ]
                .map(|s| (c, s))
            })
            .collect();
        out.push((
            "pixel-critters-caps".into(),
            sheet(&renderer, &cells, 5, SMALL),
        ));
    }
    if wanted("pixel-critters-close-up") {
        let capped = |model: &Model| {
            let ext = pixel_critters::extension(model);
            part_of_kind(model, &[PartKind::Arm], |i| {
                ext.anatomy[i].cap > 0 && !ext.anatomy[i].detached
            })
        };
        let (seed, part) = first_probes(1, capped)[0];
        let critter = Critter::probe(&renderer, seed);
        let alone = Critter::alone(&renderer, seed, part);
        let cells: Vec<_> = [
            Shot::zoomed(THREE_QUARTER, part, 4.0),
            Shot::zoomed(THREE_QUARTER, part, 4.0).turned(Turn::Raise),
            Shot::zoomed(PLAZA, part, 4.0).turned(Turn::Raise),
            Shot::zoomed(SIDE, part, 4.0).turned(Turn::Raise),
        ]
        .map(|s| (&critter, s.at(CLOSE)))
        .into_iter()
        .chain(
            [
                Shot::zoomed(THREE_QUARTER, part, 4.0),
                Shot::zoomed(BACK_TOP, part, 4.0),
            ]
            .map(|s| (&alone, s.at(CLOSE))),
        )
        .collect();
        out.push((
            "pixel-critters-close-up".into(),
            sheet(&renderer, &cells, 3, CLOSE),
        ));
    }
    if wanted("pixel-critters-anatomy") {
        let winged = |model: &Model| {
            let ext = pixel_critters::extension(model);
            let has = |k: PartKind| ext.anatomy.iter().any(|p| p.kind == k);
            if has(PartKind::Wing) {
                part_of_kind(model, &[PartKind::Tail], |_| true)
            } else {
                None
            }
        };
        let (winged_seed, tail) = first_probes(1, winged)[0];
        let crab_seed = (0..SEARCH)
            .find(|&s| decode_v2(&probe_genome(s)).genes.legs.kind == LegKind::Crab)
            .expect("a probe genome has crab legs");
        let crab = Critter::probe(&renderer, crab_seed);
        let leg = part_of_kind(&crab.model, &[PartKind::Leg], |_| true)
            .expect("a crab-legged critter has legs");
        let critters = [(Critter::probe(&renderer, winged_seed), tail), (crab, leg)];
        let cells: Vec<_> = critters
            .iter()
            .flat_map(|(c, part)| {
                [
                    Shot::whole(THREE_QUARTER),
                    Shot::whole(SIDE),
                    Shot::whole(BACK),
                    Shot::whole(BACK_TOP),
                    Shot::zoomed(SIDE, *part, 2.5),
                ]
                .map(|s| (c, s))
            })
            .collect();
        out.push((
            "pixel-critters-anatomy".into(),
            sheet(&renderer, &cells, 5, SMALL),
        ));
    }
    if wanted("pixel-critters-strips") {
        for seed in STRIP_SEEDS {
            let mut critter = Critter::moving(&renderer, seed);
            let name = format!("pixel-critters-strips-probe-{seed}");
            out.push((name, strips(&renderer, &mut critter)));
        }
    }
    for (name, (sheet, tsv)) in &out {
        let png = dir.join(format!("{name}.png"));
        sheet.write_png(&png).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{name}.tsv"));
        fs::write(&path, tsv).map_err(|e| format!("write {}: {e}", path.display()))?;
        eprintln!(
            "review_sheets: wrote {} ({}x{})",
            png.display(),
            sheet.width,
            sheet.height
        );
    }
    Ok(())
}
