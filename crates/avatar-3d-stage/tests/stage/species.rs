//! Wild++ creatures and Pixel critters on the stage: rows of both types at
//! versions 1 to 4 checked and built as their own type and version, every
//! texture job served by the row's own builder, the Wild++ front surface
//! kept with its mood's face set, talking with stalk eyes, the Pixel face
//! on its cells across an edge change, stale jobs after a recast, the edge
//! target of each type, and a plaza mixing all four types.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use avatar_3d::model::camera::{frame_box, Bounds, AZIMUTH, ELEVATION};
use avatar_3d::model::{
    talk_index, talk_opening, BuildOptions, Model, MoodSet, TextureContent, TALK_OPENINGS,
};
use avatar_3d::motion::math::{cos, sin};
use avatar_3d::motion::mood_index;
use avatar_3d_stage::fake::surface_binding;
use avatar_3d_stage::{
    edge_target, rest_footprint, BuildMode, CreatureSpec, EdgeCanvas, SkipReason, Target, View,
    PIXEL_CRITTERS, RELEASE_AFTER, SMALL_ROBOTS, SMALL_ROBOTS_VERSION, WILD, WILD_PLUS,
};
use avatar_3d_wgpu::frame::{self, BLINK_SHOWS};
use avatar_3d_wgpu::plaza::{self, clashes};
use avatar_small_robots::{Mood, GENOME_LEN, MOODS};
use avatar_svg::wild::probe_genome;

use crate::support::{harness, model, warm_reach_of, Harness, Pixels, TextureCall, TextureWork};
use crate::wild::skips;

/// A Wild++ probe genome with eyes on stalks and a mouth, whose bit 0 of
/// byte 16,002 is set, so at version 2 it is drawn in the TOG colours.
const STALKED: u64 = 9;

/// A probe genome whose bit 0 of byte 16,002 is set: at version 2 both
/// types draw it in the TOG colours, which differ from version 1's.
const TOG: u64 = 2;

/// One row of a type the stage draws, and what that type's own builder in
/// `avatar_3d` makes of it, each drawing made once.
struct Row {
    avatar_type: &'static str,
    version: u32,
    genome: Box<[u8; GENOME_LEN]>,
    made: RefCell<HashMap<Made, Arc<Pixels>>>,
}

