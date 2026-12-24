//! Sprouts and Knitted toys on the stage: rows of both types at every
//! version checked and built as their own type and version; every texture
//! job served by the row's own builder at its edge and, for a toy, its
//! knit detail size, through a mood change, speech and a new edge; a
//! Sprout's front marks kept with its mood's face set; a muzzle toy with
//! mounted eyes talking and blinking at once; stale jobs after a same-key
//! replacement; and a plaza mixing all six 3D types.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use avatar_3d::model::{
    talk_index, talk_opening, BuildOptions, Model, MoodSet, TextureContent, TALK_OPENINGS,
};
use avatar_3d::motion::mood_index;
use avatar_3d_stage::fake::surface_binding;
use avatar_3d_stage::{
    rest_footprint, BuildMode, CreatureSpec, SkipReason, Target, KNITTED_TOYS, PIXEL_CRITTERS,
    SMALL_ROBOTS, SPROUTS, WILD, WILD_PLUS,
};
use avatar_3d_wgpu::frame::{self, BLINK_SHOWS};
use avatar_3d_wgpu::plaza::clashes;
use avatar_knitted_toys::layout::{EyeMount, Layout, PartKind, SnoutKind};
use avatar_small_robots::{Mood, GENOME_LEN, MOODS};
use avatar_svg::wild::probe_genome;

use crate::support::{harness, model, warm_reach_of, Harness, Pixels, TextureCall, TextureWork};
use crate::wild::skips;

/// Probe genome `seed` with bit 0 of byte 16,002 set, so at version 2 its
/// creature is drawn in the TOG colours, which differ from version 1's.
pub fn tog(seed: u64) -> [u8; GENOME_LEN] {
    let mut genome = probe_genome(seed);
    genome[16_002] |= 1;
    genome
}

/// The first probe genome, with the TOG bit set ([`tog`]), whose Knitted
/// toy at both versions has a muzzle and its eyes mounted on stalks or
/// bumps: the toy whose mouth opens on its snout while its eyes keep their
/// own drawings.
pub fn muzzle_toy() -> [u8; GENOME_LEN] {
    (0..2000)
        .map(tog)
        .find(|genome| {
            [
                avatar_knitted_toys::layout::Version::V1,
                avatar_knitted_toys::layout::Version::V2,
            ]
            .into_iter()
            .all(|version| {
                let layout = Layout::from_genome(genome, version);
                layout.eye_mount() != EyeMount::Face
                    && layout
                        .parts()
                        .iter()
                        .any(|p| p.kind == PartKind::Snout(SnoutKind::Muzzle))
            })
        })
        .expect("a probe genome makes a muzzle toy with mounted eyes")
}

/// The first probe genome, with the TOG bit set ([`tog`]), whose Sprout at
/// both versions has front marks (a front surface in each mood) and a
/// mouth that opens.
pub fn marked_sprout() -> [u8; GENOME_LEN] {
    (0..400)
        .map(tog)
        .find(|genome| {
            [1, 2].into_iter().all(|version| {
                let model = model(SPROUTS, version, genome);
                let surfaces = model
                    .textures
                    .iter()
                    .filter(|t| matches!(t.binding.content, TextureContent::Surface { .. }))
                    .count();
                model.motion.talks && surfaces == MOODS.len()
            })
        })
        .expect("a probe genome makes a talking Sprout with front marks")
}

/// One row of a Sprout or a Knitted toy, and what that type's own builder
/// in `avatar_3d` makes of it, each drawing made once.
pub struct Row {
    pub avatar_type: &'static str,
    pub version: u32,
    pub genome: Box<[u8; GENOME_LEN]>,
    made: RefCell<HashMap<Made, Arc<Pixels>>>,
}

