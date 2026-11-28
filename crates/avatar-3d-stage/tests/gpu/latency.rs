//! Commands and reads never wait on rendering: timed on one thread while
//! another renders the 33-robot plaza in a loop and the cast keeps being
//! replaced.

use std::hint::black_box;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use avatar_3d::motion::{Reaction, StatusLoop};
use avatar_3d_stage::{Alpha, Background, BuildMode, CreatureSpec, Stage, StageOptions, StageView};
use avatar_small_robots::Mood;

use crate::{renderer, robot_spec};

/// The calls timed.
const CALLS: usize = 10_000;

/// The slowest a call may be at the 99.9th percentile.
const P999_LIMIT: Duration = Duration::from_millis(1);

/// The calls made in turn, in the order the test lists them.
const NAMES: [&str; 15] = [
    "set_creatures",
    "set_state",
    "play",
    "set_view",
    "orbit",
    "zoom",
    "resize",
    "set_max_fps",
    "tap",
    "pause",
    "resume",
    "anchors",
    "events",
    "frame_stats",
    "memory_report",
];

/// The `p`-th percentile of sorted `samples` by nearest rank: the
/// ⌈p·n⌉-th smallest.
fn rank(samples: &[Duration], p: f64) -> Duration {
    let n = samples.len();
    let k = ((p * n as f64).ceil() as usize).clamp(1, n);
    samples[k - 1]
}

#[test]
#[ignore = "needs a GPU adapter"]
fn commands_and_reads_take_under_a_millisecond_while_the_plaza_renders() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    let options = StageOptions {
        build: BuildMode::Workers,
        ..StageOptions::default()
    };
    let stage = Stage::new(renderer, 1600, 1000, 1.0, options).expect("a valid scale");
    // Two casts of 33, the second the first's keys with other genomes, so
    // each replacement rebuilds every robot.
    let casts: [Vec<CreatureSpec>; 2] = [0, 33].map(|first| {
        (0..33)
            .map(|i| robot_spec(&format!("r{i}"), first + i))
            .collect()
    });
    stage.set_creatures(&casts[0]);

    let done = AtomicBool::new(false);
    let mut times = Vec::with_capacity(CALLS);
    let mut by_kind: Vec<Vec<Duration>> = vec![Vec::new(); NAMES.len()];
    let frames = thread::scope(|s| {
        let render = s.spawn(|| {
            let mut t = 10.0;
            let mut frames = 0;
            while !done.load(Ordering::Acquire) {
                t += 1.0 / 30.0;
                match stage.render_to_image(t) {
                    Ok(_) => frames += 1,
                    // Paused or not due: nothing to draw for a moment.
                    Err(_) => thread::sleep(Duration::from_millis(1)),
                }
            }
            frames
        });
        let calls: Vec<Box<dyn Fn(usize) + Sync + '_>> = vec![
            Box::new(|i| stage.set_creatures(&casts[i % 2])),
            Box::new(|i| {
                let mood = [Mood::Happy, Mood::Neutral][i % 2];
                stage.set_state(&format!("r{}", i % 33), mood, Some(StatusLoop::Working));
            }),
            Box::new(|i| stage.play(&format!("r{}", i % 33), Reaction::Hello)),
            Box::new(|i| {
                stage.set_view(if i % 3 == 0 {
                    StageView::Stage {
                        key: format!("r{}", i % 33),
                    }
                } else {
                    StageView::Plaza
                })
            }),
            Box::new(|i| stage.orbit((i % 360) as f64 - 180.0, 30.0).unwrap()),
            Box::new(|i| stage.zoom(1.0 + (i % 3) as f64).unwrap()),
            Box::new(|i| {
                let (w, h) = [(1600, 1000), (800, 500)][i % 2];
                stage.resize(w, h, 1.0).unwrap();
            }),
            Box::new(|i| stage.set_max_fps([0, 60][i % 2])),
            Box::new(|i| drop(stage.tap((i % 800) as f64, 250.0))),
            Box::new(|_| stage.pause()),
            Box::new(|_| stage.resume()),
            Box::new(|_| drop(stage.anchors())),
            Box::new(|_| drop(stage.events())),
            Box::new(|_| {
                black_box(stage.frame_stats());
            }),
            Box::new(|_| {
                black_box(stage.memory_report());
            }),
        ];
        assert_eq!(calls.len(), NAMES.len());
        for i in 0..CALLS {
            let call = &calls[i % calls.len()];
            let start = Instant::now();
            call(i / calls.len());
            let took = start.elapsed();
            times.push(took);
            by_kind[i % calls.len()].push(took);
            // Spread the calls over a few seconds of frames.
            thread::sleep(Duration::from_micros(200));
        }
        done.store(true, Ordering::Release);
        render.join().expect("the render thread")
    });

    for (name, kind) in NAMES.iter().zip(&mut by_kind) {
        kind.sort_unstable();
        let slow = kind.iter().filter(|d| **d > P999_LIMIT).count();
        eprintln!(
            "  {name:<14} p50 {:?}, max {:?}, {slow} of {} over {P999_LIMIT:?}",
            rank(kind, 0.5),
            kind[kind.len() - 1],
            kind.len()
        );
    }
    times.sort_unstable();
    let (p50, p99, p999, max) = (
        rank(&times, 0.5),
        rank(&times, 0.99),
        rank(&times, 0.999),
        times[CALLS - 1],
    );
    eprintln!(
        "latency over {CALLS} calls while {frames} frames rendered: \
         p50 {p50:?}, p99 {p99:?}, p99.9 {p999:?}, max {max:?}"
    );
    assert!(frames > 0, "the plaza rendered meanwhile");
    if cfg!(debug_assertions) {
        eprintln!("the 1 ms limit at the 99.9th percentile holds for release builds only");
    } else {
        assert!(p999 <= P999_LIMIT, "p99.9 {p999:?} is over {P999_LIMIT:?}");
    }
}