/// One drawing a [`Row`] keeps: what it is, the mood's index and the edge.
type Made = (&'static str, usize, u32);

impl Row {
    fn new(avatar_type: &'static str, version: u32, seed: u64) -> Self {
        Self {
            avatar_type,
            version,
            genome: Box::new(probe_genome(seed)),
            made: RefCell::default(),
        }
    }

    fn spec(&self, key: &str) -> CreatureSpec {
        CreatureSpec {
            key: key.to_owned(),
            genome: self.genome.to_vec(),
            avatar_type: self.avatar_type.to_owned(),
            avatar_version: self.version,
        }
    }

    fn kind(&self) -> (String, u32) {
        (self.avatar_type.to_owned(), self.version)
    }

    /// The untextured creature, as the stage's model of it binds its
    /// textures.
    fn model(&self) -> Model {
        warm_reach_of(self.avatar_type, self.version, &self.genome[..]);
        model(self.avatar_type, self.version, &self.genome[..])
    }

    fn wild_plus(&self) -> avatar_wild_plus::Version {
        match self.version {
            1 => avatar_wild_plus::Version::V1,
            _ => avatar_wild_plus::Version::V2,
        }
    }

    fn pixel(&self) -> avatar_3d::pixel_critters::Version {
        match self.version {
            1 => avatar_3d::pixel_critters::Version::V1,
            _ => avatar_3d::pixel_critters::Version::V2,
        }
    }

    /// What `what` makes for `mood` at `px`, made once.
    fn made(
        &self,
        what: &'static str,
        mood: Mood,
        px: u32,
        make: impl FnOnce() -> Pixels,
    ) -> Arc<Pixels> {
        let id = (what, mood_index(mood), px);
        if let Some(pixels) = self.made.borrow().get(&id) {
            return Arc::clone(pixels);
        }
        let pixels = Arc::new(make());
        self.made.borrow_mut().insert(id, Arc::clone(&pixels));
        pixels
    }

    /// One mood's face set as the type's own builder rasterizes it.
    fn face_set(&self, mood: Mood, px: u32) -> Arc<Pixels> {
        self.made("faces", mood, px, || match self.avatar_type {
            WILD_PLUS => avatar_3d::wild_plus::face_set(&self.genome, self.wild_plus(), mood, px)
                .expect("the Wild++ creature builds"),
            PIXEL_CRITTERS => {
                avatar_3d::pixel_critters::face_set(&self.genome, self.pixel(), mood, px)
            }
            other => panic!("no {other} here"),
        })
    }

    /// One mood's talking faces as the type's own builder rasterizes them.
    fn talking(&self, mood: Mood, px: u32) -> Arc<Pixels> {
        self.made("talk", mood, px, || match self.avatar_type {
            WILD_PLUS => {
                avatar_3d::wild_plus::talking_faces(&self.genome, self.wild_plus(), mood, px)
                    .expect("the Wild++ creature builds")
            }
            PIXEL_CRITTERS => {
                avatar_3d::pixel_critters::talking_faces(&self.genome, self.pixel(), mood, px)
            }
            other => panic!("no {other} here"),
        })
    }

    /// The layers every mood shares (a Wild++ creature's hide), as the
    /// type's own builder draws them when it builds the creature with no
    /// face set.
    fn shared(&self, px: u32) -> Arc<Pixels> {
        self.made("shared", Mood::Neutral, px, || {
            let options = BuildOptions::default()
                .with_texture_px(px)
                .with_moods(MoodSet::NONE);
            let model = match self.avatar_type {
                WILD_PLUS => {
                    avatar_3d::wild_plus::build_with(&self.genome, self.wild_plus(), options)
                        .expect("the Wild++ creature builds")
                }
                PIXEL_CRITTERS => {
                    avatar_3d::pixel_critters::build_with(&self.genome, self.pixel(), options)
                }
                other => panic!("no {other} here"),
            };
            model
                .textures
                .into_iter()
                .enumerate()
                .filter_map(|(i, t)| t.pixels.map(|p| (i, p)))
                .collect()
        })
    }
}

/// The pixels of `index` among `pixels`.
fn of(pixels: &Pixels, index: usize) -> Option<&Vec<u8>> {
    pixels.iter().find(|(i, _)| *i == index).map(|(_, p)| p)
}

/// The indices of `pixels`, in their order.
fn keys(pixels: &Pixels) -> Vec<usize> {
    pixels.iter().map(|(i, _)| *i).collect()
}

/// The bindings of `model` whose content `keep` keeps, in binding order.
fn bindings(model: &Model, keep: impl Fn(TextureContent) -> bool) -> Vec<usize> {
    model
        .textures
        .iter()
        .enumerate()
        .filter(|(_, t)| keep(t.binding.content))
        .map(|(i, _)| i)
        .collect()
}

/// Every talk index, for each opening beyond the mood's own mouth, as
/// drawn and blinking, in order.
fn talk_indices() -> Vec<usize> {
    let mut out: Vec<usize> = (1..TALK_OPENINGS.len())
        .flat_map(|opening| [false, true].map(|b| talk_index(opening, b).unwrap()))
        .collect();
    out.sort_unstable();
    out
}

/// The work each texture job of `key`'s creature of `generation` did, after
/// checking every one against the row's own builder:
///
/// - it names the row's type and version;
/// - a face set's keys are the binding indices of exactly that mood's face
///   set (a Wild++ creature's front surface in that mood included), and its
///   pixels are the type's own face set;
/// - talking faces' keys are the talk indices of each opening, as drawn
///   and blinking, and their pixels are the type's own talking faces;
/// - layers' keys are the binding indices of every shared layer and of the
///   face sets of the moods asked for, the pixels of each face set being
///   the type's own.
fn check_jobs(h: &Harness, key: &str, generation: u64, row: &Row) -> Vec<TextureWork> {
    let model = row.model();
    let results: Vec<(TextureCall, Arc<Pixels>)> = h
        .builder
        .texture_results()
        .into_iter()
        .filter(|(c, _)| c.key == key && c.generation == generation)
        .collect();
    for (call, pixels) in &results {
        assert_eq!(call.kind, row.kind(), "{call:?}");
        let at = format!("{:?} at {} px", call.work, call.px);
        match call.work {
            TextureWork::Faces(mood) => {
                let want = bindings(&model, |c| c.mood() == Some(mood));
                assert_eq!(keys(pixels), want, "{at}");
                assert!(**pixels == *row.face_set(mood, call.px), "{at}");
            }
            TextureWork::Talk(mood) => {
                assert_eq!(keys(pixels), talk_indices(), "{at}");
                assert!(**pixels == *row.talking(mood, call.px), "{at}");
            }
            TextureWork::Layers(moods) => {
                let want = bindings(&model, |c| c.mood().is_none_or(|m| moods.contains(m)));
                assert_eq!(keys(pixels), want, "{at}");
                for mood in MOODS.iter().copied().filter(|m| moods.contains(*m)) {
                    for (i, own) in row.face_set(mood, call.px).iter() {
                        assert!(of(pixels, *i) == Some(own), "{at}: binding {i}");
                    }
                }
                for (i, own) in row.shared(call.px).iter() {
                    assert!(of(pixels, *i) == Some(own), "{at}: binding {i}");
                }
            }
        }
    }
    results.into_iter().map(|(c, _)| c.work).collect()
}

/// Checks what `key`'s creature of `generation` holds on the GPU: every
/// mood's face set, its front surface included, is resident whole or not
/// at all, and every resident layer has the pixels the row's own builder
/// draws at the layers' edge.
fn check_resident(h: &Harness, key: &str, generation: u64, row: &Row) {
    let model = row.model();
    let layers = h.fake.layers(key, generation).expect("resident");
    let resident = |i: &usize| layers.resident.contains(i);
    for mood in MOODS {
        let set = bindings(&model, |c| c.mood() == Some(mood));
        assert!(
            set.iter().all(resident) || !set.iter().any(resident),
            "{mood:?}'s set is resident whole or not at all: {set:?} in {:?}",
            layers.resident
        );
    }
    for &i in layers
        .resident
        .iter()
        .filter(|i| **i < model.textures.len())
    {
        let own = match model.textures[i].binding.content.mood() {
            Some(mood) => row.face_set(mood, layers.edge),
            None => row.shared(layers.edge),
        };
        let held = h.fake.pixels(key, generation, i).expect("kept pixels");
        assert!(
            of(&own, i) == Some(&held),
            "binding {i} at {} px",
            layers.edge
        );
    }
}

/// A harness whose builds and texture jobs are made by the stage's own
/// builder, with the pixels each layer is given kept.
fn real_harness() -> Harness {
    let h = harness(Target::Image, BuildMode::Workers);
    h.builder.use_creature_builder();
    h.fake.keep_pixels();
    h
}

#[test]
fn wild_plus_and_pixel_critter_rows_are_built_as_their_own_type_and_version() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    let genome = probe_genome(TOG).to_vec();
    let mut short = CreatureSpec::pixel_critter("short", genome.clone(), 1);
    short.genome.pop();
    // A shipped 2D type the stage does not draw in 3D.
    let head = CreatureSpec {
        avatar_type: "creature.drawn-heads".into(),
        ..CreatureSpec::wild_plus("s", genome.clone(), 1)
    };
    h.stage.set_creatures(&[
        CreatureSpec::wild_plus("p0", genome.clone(), 0),
        CreatureSpec::wild_plus("p1", genome.clone(), 1),
        CreatureSpec::wild_plus("p5", genome.clone(), 5),
        CreatureSpec::pixel_critter("c2", genome.clone(), 2),
        CreatureSpec::pixel_critter("c5", genome.clone(), 5),
        short,
        CreatureSpec::wild_plus("p2", genome.clone(), 2),
        head,
        CreatureSpec::pixel_critter("c1", genome.clone(), 1),
        CreatureSpec::wild_plus("p3", genome.clone(), 3),
        CreatureSpec::pixel_critter("c3", genome.clone(), 3),
        CreatureSpec::pixel_critter("c4", genome.clone(), 4),
        CreatureSpec::wild_plus("p4", genome.clone(), 4),
    ]);
    let drawn = ["p1", "c2", "p2", "c1", "p3", "c3", "c4", "p4"];
    h.until_drawn(&drawn);
    assert_eq!(h.last().unwrap().keys(), drawn);
    let skipped = |key: &str, reason| (key.to_owned(), reason);
    assert_eq!(
        skips(&h.events),
        [
            skipped("p0", SkipReason::UnknownVersion),
            skipped("p5", SkipReason::UnknownVersion),
            skipped("c5", SkipReason::UnknownVersion),
            skipped("short", SkipReason::GenomeLength),
            skipped("s", SkipReason::UnknownType),
        ]
    );
    // Each accepted row is built as its own type and version, and drawn as
    // that creature: posed with its model's bones.
    let kinds = [
        (WILD_PLUS, 1),
        (PIXEL_CRITTERS, 2),
        (WILD_PLUS, 2),
        (PIXEL_CRITTERS, 1),
        (WILD_PLUS, 3),
        (PIXEL_CRITTERS, 3),
        (PIXEL_CRITTERS, 4),
        (WILD_PLUS, 4),
    ];
    let calls: Vec<_> = h
        .builder
        .calls()
        .into_iter()
        .map(|c| (c.key, c.kind))
        .collect();
    let want: Vec<_> = drawn
        .iter()
        .zip(kinds)
        .map(|(k, (t, v))| ((*k).to_owned(), (t.to_owned(), v)))
        .collect();
    assert_eq!(calls, want);
    for (key, (avatar_type, version)) in drawn.iter().zip(kinds) {
        let model = model(avatar_type, version, &genome);
        assert_eq!(h.item(key).pose.bones.len(), model.bones.len(), "{key}");
    }
    // The TOG colours make the versions two creatures of different colours.
    let (v1, v2) = (
        Row::new(PIXEL_CRITTERS, 1, TOG),
        Row::new(PIXEL_CRITTERS, 2, TOG),
    );
    assert!(v1.face_set(Mood::Neutral, 64) != v2.face_set(Mood::Neutral, 64));
}

