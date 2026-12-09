//! What one frame of a turn into the fitted view (`Stage::turn_in`) costs
//! the render thread, measured on this machine: the picture fit turned to a
//! new yaw ([`PictureFit::turned`]: the rest vertices posed, their
//! silhouette and the reach's along the turned bearing, and their margins)
//! and the camera placed from it ([`PictureFit::fit_within`]).
//!
//! ```text
//! cargo run --release -p cortexkit-avatar-3d-stage --example turn_in_cost
//! ```
//!
//! The creatures are three small robots (seeds 5, 1001 and 1546 of the
//! stage tests' genomes) and three Wild creatures at version 3 (probe
//! genomes 4, 17 and 33), untextured. Each is fitted to its picture once
//! ([`picture_fit`]); the fit turned to its own type's yaw is checked to be
//! that fit, bit for bit. Then it is turned to 50 yaws from 0 to its own,
//! eight times over, and each turn and each placement is timed. It prints,
//! for each creature, its rest vertices, how long posing them takes, and
//! the median of the turns and of the placements in milliseconds. Build it
//! with `--release`.

use std::time::Instant;

use avatar_3d::model::camera::AZIMUTH;
use avatar_3d::model::fit::{rest_points, PictureFit, Square};
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d_stage::{picture_fit, WILD_AZIMUTH};
use avatar_svg::wild::{probe_genome, Generation, GENOME_LEN};

/// The yaws each creature is turned to, from 0 to its own.
const YAWS: u32 = 50;

/// How many times each yaw is timed.
const RUNS: u32 = 8;

/// The stage tests' genome of `seed`, by xorshift.
fn genome(seed: u32) -> [u8; GENOME_LEN] {
    let mut x = seed.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15) | 1;
    std::array::from_fn(|_| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        (x >> 24) as u8
    })
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Times `model`'s fit turned to yaws from 0 to `own`, its own type's yaw,
/// and prints what it found under `name`.
fn measure(name: &str, model: &Model, own: f64) {
    let fit: PictureFit = picture_fit(model).expect("the creature has a picture");
    assert_eq!(
        fit.turned(model, own),
        fit,
        "{name}: turned to its own yaw, the fit is the fit at rest"
    );
    let start = Instant::now();
    let points = rest_points(model);
    let posing = start.elapsed().as_secs_f64();
    // A 240-pixel square in a 400 by 600 frame, as a phone shows it.
    let square = Square {
        x: 80.0,
        y: 300.0,
        edge: 240.0,
    };
    let (mut turns, mut placements) = (Vec::new(), Vec::new());
    for run in 0..YAWS * RUNS {
        let yaw = own * f64::from(run % YAWS) / f64::from(YAWS - 1);
        let start = Instant::now();
        let turned = fit.turned(model, yaw);
        let turning = start.elapsed().as_secs_f64();
        let fitted = turned.fit_within(400.0, 600.0, square, Some(240));
        let placing = start.elapsed().as_secs_f64() - turning;
        assert!(fitted.is_some(), "{name} fits from {yaw}");
        turns.push(turning);
        placements.push(placing);
    }
    println!(
        "{name}: {} rest vertices, posed in {:.3} ms; per frame: turned {:.3} ms, \
         placed {:.4} ms",
        points.len(),
        posing * 1e3,
        median(turns) * 1e3,
        median(placements) * 1e3,
    );
}

fn main() {
    let untextured = BuildOptions::untextured();
    for seed in [5, 1001, 1546] {
        let robot = avatar_3d::robot::build_with(&genome(seed), untextured);
        measure(&format!("robot {seed}"), &robot, AZIMUTH);
    }
    for seed in [4, 17, 33] {
        let wild = avatar_3d::wild::build_with(&probe_genome(seed), Generation::V3, untextured)
            .expect("the Wild creature builds");
        measure(&format!("Wild {seed}"), &wild, WILD_AZIMUTH);
    }
}
