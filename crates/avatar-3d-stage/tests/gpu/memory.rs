//! The whole stage's GPU memory at a drawable of 1000 px square, by its own
//! count, against the 50 MB budget for one robot: through every reaction,
//! and across a pause and resume.

use avatar_3d::motion::REACTIONS;
use avatar_3d_stage::{
    Alpha, Background, BuildMode, CreatureSpec, MemoryReport, RenderStatus, Stage, StageOptions,
    StageView, WgpuRenderer,
};

use crate::{genome, renderer, until_ready};

/// The budget for the whole single-robot stage, render targets included.
const BUDGET: u64 = 50_000_000;
/// The drawable's edge in device pixels, and the scale it is shown at.
const EDGE_PX: u32 = 1000;
const SCALE: f64 = 2.0;
/// Seconds of stage time between frames.
const STEP: f64 = 1.0 / 30.0;
/// Seconds of frames after each reaction is played: longer than any
/// reaction's face lasts, and short enough that the face sets of the
/// reactions before are still resident, so sets are both added and
/// released along the way.
const AFTER_PLAY: f64 = 4.0;

fn mb(bytes: u64) -> String {
    format!("{:.2} MB", bytes as f64 / 1e6)
}

/// The most the GPU figures reached since the peaks were last reset: the
/// sum of the layer, target and mesh peaks, which is at least the highest
/// total any one moment reached.
fn peak_total(report: &MemoryReport) -> u64 {
    report.layers.peak + report.targets.peak + report.meshes.peak
}

/// Renders frames [`STEP`] apart from `*t` for `seconds`.
fn frames(stage: &Stage<WgpuRenderer>, t: &mut f64, seconds: f64) {
    let end = *t + seconds;
    while *t < end {
        *t += STEP;
        stage.render_to_image(*t).expect("the frame draws");
    }
}

/// The robot the stage shows, genome 14 of seed 501, alone, through every
/// reaction, a pause and resume, and every reaction again, with each
/// stretch's memory said aloud. On an adapter where transient attachments
/// save memory, the most the stage held at once by its own count, from when
/// the robot was ready, stays under the budget. Playing the reactions 4 s
/// apart adds the face sets of hello and ask and releases them again, so
/// the robot's layers are packed anew several times, and while they are
/// the old and the new array texture both count.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_staged_robot_at_1000_px_stays_under_50_mb_through_every_reaction_and_a_pause() {
    // A transparent background read back keeps the largest targets a
    // stage has: the image each frame is converted into for read-back
    // counts too.
    let Some(renderer) = renderer(Background::Transparent, Alpha::Premultiplied) else {
        return;
    };
    let adapter = renderer.adapter().clone();
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let stage = Stage::new(renderer, EDGE_PX, EDGE_PX, SCALE, options).expect("a valid scale");
    let key = "stated";
    stage.set_creatures(&[CreatureSpec::small_robot(key, genome(501, 14))]);
    stage.set_view(StageView::Stage {
        key: key.to_owned(),
    });
    let mut t = 1.0;
    until_ready(&stage, &[key], &mut t, STEP);
    // Long enough for the layers to reach the edge the frame needs.
    frames(&stage, &mut t, 3.0);

    stage.reset_memory_peaks();
    let mut whole = 0;
    let mut stretch = |stage: &Stage<WgpuRenderer>, name: &str| {
        let report = stage.memory_report();
        eprintln!(
            "{name:<18} peak {:>9} (layers {}, targets {}, meshes {}); now {}",
            mb(peak_total(&report)),
            mb(report.layers.peak),
            mb(report.targets.peak),
            mb(report.meshes.peak),
            mb(report.gpu_total())
        );
        whole = whole.max(peak_total(&report));
        stage.reset_memory_peaks();
    };
    stretch(&stage, "at rest");
    for round in ["", " after resume"] {
        for reaction in REACTIONS {
            stage.play(key, reaction);
            frames(&stage, &mut t, AFTER_PLAY);
            stretch(&stage, &format!("{}{round}", reaction.name()));
        }
        if round.is_empty() {
            stage.pause();
            t += STEP;
            assert_eq!(
                stage.render_to_image(t).map(drop),
                Err(RenderStatus::Paused)
            );
            assert_eq!(stage.memory_report().gpu_total(), 0, "paused, nothing held");
            stage.resume();
            until_ready(&stage, &[key], &mut t, STEP);
            frames(&stage, &mut t, 3.0);
            stretch(&stage, "pause and resume");
        }
    }
    eprintln!(
        "{} on {:?}, transient attachments save memory: {:?}; the most held: {}",
        adapter.name,
        adapter.backend,
        adapter.transient_saves_memory,
        mb(whole)
    );
    if adapter.transient_saves_memory != Some(true) {
        eprintln!(
            "not checked against the budget: the multisampled targets take memory on this adapter"
        );
        return;
    }
    assert!(
        whole < BUDGET,
        "the stage held {} at most, over the {} budget",
        mb(whole),
        mb(BUDGET)
    );
}