/// Checks the frame just drawn of `key`, a creature of `row` whose model is
/// `model`, against the row's own builder, and returns, when its face
/// showed a talking face, the mood, edge and blink state it showed:
///
/// - every face, stalk eye, front surface and talking face it showed is
///   resident;
/// - `FACE` shows the drawn mood's talking face at the opening and blink
///   state of the pose while it talks, else the drawn mood's own face;
/// - face slots 2 and 3, on a creature with stalk eyes, show the drawn
///   mood's stalk eyes in that same blink state, talking or not;
/// - the front surface, on a Wild++ creature, is the drawn mood's.
fn check_shown(h: &Harness, key: &str, row: &Row, model: &Model) -> Option<(Mood, u32, bool)> {
    let item = h.item(key);
    assert!(item.missing.is_empty(), "{item:?}");
    let (mood, edge) = (item.pose.face, item.edge);
    let blinking = item.pose.blink >= BLINK_SHOWS;
    let at = format!("{mood:?} at {edge} px, blinking {blinking}");
    let held = |slot: usize| {
        h.fake
            .pixels(key, item.generation, slot)
            .unwrap_or_else(|| panic!("slot {slot} is resident with its pixels ({at})"))
    };
    let own = row.face_set(mood, edge);
    let shown = frame::faces(model, &item.pose);
    let head = shown.head.expect("a face");
    let talking = item.talking.map(|slot| {
        let index = slot - model.textures.len();
        assert_eq!(
            talk_index(talk_opening(item.pose.speech), blinking),
            Some(index),
            "{at}"
        );
        let talk = row.talking(mood, edge);
        assert!(
            of(&talk, index) == Some(&held(slot)),
            "FACE shows talking face {index} of {at}"
        );
        (mood, edge, blinking)
    });
    if talking.is_none() {
        assert!(of(&own, head) == Some(&held(head)), "FACE shows {at}");
    }
    for (eye, slot) in shown.stalks.into_iter().enumerate() {
        let Some(slot) = slot else { continue };
        assert_eq!(
            model.textures[slot].binding.content,
            TextureContent::StalkEye {
                eye,
                mood,
                blinking
            }
        );
        assert!(
            of(&own, slot) == Some(&held(slot)),
            "face slot {} shows stalk eye {eye} of {at}",
            eye + 2
        );
    }
    assert_eq!(item.surface, surface_binding(model, mood));
    if let Some(surface) = item.surface {
        assert!(
            of(&own, surface) == Some(&held(surface)),
            "the front surface of {at}"
        );
    }
    talking
}

