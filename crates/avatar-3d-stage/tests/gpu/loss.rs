//! A lost device on wgpu: the render call that meets it reports it, and the
//! next call makes a new device and rebuilds every creature.

use avatar_3d_stage::{Alpha, Background, DeviceLoss, Event, RenderStatus};
use avatar_small_robots::Mood;

use crate::{inline_stage, renderer, robot_spec, status, until_ready, TICK};

/// How a test loses the device.
type Lose = fn(&DeviceLoss);
const LOSE_BEFORE_BEGIN: Lose = DeviceLoss::before_begin;
const LOSE_AFTER_SUBMIT: Lose = DeviceLoss::after_submit;

#[test]
#[ignore = "needs a GPU adapter"]
fn a_lost_device_is_reported_and_every_creature_is_rebuilt_on_a_new_one() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let loss = renderer.device_loss();
    let stage = inline_stage(renderer, 160, 120);
    stage.set_creatures(&[robot_spec("a", 1), robot_spec("b", 2)]);
    let mut t = 10.0;
    until_ready(&stage, &["a", "b"], &mut t, TICK);

    for (when, lose) in [
        ("before the frame begins", LOSE_BEFORE_BEGIN),
        ("after the frame is submitted", LOSE_AFTER_SUBMIT),
    ] {
        lose(&loss);
        // A command waiting when the device goes survives it.
        stage.set_state("a", Mood::Happy, None);
        t += TICK;
        assert_eq!(
            status(stage.render_to_image(t)),
            Err(RenderStatus::DeviceLost),
            "lost {when}"
        );
        assert!(
            !stage
                .events()
                .iter()
                .any(|e| matches!(e, Event::Ready { .. })),
            "no robot is ready on a frame that failed, {when}"
        );
        let image = until_ready(&stage, &["a", "b"], &mut t, TICK);
        let drawn = image.pixels.chunks(4).filter(|p| p[3] > 0).count();
        assert!(
            drawn > 100,
            "the robots are drawn again after a loss {when}"
        );
        let memory = stage.memory_report();
        assert!(memory.layers.current > 0 && memory.meshes.current > 0);
    }
}

/// A device lost while a robot uploads, as a driver can lose it at any
/// moment, fails that render call with a lost device rather than a panic,
/// and the next calls make a new device and rebuild every creature on it,
/// the ones already drawn included.
#[test]
#[ignore = "needs a GPU adapter"]
fn a_device_lost_during_an_upload_is_reported_and_every_creature_is_rebuilt() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let loss = renderer.device_loss();
    let stage = inline_stage(renderer, 160, 120);
    stage.set_creatures(&[robot_spec("a", 1)]);
    let mut t = 10.0;
    until_ready(&stage, &["a"], &mut t, TICK);

    loss.before_upload();
    stage.set_creatures(&[robot_spec("a", 1), robot_spec("b", 2)]);
    // Frames draw until b is built and its upload meets the lost device.
    let mut frames = 0;
    let lost = loop {
        t += TICK;
        frames += 1;
        match status(stage.render_to_image(t)) {
            Ok(()) if frames < 2000 => {}
            result => break result,
        }
    };
    assert_eq!(lost, Err(RenderStatus::DeviceLost), "after {frames} frames");
    assert_eq!(
        loss.reason().as_deref(),
        Some("destroyed on purpose by Renderer::lose_device"),
        "the stage keeps why the device was lost"
    );
    assert!(
        !stage
            .events()
            .iter()
            .any(|e| matches!(e, Event::Ready { .. })),
        "no robot is ready on a frame that failed"
    );
    let image = until_ready(&stage, &["a", "b"], &mut t, TICK);
    let drawn = image.pixels.chunks(4).filter(|p| p[3] > 0).count();
    assert!(drawn > 100, "the robots are drawn again after the loss");
}
