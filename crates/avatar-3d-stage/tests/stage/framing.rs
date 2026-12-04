//! Framing: a creature in the plaza never has its reach box and stage
//! camera worked out; the host staging it has a worker work them out, and
//! until that has landed the frames keep drawing the view they drew, so no
//! frame shows the staged creature through any camera but its own.

use std::sync::{Arc, Mutex, PoisonError};

use avatar_3d::model::camera::{frame_box, ELEVATION};
use avatar_3d::model::Model;
use avatar_3d_stage::fake::FakeRenderer;
use avatar_3d_stage::{
    BuildMode, BuildRequest, Builder, CreatureBuilder, CreatureSpec, Event, JobInfo, Stage,
    StageOptions, StageView, Target, View, Work, WILD, WILD_AZIMUTH,
};
use avatar_svg::wild::probe_genome;

use crate::support::{fresh, harness, spec, HEIGHT, WIDTH};

/// A Wild creature at version 3 with probe genome `seed`.
fn wild(key: &str, seed: u64) -> CreatureSpec {
    CreatureSpec::wild(key, probe_genome(seed).to_vec(), 3)
}

/// The stage's own builder, logging each build's request and whether the
/// model it made had its reach box and stage camera worked out, and each
/// framing job asked for.
#[derive(Default)]
struct Logged {
    builds: Mutex<Vec<(String, bool, bool)>>,
    frames: Mutex<Vec<String>>,
}

impl Builder for Logged {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        let model = CreatureBuilder.build(request);
        self.builds
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((request.key.to_owned(), request.staged, model.framed()));
        model
    }

    fn asked(&self, job: &JobInfo<'_>) {
        if job.work == Work::Frame {
            self.frames
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(job.key.to_owned());
        }
    }
}

#[test]
fn the_stages_builder_frames_no_plaza_creature_and_no_frame_does() {
    let (renderer, fake) = FakeRenderer::new(Target::Image, true);
    let logged = Arc::new(Logged::default());
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let builder = Arc::clone(&logged) as Arc<dyn Builder>;
    let stage = Stage::with_builder(renderer, 800, 500, 1.0, options, builder).unwrap();
    stage.set_creatures(&[wild("w", 7), spec("r", 31), wild("v", 12)]);
    let mut t = 10.0;
    let mut ready = 0;
    for _ in 0..120 {
        t += 1.0 / 60.0;
        stage.render_to_image(t).unwrap();
        ready += stage
            .events()
            .iter()
            .filter(|e| matches!(e, Event::Ready { .. }))
            .count();
    }
    assert_eq!(ready, 3, "every creature is drawn in the plaza");
    let builds = logged.builds.lock().unwrap().clone();
    assert_eq!(builds.len(), 3);
    for (key, staged, framed) in &builds {
        assert!(!staged && !framed, "{key} was built framed for the plaza");
    }
    assert!(logged.frames.lock().unwrap().is_empty());
    let frames = fake.frames();
    assert!(frames.iter().any(|f| f.items.len() == 3));
    for frame in &frames {
        for item in &frame.items {
            assert!(!item.framed, "{} was framed in the plaza", item.key);
        }
    }

    // Staged, the creature is framed by a framing job, built for it alone.
    stage.set_view(StageView::Stage { key: "w".into() });
    t += 1.0 / 60.0;
    stage.render_to_image(t).unwrap();
    assert_eq!(*logged.frames.lock().unwrap(), ["w"]);
    let last = fake.last_frame().unwrap();
    assert_eq!(last.items.len(), 1);
    assert!(last.items[0].framed);
}

#[test]
fn staging_a_plaza_creature_keeps_the_view_drawn_until_a_worker_frames_it() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.builder.frame_only_staged();
    h.builder.hold_frames();
    h.stage.set_creatures(&[wild("w", 3), spec("r", 2)]);
    h.until_drawn(&["w", "r"]);
    let plaza = h.last().unwrap();
    let generation = h.drawn_generation("w").unwrap();
    assert!(plaza.items.iter().all(|i| !i.framed));

    // While the framing job is held, every frame draws the plaza as before,
    // and the stage's anchors still include the plaza's robot `r`.
    h.stage.set_view(StageView::Stage { key: "w".into() });
    for _ in 0..10 {
        h.frame().unwrap();
        let frame = h.last().unwrap();
        assert_eq!(frame.view, plaza.view);
        let keys: Vec<&str> = frame.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["w", "r"]);
        assert!(h.stage.anchors().iter().any(|a| a.key == "r"));
    }
    assert_eq!(h.builder.frames(), (vec![("w".to_owned(), generation)], 0));

    // The frame after the job lands shows it alone through its own camera,
    // worked out from its exact reach box.
    h.builder.release_frames();
    h.frame().unwrap();
    assert_eq!(h.builder.frames().1, 1);
    let reach = fresh(WILD, 3, &probe_genome(3)).reach();
    let aspect = f64::from(WIDTH) / f64::from(HEIGHT);
    let own = View::from(&frame_box(
        reach.lo,
        reach.hi,
        WILD_AZIMUTH,
        ELEVATION,
        aspect,
        1.0,
    ));
    let frame = h.last().unwrap();
    assert_eq!(frame.view, Some(own));
    assert_eq!(frame.items.len(), 1);
    assert!(frame.items[0].framed);
    assert!(h.stage.anchors().iter().all(|a| a.key == "w"));

    // No frame ever drew it alone through another camera.
    for frame in h.fake.frames() {
        if frame.items.len() == 1 && frame.items[0].key == "w" {
            assert_eq!(frame.view, Some(own));
        }
    }
}

#[test]
fn a_build_asked_while_its_key_is_staged_is_framed_by_the_build() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.builder.frame_only_staged();
    h.builder.hold_frames();
    h.stage.set_view(StageView::Stage { key: "w".into() });
    h.stage.set_creatures(&[wild("w", 5)]);
    h.until_drawn(&["w"]);
    let generation = h.drawn_generation("w").unwrap();
    assert_eq!(
        h.builder.staged_builds(),
        [("w".to_owned(), generation, true)]
    );
    assert_eq!(h.builder.frames(), (Vec::new(), 0));
    assert!(h.item("w").framed);
}