/// Speaks for `key` frame by frame, its level moving between the openings,
/// checking each frame ([`check_shown`]) and keeping what it showed while
/// talking in `talked`, until `done` holds.
fn speak_until(
    h: &mut Harness,
    key: &str,
    row: &Row,
    talked: &mut Vec<(Mood, u32, bool)>,
    what: &str,
    done: impl Fn(&Harness, &[(Mood, u32, bool)]) -> bool,
) {
    let model = row.model();
    for i in 0..crate::support::UNTIL_FRAMES {
        let level = if i % 40 < 20 { 0.9 } else { 0.5 };
        h.stage.set_speaking(key, level);
        h.frame().expect("the frame draws");
        talked.extend(check_shown(h, key, row, &model));
        if done(h, talked) {
            return;
        }
    }
    panic!("{what} not within {} frames", crate::support::UNTIL_FRAMES);
}

#[test]
fn a_speaking_stalk_eyed_wild_plus_row_is_served_by_its_own_builder() {
    let row = Row::new(WILD_PLUS, 2, STALKED);
    let model = row.model();
    let count = |keep: fn(TextureContent) -> bool| bindings(&model, keep).len();
    assert_eq!(
        count(|c| matches!(c, TextureContent::StalkEye { .. })),
        2 * 2 * MOODS.len(),
        "two stalk eyes"
    );
    assert_eq!(
        count(|c| matches!(c, TextureContent::Surface { .. })),
        MOODS.len()
    );
    assert!(model.motion.talks, "a mouth");

    let mut h = real_harness();
    h.stage.set_creatures(&[row.spec("k")]);
    h.until_drawn(&["k"]);
    let generation = h.drawn_generation("k").unwrap();
    assert_eq!(h.builder.calls_for("k")[0].kind, row.kind());
    check_resident(&h, "k", generation, &row);

    // Talking in the mood it was built in, then through a mood swap, then
    // through a move to a larger edge, until it has talked blinking too.
    let mut talked = Vec::new();
    speak_until(&mut h, "k", &row, &mut talked, "neutral talk", |_, t| {
        t.iter().any(|s| s.0 == Mood::Neutral)
    });
    h.stage.set_state("k", Mood::Happy, None);
    speak_until(&mut h, "k", &row, &mut talked, "happy talk", |_, t| {
        t.iter().any(|s| s.0 == Mood::Happy)
    });
    let edge = h.item("k").edge;
    h.stage.resize(1600, 1000, 1.0).unwrap();
    speak_until(
        &mut h,
        "k",
        &row,
        &mut talked,
        "talk at a larger edge",
        |_, t| t.iter().any(|s| s.0 == Mood::Happy && s.1 > edge),
    );
    let grown = h.item("k").edge;
    speak_until(&mut h, "k", &row, &mut talked, "a blinking talk", |_, t| {
        t.iter().any(|s| s.2)
    });

    // Every job was the row's own type and version, and each made what the
    // Wild++ builder makes.
    h.builder.settle();
    let works = check_jobs(&h, "k", generation, &row);
    for work in [
        TextureWork::Faces(Mood::Happy),
        TextureWork::Talk(Mood::Neutral),
        TextureWork::Talk(Mood::Happy),
    ] {
        assert!(works.contains(&work), "{work:?} in {works:?}");
    }
    assert!(works.iter().any(|w| matches!(w, TextureWork::Layers(_))));
    assert!(h
        .builder
        .calls_for("k")
        .iter()
        .all(|c| c.generation == generation));

    // The move to the larger edge drew the happy front surface again with
    // the happy faces.
    let happy = bindings(&model, |c| c.mood() == Some(Mood::Happy));
    let surface = surface_binding(&model, Mood::Happy).unwrap();
    assert!(happy.contains(&surface));
    let moved = h
        .fake
        .layer_changes()
        .into_iter()
        .find(|c| c.robot.generation == generation && c.layers.edge == grown)
        .expect("a move to the larger edge");
    assert!(
        happy.iter().all(|i| moved.fresh.contains(i)),
        "{happy:?} in {:?}",
        moved.fresh
    );
    check_resident(&h, "k", generation, &row);

    // Quiet for longer than RELEASE_AFTER: the neutral set, its front
    // surface included, is released with its faces, and the happy one
    // stays.
    h.stage.set_speaking("k", 0.0);
    for _ in 0..((RELEASE_AFTER + 2.0) * 4.0) as usize {
        h.step(0.25);
        check_shown(&h, "k", &row, &model);
    }
    let resident = h.fake.layers("k", generation).unwrap().resident;
    let neutral = bindings(&model, |c| c.mood() == Some(Mood::Neutral));
    assert!(neutral.contains(&surface_binding(&model, Mood::Neutral).unwrap()));
    assert!(
        neutral.iter().all(|i| !resident.contains(i)),
        "{resident:?}"
    );
    assert!(happy.iter().all(|i| resident.contains(i)), "{resident:?}");
    check_resident(&h, "k", generation, &row);
}

