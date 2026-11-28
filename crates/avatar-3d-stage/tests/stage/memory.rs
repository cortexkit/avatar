//! The memory report: GPU memory as the renderer counts it, the pixels
//! held on the CPU, and peaks over a window that
//! `Stage::reset_memory_peaks` starts.

use avatar_3d_stage::{BuildMode, MemoryReport, Target};
use avatar_small_robots::Mood;

use crate::support::{harness, spec, Harness};

/// Renders `n` frames and returns the report after them.
fn frames(h: &mut Harness, n: usize) -> MemoryReport {
    for _ in 0..n {
        h.frame().expect("the frame draws");
    }
    h.stage.memory_report()
}

/// Renders until no robot's layers have changed for 400 frames (over 6 s
/// of stage time). A robot drawn smaller than its texture edge waits 2 s
/// before its layers move to a smaller edge, so by then every robot's edge
/// has settled at the size the frame draws it.
fn settle(h: &mut Harness) {
    let mut changes = h.fake.layer_changes().len();
    let mut quiet = 0;
    for _ in 0..5000 {
        h.frame().expect("the frame draws");
        let now = h.fake.layer_changes().len();
        if now == changes {
            quiet += 1;
            if quiet == 400 {
                return;
            }
        } else {
            (changes, quiet) = (now, 0);
        }
    }
    panic!("the layers did not settle");
}

#[test]
fn a_peak_before_the_reset_is_not_reported_and_a_repack_inside_the_window_is() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage
        .set_creatures(&[spec("a", 1), spec("b", 2), spec("c", 3)]);
    h.until_drawn(&["a", "b", "c"]);
    settle(&mut h);
    let three = h.stage.memory_report();
    assert!(three.layers.current > 0);
    assert!(three.meshes.current > 0);
    assert!(three.targets.current > 0);
    // At rest the report is the renderer's own count.
    let fake = h.fake.memory();
    assert_eq!(three.layers.current, fake.layers);
    assert_eq!(three.resident_layers.current, h.fake.layer_bytes());
    assert_eq!(three.targets.current, fake.targets);
    assert_eq!(three.meshes.current, fake.meshes);
    assert_eq!(three.gpu_total(), h.fake.memory_bytes());
    // Uploads take the pixels, and every result has been taken.
    assert_eq!(three.cpu_pixels.current, 0);
    assert!(
        three.cpu_worker_pixels.peak > 0,
        "the builds' pixels were counted until taken"
    );
    assert!(three.cpu_pixels.peak >= three.cpu_worker_pixels.peak);

    // Two robots go: the layers fall, and the peak stays where it was.
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until("b and c gone", |h| {
        h.last().is_some_and(|f| f.keys() == ["a"])
    });
    settle(&mut h);
    let one = h.stage.memory_report();
    assert!(one.layers.current < three.layers.current);
    assert!(one.layers.peak >= three.layers.current);

    // The reset starts a window below that peak, which no later report
    // shows.
    h.stage.reset_memory_peaks();
    let reset = h.stage.memory_report();
    assert_eq!(reset.layers.peak, reset.layers.current);
    assert_eq!(reset.cpu_pixels.peak, reset.cpu_pixels.current);
    let quiet = frames(&mut h, 10);
    assert_eq!(quiet.layers.peak, reset.layers.current);
    assert!(quiet.layers.peak < three.layers.current);

    // A mood change packs a's layers anew with the happy face set; the old
    // layers count until the frames that may read them are done, which
    // the fake counts as the next frame's start.
    let before = quiet.layers.current;
    let changes = h.fake.layer_changes().len();
    h.stage.set_state("a", Mood::Happy, None);
    h.until("the happy set resident", |h| {
        let all = h.fake.layer_changes();
        all.len() > changes
            && all
                .last()
                .is_some_and(|c| c.robot.key == "a" && !c.fresh.is_empty())
    });
    let after = frames(&mut h, 2);
    assert!(after.layers.current > before, "the happy set is resident");
    assert_eq!(after.layers.current, h.fake.memory().layers);
    assert!(
        after.layers.peak >= before + after.layers.current,
        "the old and the new layers both counted: peak {} from {before} to {}",
        after.layers.peak,
        after.layers.current
    );
    assert!(
        after.cpu_pixels.peak > 0,
        "the face set's pixels were counted until uploaded"
    );
    assert_eq!(after.cpu_pixels.current, 0);
}

#[test]
fn a_pause_frees_every_figure() {
    let mut h = harness(Target::Image, BuildMode::Inline);
    h.stage.set_creatures(&[spec("a", 1)]);
    h.until_drawn(&["a"]);
    let drawn = h.stage.memory_report();
    assert!(drawn.gpu_total() > 0);
    h.stage.pause();
    let paused = h.stage.memory_report();
    assert_eq!(paused.gpu_total(), 0);
    assert_eq!(paused.resident_layers.current, 0);
    assert_eq!(paused.cpu_pixels.current, 0);
    assert_eq!(paused.layers.peak, drawn.layers.peak);
}