/// One drawing a [`Row`] keeps: what it is, the mood's index, the edge and
/// the knit detail size.
type Made = (&'static str, usize, u32, u32);

impl Row {
    pub fn new(avatar_type: &'static str, version: u32, genome: [u8; GENOME_LEN]) -> Self {
        assert!([SPROUTS, KNITTED_TOYS].contains(&avatar_type));
        Self {
            avatar_type,
            version,
            genome: Box::new(genome),
            made: RefCell::default(),
        }
    }

    pub fn spec(&self, key: &str) -> CreatureSpec {
        CreatureSpec {
            key: key.to_owned(),
            genome: self.genome.to_vec(),
            avatar_type: self.avatar_type.to_owned(),
            avatar_version: self.version,
        }
    }

    pub fn kind(&self) -> (String, u32) {
        (self.avatar_type.to_owned(), self.version)
    }

    /// Whether the row is a Knitted toy, whose drawings depend on a knit
    /// detail size.
    pub fn knits(&self) -> bool {
        self.avatar_type == KNITTED_TOYS
    }

    /// The untextured creature, as the stage's model of it binds its
    /// textures.
    pub fn model(&self) -> Model {
        warm_reach_of(self.avatar_type, self.version, &self.genome[..]);
        model(self.avatar_type, self.version, &self.genome[..])
    }

    fn sprouts(&self) -> avatar_sprouts::Version {
        match self.version {
            1 => avatar_sprouts::Version::V1,
            _ => avatar_sprouts::Version::V2,
        }
    }

    fn toys(&self) -> avatar_knitted_toys::layout::Version {
        match self.version {
            1 => avatar_knitted_toys::layout::Version::V1,
            _ => avatar_knitted_toys::layout::Version::V2,
        }
    }

    /// What `what` makes for `mood` at edge `px` and knit detail size
    /// `detail`, made once. A Sprout's drawings never depend on a detail
    /// size, and the stage never names one for it.
    fn made(
        &self,
        what: &'static str,
        mood: Mood,
        px: u32,
        detail: u32,
        make: impl FnOnce() -> Pixels,
    ) -> Arc<Pixels> {
        if !self.knits() {
            assert_eq!(detail, 0, "no knit detail size for a Sprout");
        }
        let id = (what, mood_index(mood), px, detail);
        if let Some(pixels) = self.made.borrow().get(&id) {
            return Arc::clone(pixels);
        }
        let pixels = Arc::new(make());
        self.made.borrow_mut().insert(id, Arc::clone(&pixels));
        pixels
    }

    /// One mood's face set as the type's own builder rasterizes it.
    pub fn face_set(&self, mood: Mood, px: u32, detail: u32) -> Arc<Pixels> {
        self.made("faces", mood, px, detail, || {
            if self.knits() {
                avatar_3d::knitted_toys::face_set(&self.genome, self.toys(), mood, px, detail)
            } else {
                avatar_3d::sprouts::face_set(&self.genome, self.sprouts(), mood, px)
            }
        })
    }

    /// One mood's talking faces as the type's own builder rasterizes them.
    pub fn talking(&self, mood: Mood, px: u32, detail: u32) -> Arc<Pixels> {
        self.made("talk", mood, px, detail, || {
            if self.knits() {
                avatar_3d::knitted_toys::talking_faces(&self.genome, self.toys(), mood, px, detail)
            } else {
                avatar_3d::sprouts::talking_faces(&self.genome, self.sprouts(), mood, px)
            }
        })
    }

    /// The layers every mood shares (a Sprout's skin on its back), as the
    /// type's own builder draws them when it builds the creature with no
    /// face set.
    pub fn shared(&self, px: u32, detail: u32) -> Arc<Pixels> {
        self.made("shared", Mood::Neutral, px, detail, || {
            let options = BuildOptions::default()
                .with_texture_px(px)
                .with_moods(MoodSet::NONE);
            let model = if self.knits() {
                avatar_3d::knitted_toys::build_detail(&self.genome, self.toys(), options, detail)
                    .expect("the Knitted toy builds")
            } else {
                avatar_3d::sprouts::build_with(&self.genome, self.sprouts(), options)
                    .expect("the Sprout builds")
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
pub fn of(pixels: &Pixels, index: usize) -> Option<&Vec<u8>> {
    pixels.iter().find(|(i, _)| *i == index).map(|(_, p)| p)
}

/// The indices of `pixels`, in their order.
fn keys(pixels: &Pixels) -> Vec<usize> {
    pixels.iter().map(|(i, _)| *i).collect()
}

/// The bindings of `model` whose content `keep` keeps, in binding order.
pub fn bindings(model: &Model, keep: impl Fn(TextureContent) -> bool) -> Vec<usize> {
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
/// - it names the row's type and version, and a knit detail size for a
///   Knitted toy only;
/// - a face set's keys are the binding indices of exactly that mood's face
///   set (a Sprout's front surface in that mood included, a toy's mounted
///   eyes too), and its pixels are the type's own face set at the job's
///   edge and knit detail size;
/// - talking faces' keys are the talk indices of each opening, as drawn
///   and blinking, and their pixels are the type's own talking faces;
/// - layers' keys are the binding indices of every shared layer and of the
///   face sets of the moods asked for, the pixels of each being the type's
///   own.
pub fn check_jobs(h: &Harness, key: &str, generation: u64, row: &Row) -> Vec<TextureCall> {
    let model = row.model();
    let results: Vec<(TextureCall, Arc<Pixels>)> = h
        .builder
        .texture_results()
        .into_iter()
        .filter(|(c, _)| c.key == key && c.generation == generation)
        .collect();
    for (call, pixels) in &results {
        assert_eq!(call.kind, row.kind(), "{call:?}");
        assert_eq!(call.detail > 0, row.knits(), "{call:?}");
        let (px, detail) = (call.px, call.detail);
        let at = format!("{:?} at {px} px, detail {detail}", call.work);
        match call.work {
            TextureWork::Faces(mood) => {
                let want = bindings(&model, |c| c.mood() == Some(mood));
                assert_eq!(keys(pixels), want, "{at}");
                assert!(**pixels == *row.face_set(mood, px, detail), "{at}");
            }
            TextureWork::Talk(mood) => {
                assert_eq!(keys(pixels), talk_indices(), "{at}");
                assert!(**pixels == *row.talking(mood, px, detail), "{at}");
            }
            TextureWork::Layers(moods) => {
                let want = bindings(&model, |c| c.mood().is_none_or(|m| moods.contains(m)));
                assert_eq!(keys(pixels), want, "{at}");
                for mood in MOODS.iter().copied().filter(|m| moods.contains(*m)) {
                    for (i, own) in row.face_set(mood, px, detail).iter() {
                        assert!(of(pixels, *i) == Some(own), "{at}: binding {i}");
                    }
                }
                for (i, own) in row.shared(px, detail).iter() {
                    assert!(of(pixels, *i) == Some(own), "{at}: binding {i}");
                }
            }
        }
    }
    results.into_iter().map(|(c, _)| c).collect()
}

/// Checks what `key`'s creature of `generation` holds on the GPU: every
/// mood's face set, its front surface and mounted eyes included, is
/// resident whole or not at all, and every resident layer has the pixels
/// the row's own builder draws at the layers' edge and knit detail size.
pub fn check_resident(h: &Harness, key: &str, generation: u64, row: &Row) {
    let model = row.model();
    let layers = h.fake.layers(key, generation).expect("resident");
    assert_eq!(layers.detail > 0, row.knits(), "{layers:?}");
    let resident = |i: &usize| layers.resident.contains(i);
    for mood in MOODS {
        let set = bindings(&model, |c| c.mood() == Some(mood));
        assert!(
            set.iter().all(resident) || !set.iter().any(resident),
            "{mood:?}'s set is resident whole or not at all: {set:?} in {:?}",
            layers.resident
        );
    }
    let (px, detail) = (layers.edge, layers.detail);
    for &i in layers
        .resident
        .iter()
        .filter(|i| **i < model.textures.len())
    {
        let own = match model.textures[i].binding.content.mood() {
            Some(mood) => row.face_set(mood, px, detail),
            None => row.shared(px, detail),
        };
        let held = h.fake.pixels(key, generation, i).expect("kept pixels");
        assert!(
            of(&own, i) == Some(&held),
            "binding {i} at {px} px, detail {detail}"
        );
    }
}

/// A harness whose builds and texture jobs are made by the stage's own
/// builder, with the pixels each layer is given kept.
pub fn real_harness() -> Harness {
    let h = harness(Target::Image, BuildMode::Workers);
    h.builder.use_creature_builder();
    h.fake.keep_pixels();
    h
}

/// What a frame showed in a creature's face slot while it talked: the
/// mood, the edge, the knit detail size, whether it blinked and the
/// opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Talked {
    pub mood: Mood,
    pub edge: u32,
    pub detail: u32,
    pub blinking: bool,
    pub opening: usize,
}

/// Checks the frame just drawn of `key`, a creature of `row` whose model is
/// `model`, against the row's own builder at its layers' edge and knit
/// detail size, and returns what its face showed while talking:
///
/// - every face, mounted eye, front surface and talking face it showed is
///   resident;
/// - `FACE` shows the drawn mood's talking face at the opening and blink
///   state of the pose while it talks, else the drawn mood's own face;
/// - face slots 2 and 3, on a toy with mounted eyes, show the drawn mood's
///   eyes in that same blink state, talking or not;
/// - the front surface, on a Sprout with marks, is the drawn mood's;
/// - a toy's knitting is drawn within the detail tier of the size its
///   faces were drawn at, and a Sprout's at 0.
pub fn check_shown(h: &Harness, key: &str, row: &Row, model: &Model) -> Option<Talked> {
    let item = h.item(key);
    assert!(item.missing.is_empty(), "{item:?}");
    let (mood, edge, detail) = (item.pose.face, item.edge, item.detail);
    let blinking = item.pose.blink >= BLINK_SHOWS;
    let at = format!("{mood:?} at {edge} px, detail {detail}, blinking {blinking}");
    if row.knits() {
        assert_eq!(
            tier(item.knit_detail_px),
            tier(f64::from(detail)),
            "the knitting of {at} is drawn at {}",
            item.knit_detail_px
        );
    } else {
        assert_eq!((item.knit_detail_px, detail), (0.0, 0), "{at}");
    }
    let held = |slot: usize| {
        h.fake
            .pixels(key, item.generation, slot)
            .unwrap_or_else(|| panic!("slot {slot} is resident with its pixels ({at})"))
    };
    let own = row.face_set(mood, edge, detail);
    let shown = frame::faces(model, &item.pose);
    let head = shown.head.expect("a face");
    let talking = item.talking.map(|slot| {
        let index = slot - model.textures.len();
        let opening = talk_opening(item.pose.speech);
        assert_eq!(talk_index(opening, blinking), Some(index), "{at}");
        let talk = row.talking(mood, edge, detail);
        assert!(
            of(&talk, index) == Some(&held(slot)),
            "FACE shows talking face {index} of {at}"
        );
        Talked {
            mood,
            edge,
            detail,
            blinking,
            opening,
        }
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
            "face slot {} shows mounted eye {eye} of {at}",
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

/// The knit detail tier of size `px`: 0 below the first of the stage's
/// tier boundaries, up to 3 from the last.
pub fn tier(px: f64) -> usize {
    avatar_3d_stage::KNIT_TIERS
        .iter()
        .filter(|b| px >= f64::from(**b))
        .count()
}

/// Speaks for `key` frame by frame, its level moving between the openings,
/// checking each frame ([`check_shown`]) and keeping what it showed while
/// talking in `talked`, until `done` holds.
pub fn speak_until(
    h: &mut Harness,
    key: &str,
    row: &Row,
    talked: &mut Vec<Talked>,
    what: &str,
    done: impl Fn(&Harness, &[Talked]) -> bool,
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
fn sprout_and_knitted_toy_rows_are_built_as_their_own_type_and_version() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    let genome = tog(2).to_vec();
    let mut short = CreatureSpec::knitted_toy("short", genome.clone(), 1);
    short.genome.pop();
    let mut long = CreatureSpec::sprout("long", genome.clone(), 2);
    long.genome.push(0);
    let head = CreatureSpec {
        avatar_type: "creature.drawn-heads".into(),
        ..CreatureSpec::sprout("d", genome.clone(), 1)
    };
    h.stage.set_creatures(&[
        CreatureSpec::sprout("s0", genome.clone(), 0),
        CreatureSpec::sprout("s1", genome.clone(), 1),
        CreatureSpec::sprout("s5", genome.clone(), 5),
        CreatureSpec::knitted_toy("k2", genome.clone(), 2),
        CreatureSpec::knitted_toy("k5", genome.clone(), 5),
        short,
        CreatureSpec::sprout("s2", genome.clone(), 2),
        head,
        long,
        CreatureSpec::knitted_toy("k1", genome.clone(), 1),
        CreatureSpec::knitted_toy("k0", genome.clone(), 0),
        CreatureSpec::sprout("s3", genome.clone(), 3),
        CreatureSpec::knitted_toy("k3", genome.clone(), 3),
        CreatureSpec::sprout("s4", genome.clone(), 4),
        CreatureSpec::knitted_toy("k4", genome.clone(), 4),
    ]);
    let drawn = ["s1", "k2", "s2", "k1", "s3", "k3", "s4", "k4"];
    h.until_drawn(&drawn);
    assert_eq!(h.last().unwrap().keys(), drawn);
    let skipped = |key: &str, reason| (key.to_owned(), reason);
    assert_eq!(
        skips(&h.events),
        [
            skipped("s0", SkipReason::UnknownVersion),
            skipped("s5", SkipReason::UnknownVersion),
            skipped("k5", SkipReason::UnknownVersion),
            skipped("short", SkipReason::GenomeLength),
            skipped("d", SkipReason::UnknownType),
            skipped("long", SkipReason::GenomeLength),
            skipped("k0", SkipReason::UnknownVersion),
        ]
    );
    // Each accepted row is built as its own type and version, and drawn as
    // that creature: posed with its model's bones. A toy's build names a
    // knit detail size, and a Sprout's none.
    let kinds = [
        (SPROUTS, 1),
        (KNITTED_TOYS, 2),
        (SPROUTS, 2),
        (KNITTED_TOYS, 1),
        (SPROUTS, 3),
        (KNITTED_TOYS, 3),
        (SPROUTS, 4),
        (KNITTED_TOYS, 4),
    ];
    let calls = h.builder.calls();
    let made: Vec<_> = calls
        .iter()
        .map(|c| (c.key.clone(), c.kind.clone()))
        .collect();
    let want: Vec<_> = drawn
        .iter()
        .zip(kinds)
        .map(|(k, (t, v))| ((*k).to_owned(), (t.to_owned(), v)))
        .collect();
    assert_eq!(made, want);
    for call in &calls {
        assert_eq!(call.detail > 0, call.kind.0 == KNITTED_TOYS, "{call:?}");
    }
    for (key, (avatar_type, version)) in drawn.iter().zip(kinds) {
        let model = model(avatar_type, version, &genome);
        let item = h.item(key);
        assert_eq!(item.pose.bones.len(), model.bones.len(), "{key}");
        // The renderer is given a toy's knit detail size, and 0 for a
        // Sprout, whose drawings do not depend on it.
        assert_eq!(
            item.knit_detail_px > 0.0,
            avatar_type == KNITTED_TOYS,
            "{key}"
        );
    }
    // The TOG colours make the versions two creatures of different colours.
    for avatar_type in [SPROUTS, KNITTED_TOYS] {
        let (v1, v2) = (
            Row::new(avatar_type, 1, tog(2)),
            Row::new(avatar_type, 2, tog(2)),
        );
        let detail = if v1.knits() { 64 } else { 0 };
        assert!(
            v1.face_set(Mood::Neutral, 64, detail) != v2.face_set(Mood::Neutral, 64, detail),
            "{avatar_type}"
        );
    }
}

/// Shows `row` on a stage whose jobs the type's own builder makes, then in
/// another mood, speaking, and at a larger edge and knit detail size,
/// checking every frame against the builder ([`check_shown`]); then checks
/// every job and the resident layers, and that both talking openings and
/// a blinking talking face showed. Returns the harness and the creature's
/// generation.
fn served_by_its_own_builder(row: &Row) -> (Harness, u64) {
    let model = row.model();
    assert!(model.motion.talks, "{:?} has a mouth", row.kind());
    let mut h = real_harness();
    h.stage.set_creatures(&[row.spec("k")]);
    h.until_drawn(&["k"]);
    let generation = h.drawn_generation("k").unwrap();
    assert_eq!(h.builder.calls_for("k")[0].kind, row.kind());
    check_shown(&h, "k", row, &model);

    // Talking in the mood it was built in, then through a mood swap, then
    // through a move to a larger edge, until both openings have shown,
    // each as drawn and blinking.
    let mut talked = Vec::new();
    speak_until(&mut h, "k", row, &mut talked, "neutral talk", |_, t| {
        t.iter().any(|s| s.mood == Mood::Neutral)
    });
    h.stage.set_state("k", Mood::Happy, None);
    speak_until(&mut h, "k", row, &mut talked, "happy talk", |_, t| {
        t.iter().any(|s| s.mood == Mood::Happy)
    });
    let before = h.item("k");
    h.stage.resize(1600, 1000, 1.0).unwrap();
    speak_until(
        &mut h,
        "k",
        row,
        &mut talked,
        "talk at a larger edge",
        |_, t| {
            t.iter()
                .any(|s| s.mood == Mood::Happy && s.edge > before.edge)
        },
    );
    let grown = h.item("k");
    if row.knits() {
        assert!(grown.detail > before.detail, "{before:?} then {grown:?}");
    }
    speak_until(
        &mut h,
        "k",
        row,
        &mut talked,
        "each opening, and a blink",
        |_, t| {
            (1..TALK_OPENINGS.len()).all(|o| t.iter().any(|s| s.opening == o))
                && t.iter().any(|s| s.blinking)
        },
    );

    // Every job was the row's own type and version, and each made what the
    // type's builder makes at the job's edge and knit detail size.
    h.builder.settle();
    let works: Vec<TextureWork> = check_jobs(&h, "k", generation, row)
        .into_iter()
        .map(|c| c.work)
        .collect();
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

    // The move to the larger edge drew the happy set again, a Sprout's
    // front surface and a toy's mounted eyes included.
    let happy = bindings(&model, |c| c.mood() == Some(Mood::Happy));
    let moved = h
        .fake
        .layer_changes()
        .into_iter()
        .find(|c| c.robot.generation == generation && c.layers.edge == grown.edge)
        .expect("a move to the larger edge");
    assert!(
        happy.iter().all(|i| moved.fresh.contains(i)),
        "{happy:?} in {:?}",
        moved.fresh
    );
    check_resident(&h, "k", generation, row);
    (h, generation)
}

#[test]
fn a_sprout_is_served_by_its_own_builder_with_its_front_marks_in_each_mood() {
    let genome = marked_sprout();
    for version in [1, 2] {
        let row = Row::new(SPROUTS, version, genome);
        let model = row.model();
        // The talking faces at the half and full openings show the 2D's
        // talking steps 2 and 3.
        assert_eq!(avatar_3d::sprouts::TALK_STEP, [0, 2, 3]);
        let (mut h, generation) = served_by_its_own_builder(&row);

        // Quiet for longer than RELEASE_AFTER: the neutral set, its front
        // marks included, is released with its faces, and the happy one
        // stays.
        h.stage.set_speaking("k", 0.0);
        for _ in 0..((avatar_3d_stage::RELEASE_AFTER + 2.0) * 4.0) as usize {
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
        let happy = bindings(&model, |c| c.mood() == Some(Mood::Happy));
        assert!(happy.contains(&surface_binding(&model, Mood::Happy).unwrap()));
        assert!(happy.iter().all(|i| resident.contains(i)), "{resident:?}");
        check_resident(&h, "k", generation, &row);
    }
}

#[test]
fn a_knitted_toy_is_served_by_its_own_builder_at_its_knit_detail_size() {
    assert_eq!(avatar_3d::knitted_toys::TALK_STEP, [0, 2, 3]);
    for (version, genome) in [(1, tog(2)), (2, muzzle_toy())] {
        let row = Row::new(KNITTED_TOYS, version, genome);
        let (h, generation) = served_by_its_own_builder(&row);
        // The toy's knit detail size went with its jobs: they were made at
        // more than one size, each checked at its own by check_jobs.
        let calls = check_jobs(&h, "k", generation, &row);
        let mut sizes: Vec<u32> = calls.iter().map(|c| c.detail).collect();
        sizes.sort_unstable();
        sizes.dedup();
        assert!(sizes.len() > 1, "{sizes:?}");
    }
}

#[test]
fn a_muzzle_toy_talks_on_its_snout_while_its_mounted_eyes_blink() {
    let row = Row::new(KNITTED_TOYS, 2, muzzle_toy());
    let model = row.model();
    let toy = avatar_3d::knitted_toys::extension(&model);
    let snout = toy.snout.expect("a muzzle");
    // The face texture, the one that talks, shows on the snout's front too.
    assert!(toy.face_surfaces.contains(&snout), "{toy:?}");
    assert_eq!(toy.eyes.len(), 2, "a mounted pair");
    let mounted: Vec<usize> = bindings(&model, |c| matches!(c, TextureContent::StalkEye { .. }));
    assert_eq!(mounted.len(), 2 * 2 * MOODS.len());

    let mut h = real_harness();
    h.stage.set_creatures(&[row.spec("k")]);
    h.until_drawn(&["k"]);
    let mut talked = Vec::new();
    // Until a frame talks and blinks at once: then the face slot shows the
    // talking face of the opening, blinking, and each mounted eye its
    // mood's own blinking drawing, never a talking face ([`check_shown`]).
    speak_until(
        &mut h,
        "k",
        &row,
        &mut talked,
        "talking while blinking",
        |h, t| {
            let item = h.item("k");
            let shown = frame::faces(&model, &item.pose);
            t.last()
                .is_some_and(|s| s.blinking && item.talking.is_some())
                && shown
                    .stalks
                    .iter()
                    .all(|s| s.is_some_and(|i| mounted.contains(&i)))
        },
    );
    let item = h.item("k");
    let talk_slot = item.talking.unwrap();
    for eye in frame::faces(&model, &item.pose)
        .stalks
        .into_iter()
        .flatten()
    {
        assert_ne!(eye, talk_slot);
        assert!(item.faces.contains(&eye), "{item:?}");
    }
    // The talking face differs from the mood's own blinking face, its eyes
    // shut as the mounted eyes are: the mouth opens on the face texture.
    let own = row.face_set(item.pose.face, item.edge, item.detail);
    let shut = frame::faces(&model, &item.pose).head.unwrap();
    let talking = h.fake.pixels("k", item.generation, talk_slot).unwrap();
    assert!(of(&own, shut) != Some(&talking));
}

#[test]
fn a_stale_job_never_fills_a_same_key_replacement() {
    // Each replacement keeps the key and changes the version, then the
    // type, then the version again; the TOG colours make each pair differ.
    let rows = [
        Row::new(SPROUTS, 1, tog(2)),
        Row::new(SPROUTS, 2, tog(2)),
        Row::new(KNITTED_TOYS, 2, tog(2)),
        Row::new(KNITTED_TOYS, 1, tog(2)),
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
        // The key goes back to the mood it was built in, is replaced, and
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
        let detail = if new.knits() { h.item("k").detail } else { 0 };
        let own = new.face_set(mood, call.px, detail);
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

/// The 42-creature plaza mixing all six 3D types: seven of each, at
/// versions 1 and 2 in turn where a type has two (Wild at 3 and 4),
/// interleaved.
fn six_type_cast() -> Vec<CreatureSpec> {
    (0..7_u64)
        .flat_map(|i| {
            let genome = probe_genome(i).to_vec();
            let version = 1 + (i % 2) as u32;
            vec![
                CreatureSpec::sprout(format!("s{i}"), genome.clone(), version),
                CreatureSpec::knitted_toy(format!("t{i}"), genome.clone(), 3 - version),
                CreatureSpec::wild_plus(format!("p{i}"), genome.clone(), version),
                CreatureSpec::pixel_critter(format!("c{i}"), genome.clone(), 3 - version),
                CreatureSpec::wild(format!("w{i}"), genome, 2 + version),
                CreatureSpec {
                    avatar_version: version,
                    ..CreatureSpec::small_robot(format!("r{i}"), probe_genome(100 + i).to_vec())
                },
            ]
        })
        .collect()
}

#[test]
fn a_plaza_of_all_six_types_labels_each_creature_at_its_anchor_with_no_overlap() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.resize(1600, 1000, 1.0).unwrap();
    let cast = six_type_cast();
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
    for kind in [
        SPROUTS,
        KNITTED_TOYS,
        WILD_PLUS,
        PIXEL_CRITTERS,
        WILD,
        SMALL_ROBOTS,
    ] {
        for version in [1, 2].map(|v| if kind == WILD { v + 2 } else { v }) {
            assert!(
                cast.iter()
                    .any(|s| s.avatar_type == kind && s.avatar_version == version),
                "{kind} {version}"
            );
        }
    }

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