/// The colour of each of the 24 × 24 cells' centres in a Pixel critter's
/// face texture `px` pixels a side, whose cells are `px / 32` pixels
/// square.
fn cell_centres(pixels: &[u8], px: u32) -> Vec<[u8; 4]> {
    let px = px as usize;
    let centre = |c: usize| (2 * c + 1) * px / 64;
    (0..24)
        .flat_map(|y| (0..24).map(move |x| (x, y)))
        .map(|(x, y)| {
            let at = 4 * (centre(y) * px + centre(x));
            pixels[at..at + 4].try_into().expect("four bytes")
        })
        .collect()
}

#[test]
fn a_pixel_critter_row_is_served_by_its_own_builder_and_keeps_its_face_on_its_cells() {
    let row = Row::new(PIXEL_CRITTERS, 2, TOG);
    let model = row.model();
    let face = bindings(&model, |c| {
        c == TextureContent::Face {
            mood: Mood::Happy,
            blinking: false,
        }
    })[0];
    let binding = model.textures[face].binding;
    assert_eq!(
        (binding.origin, binding.extent),
        ([0.0, 0.0], avatar_3d::pixel_critters::CANVAS_CELLS)
    );

    let mut h = real_harness();
    h.stage.set_creatures(&[row.spec("k")]);
    h.until_drawn(&["k"]);
    let generation = h.drawn_generation("k").unwrap();
    assert_eq!(h.builder.calls_for("k")[0].kind, row.kind());

    // Another mood, then talking in it.
    h.stage.set_state("k", Mood::Happy, None);
    let mut talked = Vec::new();
    speak_until(&mut h, "k", &row, &mut talked, "happy talk", |_, t| {
        t.iter().any(|s| s.0 == Mood::Happy)
    });
    h.stage.set_speaking("k", 0.0);
    let before = h.item("k").edge;
    let centres_before = cell_centres(&h.fake.pixels("k", generation, face).unwrap(), before);

    // A larger edge: each cell's centre samples the same cell.
    h.stage.resize(1600, 1000, 1.0).unwrap();
    h.until("a larger edge", |h| {
        assert!(h.item("k").missing.is_empty());
        h.item("k").edge > before
    });
    let after = h.item("k").edge;
    let centres_after = cell_centres(&h.fake.pixels("k", generation, face).unwrap(), after);
    assert_eq!(
        centres_before, centres_after,
        "{before} px, then {after} px"
    );
    let mut colours: Vec<_> = centres_after.iter().filter(|c| c[3] == 255).collect();
    colours.sort();
    colours.dedup();
    assert!(colours.len() > 2, "a face of several colours");

    h.builder.settle();
    let works = check_jobs(&h, "k", generation, &row);
    for work in [
        TextureWork::Faces(Mood::Happy),
        TextureWork::Talk(Mood::Happy),
    ] {
        assert!(works.contains(&work), "{work:?} in {works:?}");
    }
    assert!(works.iter().any(|w| matches!(w, TextureWork::Layers(_))));
    check_resident(&h, "k", generation, &row);
}

