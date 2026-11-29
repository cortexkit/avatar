//! GPU frame times through the wgpu renderer. With timestamp queries,
//! read-back frames report their GPU times a few frames later, without a
//! render call ever waiting for them; without them the series stays empty.

use super::*;

#[test]
#[ignore = "needs a GPU adapter"]
fn read_back_frames_report_gpu_times_when_the_device_has_timestamps() {
    let Some(stage) = staged("timed", 3, 160, Background::Transparent, Alpha::Straight) else {
        return;
    };
    let mut t = 0.0;
    until_ready(&stage, &["timed"], &mut t, TICK);
    // A frame's time arrives a few frames after the frame.
    run_for(&stage, &mut t, TICK, 30.0 * TICK);
    let stats = stage.frame_stats();
    println!(
        "timestamp queries: {}; GPU series: {:?}",
        stats.gpu_timestamps, stats.gpu
    );
    if stats.gpu_timestamps {
        // Each read-back frame waits for its pixels, so the GPU is done with
        // it by the next frame, and the slots keep up with every frame.
        assert!(stats.gpu.count >= 20, "{:?}", stats.gpu);
        let times = stats.gpu.times.expect("times with samples");
        assert!(times.max > 0.0 && times.max < 1.0, "{times:?}");
    } else {
        assert_eq!(stats.gpu.count, 0, "no times without queries");
    }
}