#[test]
fn a_stale_job_never_fills_a_row_recast_as_another_type_or_version() {
    // Each recast keeps the key and changes the version, then the type,
    // then the version again; probe genome 2's TOG colours make each pair
    // differ.
    let rows = [
        Row::new(WILD_PLUS, 1, TOG),
        Row::new(WILD_PLUS, 2, TOG),
        Row::new(PIXEL_CRITTERS, 2, TOG),
        Row::new(PIXEL_CRITTERS, 1, TOG),
    ];
    let moods = [Mood::Happy, Mood::Sad, Mood::Working];
    let mut h = real_harness();
    h.stage.set_creatures(&[rows[0].spec("k")]);
    h.until_drawn(&["k"]);
    for (pair, mood) in rows.windows(2).zip(moods) {
        let (old, new) = (&pair[0], &pair[1]);
        let stale_generation = h.drawn_generation("k").unwrap();
        // The shown creature asks for a mood's face set, which waits.
        h.builder.hold_textures();
        h.stage.set_state("k", mood, None);
        h.frame().unwrap();
        let stale_job = TextureWork::Faces(mood);
        h.builder
            .wait_for_textures("the old row's face set", |calls| {
                calls
                    .iter()
                    .any(|c| c.generation == stale_generation && c.work == stale_job)
            });
        // The key goes back to the mood it was built in, is recast, and
        // its new creature takes over; then it asks for the same mood's
        // face set as the waiting job.
        h.stage.set_state("k", Mood::Neutral, None);
        h.stage.set_creatures(&[new.spec("k")]);
        h.frame().unwrap();
        h.builder.wait_for("the new row's build", |calls| {
            calls
                .iter()
                .any(|c| c.key == "k" && c.generation > stale_generation)
        });
        h.until_latest_drawn("k");
        let generation = h.drawn_generation("k").unwrap();
        assert_eq!(h.builder.calls_for("k").last().unwrap().kind, new.kind());
        h.stage.set_state("k", mood, None);
        h.frame().unwrap();
        h.builder
            .wait_for_textures("the new row's face set", |calls| {
                calls
                    .iter()
                    .any(|c| c.generation == generation && c.work == stale_job)
            });

        // Both land; the new creature shows the mood with its own pixels.
        h.builder.release_textures();
        h.until("the new mood drawn", |h| h.item("k").pose.face == mood);
        h.builder.settle();
        h.frame().unwrap();
        let stale: Vec<_> = h
            .builder
            .texture_results()
            .into_iter()
            .filter(|(c, _)| c.generation == stale_generation && c.work == stale_job)
            .collect();
        assert_eq!(stale.len(), 1, "{:?}", old.kind());
        let (call, pixels) = &stale[0];
        assert_eq!(call.kind, old.kind());
        // Had it filled the new row, the new row's layers would show it.
        let own = new.face_set(mood, call.px);
        assert!(
            **pixels != *own,
            "{:?} and {:?} differ",
            old.kind(),
            new.kind()
        );
        assert_eq!(h.item("k").generation, generation);
        check_jobs(&h, "k", generation, new);
        check_resident(&h, "k", generation, new);
        check_shown(&h, "k", new, &new.model());
    }
}

/// The smallest power of two from 64 to 512 at least `px`.
fn edge_at_least(px: f64) -> u32 {
    let mut edge = 64;
    while edge < 512 && f64::from(edge) < px {
        edge *= 2;
    }
    edge
}

/// The canvas a creature's layers are sized by, in its projection units:
/// with `faces`, as the plaza sizes them, the largest canvas of its face
/// and stalk-eye bindings; else, as the stage sizes one creature alone,
/// the largest canvas of every binding.
fn sized_by(model: &Model, faces: bool) -> u32 {
    model
        .textures
        .iter()
        .filter(|t| !faces || t.binding.content.is_face())
        .map(|t| t.binding.extent)
        .max()
        .expect("a creature with a face")
}

/// A canvas `extent` projection units across, at `unit` model units each,
/// projected through `view` at the depth of the nearest corner of `bounds`
/// placed at `offset`, on a frame `h` device pixels high, in device pixels.
fn projected(extent: u32, unit: f64, bounds: Bounds, view: &View, offset: [f64; 3], h: u32) -> f64 {
    let projector = view.projector();
    let depth = (0..8)
        .map(|i| {
            let corner: [f64; 3] = std::array::from_fn(|k| {
                offset[k]
                    + if i >> k & 1 == 0 {
                        bounds.lo[k]
                    } else {
                        bounds.hi[k]
                    }
            });
            projector.project(corner).expect("in front of the camera")[2]
        })
        .fold(f64::INFINITY, f64::min);
    let half = 0.5 * view.fov_y_degrees.to_radians();
    f64::from(extent) * unit * f64::from(h) * cos(half) / (2.0 * depth * sin(half))
}

#[test]
fn the_edge_target_of_each_new_type_follows_its_own_projected_canvas() {
    let rows = [
        (Row::new(WILD_PLUS, 1, STALKED), avatar_3d::wild_plus::SCALE),
        (Row::new(WILD_PLUS, 2, TOG), avatar_3d::wild_plus::SCALE),
        (
            Row::new(PIXEL_CRITTERS, 1, TOG),
            avatar_3d::pixel_critters::VOXEL,
        ),
        (
            Row::new(PIXEL_CRITTERS, 2, STALKED),
            avatar_3d::pixel_critters::VOXEL,
        ),
    ];
    for (row, unit) in &rows {
        let model = row.model();
        let name = format!("{:?}", row.kind());
        if row.avatar_type == PIXEL_CRITTERS {
            // Sized by the face's 32-cell binding, its only canvas.
            let cells = avatar_3d::pixel_critters::CANVAS_CELLS;
            assert_eq!(
                (sized_by(&model, true), sized_by(&model, false)),
                (cells, cells)
            );
        } else {
            // The front surface's whole canvas does not size the plaza.
            assert!(sized_by(&model, true) < sized_by(&model, false), "{name}");
        }
        // A fixed plaza view, the plaza laid out for the creature alone on a
        // 1600 × 1000 frame, and a fixed solo view, the stage camera at its
        // default orbit.
        let placed = plaza::layout(&[rest_footprint(&model)], 1600, 1000);
        let reach = model.reach();
        let solo = View::from(&frame_box(reach.lo, reach.hi, AZIMUTH, ELEVATION, 1.0, 1.0));
        let views = [
            ("plaza", placed.view, placed.offsets[0], model.bound(), true),
            ("solo", solo, [0.0; 3], reach, false),
        ];
        for (view_name, view, offset, bounds, faces) in views {
            let canvas = if faces {
                EdgeCanvas::Face
            } else {
                EdgeCanvas::Largest
            };
            let extent = sized_by(&model, faces);
            let mut edges = Vec::new();
            let mut unit_matters = false;
            for h in (1..=100).map(|k| 20 * k) {
                let want = edge_at_least(projected(extent, *unit, bounds, &view, offset, h));
                let target = edge_target(&model, canvas, bounds, &view, offset, h);
                assert_eq!(target, want, "{name} {view_name} at {h} px");
                edges.push(want);
                let as_robot = projected(extent, avatar_3d::robot::UNIT, bounds, &view, offset, h);
                unit_matters |= edge_at_least(as_robot) != want;
            }
            edges.dedup();
            assert!(edges.len() >= 3, "{name} {view_name}: {edges:?}");
            assert!(unit_matters, "{name} {view_name}: its own unit decides");
        }
    }
}

/// The 42-creature plaza the stage's layer-memory and frame-time budgets
/// are measured on: 11 Wild++ creatures and 11 Pixel critters,
/// at versions 1 and 2 in turn, 10 Wild creatures and 10 small robots,
/// interleaved.
fn four_type_cast() -> Vec<CreatureSpec> {
    (0..11_u64)
        .flat_map(|i| {
            let genome = probe_genome(i).to_vec();
            let version = 1 + (i % 2) as u32;
            let mut rows = vec![
                CreatureSpec::wild_plus(format!("p{i}"), genome.clone(), version),
                CreatureSpec::pixel_critter(format!("c{i}"), genome.clone(), 3 - version),
            ];
            if i < 10 {
                rows.push(CreatureSpec::wild(format!("w{i}"), genome, 3));
                rows.push(CreatureSpec::small_robot(
                    format!("r{i}"),
                    probe_genome(100 + i).to_vec(),
                ));
            }
            rows
        })
        .collect()
}

#[test]
fn a_plaza_of_all_four_types_labels_each_creature_at_its_anchor_with_no_overlap() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.resize(1600, 1000, 1.0).unwrap();
    let cast = four_type_cast();
    assert_eq!(cast.len(), 42);
    let keys: Vec<&str> = cast.iter().map(|s| s.key.as_str()).collect();
    h.stage.set_creatures(&cast);
    h.until_drawn(&keys);
    h.until("the latest layout installed", |h| {
        h.builder.settle();
        let calls = h.builder.layout_calls();
        let latest = calls.last().unwrap();
        latest.finished
            && latest.robots.len() == cast.len()
            && h.last()
                .unwrap()
                .items
                .iter()
                .all(|i| latest.place(&i.key, i.generation) == Some(i.offset))
    });
    let layout = h.builder.layout_calls().pop().unwrap();
    let placed = layout.placed.as_ref().unwrap();
    // No label touches another or a creature, no creature covers a face,
    // and every creature and label is in the frame.
    assert_eq!(clashes(placed, &layout.prints), []);

    // Each creature is built as its own type and version, and laid out by
    // its own rest footprint, whose label stands at its `headTop` anchor.
    for ((key, generation), print) in layout.robots.iter().zip(&layout.prints) {
        let spec = cast.iter().find(|s| s.key == *key).unwrap();
        let call = h
            .builder
            .calls_for(key)
            .into_iter()
            .find(|c| c.generation == *generation)
            .unwrap();
        assert_eq!(
            call.kind,
            (spec.avatar_type.clone(), spec.avatar_version),
            "{key}"
        );
        let model = model(&spec.avatar_type, spec.avatar_version, &spec.genome);
        assert!(model.anchor("headTop").is_some(), "{key}");
        assert_eq!(*print, rest_footprint(&model), "{key}");
    }
    for kind in [WILD_PLUS, PIXEL_CRITTERS, WILD, SMALL_ROBOTS] {
        assert!(cast.iter().any(|s| s.avatar_type == kind), "{kind}");
    }
    assert!(cast
        .iter()
        .any(|s| s.avatar_type == SMALL_ROBOTS && s.avatar_version == SMALL_ROBOTS_VERSION));

    // Every creature's label anchor and face anchor are on screen, and its
    // face is tapped to its own key.
    let anchors = h.stage.anchors();
    for key in &keys {
        for name in ["headTop", "face"] {
            let anchor = anchors
                .iter()
                .find(|a| a.key == *key && a.name == name)
                .unwrap_or_else(|| panic!("{key} has a {name} anchor"));
            assert!(anchor.visible, "{key} {name}");
        }
        let face = anchors
            .iter()
            .find(|a| a.key == *key && a.name == "face")
            .unwrap();
        assert_eq!(h.stage.hit(face.x, face.y).as_deref(), Some(*key));
    }
}

/// A Wild++ face that draws no mouth speaks with no talking face. No genome
/// gives one: of the Wild corpus genomes (`vectors/wild/*.hex`), 20,000
/// xorshift genomes and probe genomes 0 to 40,000, none lays out a Wild++
/// face without a mouth at version 1 or 2, as the face placer gives up the
/// mouth only when no place for the eyes leaves room for one. So a real
/// Wild++ creature stands in for one twice: once with its model saying it
/// does not talk and its talking faces empty, as such a face's are, and
/// once with its talking faces coming back empty though its model talks,
/// which the stage asks for once at each edge rather than on every frame.
#[test]
fn a_wild_plus_face_that_draws_no_mouth_speaks_with_no_talking_face() {
    let row = Row::new(WILD_PLUS, 1, TOG);
    let model = row.model();
    assert!(model.motion.talks, "a mouth, before it is taken away");
    for model_talks in [false, true] {
        let mut h = real_harness();
        if model_talks {
            h.builder.empty_talking();
        } else {
            h.builder.clear_talking();
        }
        h.stage.set_creatures(&[row.spec("k")]);
        h.until_drawn(&["k"]);
        let generation = h.drawn_generation("k").unwrap();
        let since = h.builder.texture_calls().len();

        // Speaking through a mood swap and a move to a larger edge.
        let check = |h: &Harness| {
            let item = h.item("k");
            assert_eq!(item.talking, None, "model talks {model_talks}");
            assert!(item.missing.is_empty(), "{item:?}");
            item
        };
        let mut talked = Vec::new();
        let first_frame = h.fake.frame_count();
        let t0 = h.last().unwrap().stage_time;
        speak_until(&mut h, "k", &row, &mut talked, "a second", |h, _| {
            check(h);
            h.last().unwrap().stage_time > t0 + 1.0
        });
        h.stage.set_state("k", Mood::Happy, None);
        speak_until(&mut h, "k", &row, &mut talked, "the happy face", |h, _| {
            check(h).pose.face == Mood::Happy
        });
        let edge = h.item("k").edge;
        h.stage.resize(1600, 1000, 1.0).unwrap();
        speak_until(&mut h, "k", &row, &mut talked, "a larger edge", |h, _| {
            check(h).edge > edge
        });
        assert_eq!(talked, [], "no talking face showed");
        h.builder.settle();
        h.frame().unwrap();
        check(&h);

        let talk: Vec<_> = h
            .builder
            .texture_results()
            .into_iter()
            .filter(|(c, _)| matches!(c.work, TextureWork::Talk(_)))
            .collect();
        if model_talks {
            // Asked for, came back empty, and never made a slot resident.
            assert!(!talk.is_empty());
            assert!(talk.iter().all(|(_, pixels)| pixels.is_empty()));
        } else {
            assert_eq!(talk.len(), 0, "no talking-face job");
        }
        // An empty result is asked for once at each edge the creature spoke
        // at, the mood swap asking for none, rather than on every frame.
        let mut edges: Vec<u32> = h.fake.frames()[first_frame..]
            .iter()
            .filter_map(|f| f.item("k"))
            .map(|i| i.edge)
            .collect();
        edges.dedup();
        assert!(edges.len() >= 2, "the edge changed: {edges:?}");
        let asked: Vec<u32> = h
            .builder
            .texture_calls()
            .iter()
            .filter(|c| matches!(c.work, TextureWork::Talk(_)))
            .map(|c| c.px)
            .collect();
        let once_per_edge = if model_talks { edges } else { Vec::new() };
        assert_eq!(
            asked, once_per_edge,
            "talking-face jobs by edge, model talks {model_talks}"
        );
        assert!(h.builder.texture_calls()[since..]
            .iter()
            .any(|c| matches!(c.work, TextureWork::Layers(_))));
        let slots = model.textures.len();
        for change in h.fake.layer_changes() {
            assert!(
                change.layers.resident.iter().all(|i| *i < slots),
                "no talking slot resident: {change:?}"
            );
        }
        check_resident(&h, "k", generation, &row);
    }
}
