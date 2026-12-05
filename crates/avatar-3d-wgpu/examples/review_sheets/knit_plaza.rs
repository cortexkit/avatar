//! The knit finish's cost on the GPU, measured before any knitted creature
//! exists: the GPU frame time of a plaza of 42 small robots, and of a
//! proxy plaza of the same 42 robots in the same places and poses with
//! every part that gives no light knitted and drawn with full stitches.
//!
//! - The robots are genomes 0 to 41 of the plaza's seed, placed as the
//!   plaza sheet places its robots, each reacting every 4 s out of step,
//!   as the `numbers` module's plaza does.
//! - A proxy part's knit coordinates come from its rest geometry: its
//!   angle round the part's vertical axis (through the middle of its
//!   bounds), its row down from its top, and the circle through it, with
//!   16 rows over the robot's rest height, so the rows are large enough on
//!   screen for the stitches to be drawn everywhere. Every material that
//!   gives no light is knitted, in its own colour with a stripe every
//!   third row.
//! - The robots' plaza and the proxy at knit detail sizes 0 (plain
//!   yarn), 80 (the grooves' tier) and 256 (the stitches' tier) each draw
//!   every frame's poses in turn, so a change in the GPU's clocks falls
//!   on all four alike, over three runs. The GPU's clocks change while it
//!   runs, so the medians and 95th percentiles of the scene pass over all
//!   runs mix clock states; each proxy's cost is the median and 95th
//!   percentile of its frame time over the robots' in the same frame.

use std::f64::consts::PI;

use avatar_3d::mesh::KnitCoord;
use avatar_3d::model::{Columns, Decrease, Emission, KnitRow, Model, Yarn, YarnTones};
use avatar_3d::motion::{Actor, Pose};
use avatar_3d::robot::build;
use avatar_3d_wgpu::view::View;
use avatar_3d_wgpu::{Background, GpuRobot, Item, RenderError, Renderer, Scene};
use avatar_small_robots::Rgb;
use avatar_svg::wild::math;

use crate::numbers::{median_p95, ms, plaza_actor, PLAZA_FRAMES, STEP};
use crate::{genome, place_plaza, BACKGROUND, PLAZA_SEED, PLAZA_SIZE};

/// Creatures in each plaza: a full plaza of knitted toys, which the knit
/// finish's cost is judged on, has 42.
const CREATURES: u64 = 42;
/// Knitted rows over a robot's rest height.
const ROWS_PER_HEIGHT: f64 = 16.0;
/// The knit detail size the proxy is drawn at: the stitches' tier.
const DETAIL: f64 = 256.0;
/// How many times each plaza is measured, in turn.
const RUNS: usize = 3;
/// The proxy's stripe yarn.
const STRIPE: Rgb = Rgb {
    r: 0xf0,
    g: 0xe6,
    b: 0xd2,
};

/// A yarn's tones from its plain colour: the lit leg lighter, the shaded
/// leg a little darker, the gaps and the deep tone much darker.
fn tones(base: Rgb) -> YarnTones {
    let toward = |c: Rgb, k: f64, to: f64| {
        let f = |v: u8| (f64::from(v) + (to - f64::from(v)) * k).round() as u8;
        Rgb {
            r: f(c.r),
            g: f(c.g),
            b: f(c.b),
        }
    };
    YarnTones {
        base,
        mid: toward(base, 0.12, 0.0),
        lit: toward(base, 0.15, 255.0),
        gap: toward(base, 0.45, 0.0),
        deep: toward(base, 0.38, 0.0),
    }
}

/// `robot` with every part whose material gives no light knitted: knit
/// coordinates from the part's rest geometry, and a striped yarn of
/// `rows` rows on each such material.
fn knitted(robot: &Model) -> Model {
    let mut model = robot.clone();
    let row = model.motion.height / ROWS_PER_HEIGHT;
    let mut rows = 1;
    let materials = &model.materials;
    for part in &mut model.parts {
        if materials[part.material].emission != Emission::None || part.mesh.pixel_finish.is_some() {
            continue;
        }
        let p = &part.mesh.positions;
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for q in p {
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        let centre = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[2] + hi[2])];
        let knit = p
            .iter()
            .map(|q| {
                let (dx, dz) = (q[0] - centre[0], q[2] - centre[1]);
                KnitCoord {
                    angle: math::atan2(dx, dz) / (2.0 * PI) + 0.5,
                    row: (hi[1] - q[1]) / row,
                    perimeter: 2.0 * PI * (dx * dx + dz * dz).sqrt() / row,
                }
            })
            .collect();
        rows = rows.max(((hi[1] - lo[1]) / row).ceil() as usize + 1);
        part.mesh.knit = Some(knit);
    }
    let table: Vec<KnitRow> = (0..rows)
        .map(|k| KnitRow {
            yarn: usize::from(k % 3 == 1),
            decrease: Decrease::None,
        })
        .collect();
    for material in &mut model.materials {
        if material.emission == Emission::None {
            let yarn = Yarn::new(
                vec![tones(material.base), tones(STRIPE)],
                table.clone(),
                Columns::Rounds {
                    front: 8,
                    drift: 0.1,
                },
            );
            *material = material.clone().with_yarn(yarn);
        }
    }
    model
}

/// One way of drawing the plaza: its models, uploaded as its GPU robots,
/// at a knit detail size.
struct Variant<'a> {
    models: &'a [Model],
    gpus: &'a [GpuRobot],
    detail: f64,
}

/// The GPU times of each variant's measured frames. The robots (`robots`,
/// whose skeletons every variant's models share) stand at `offsets`, seen
/// through `view`, each reacting as the `numbers` module's plaza robots
/// do. Each frame's poses are drawn by every variant in turn before the
/// next frame, starting with a different one each frame, so a change in
/// the GPU's clocks falls on all of them alike.
fn gpu_times(
    renderer: &Renderer,
    robots: &[Model],
    variants: &[Variant<'_>],
    offsets: &[[f64; 3]],
    view: View,
) -> Result<Vec<Vec<f64>>, RenderError> {
    let (warmup, measured) = PLAZA_FRAMES;
    let until = (warmup + measured) as f64 * STEP;
    let actors: Vec<Actor<'_>> = robots
        .iter()
        .enumerate()
        .map(|(i, m)| plaza_actor(m, i, until))
        .collect();
    let (width, height) = PLAZA_SIZE;
    let mut times = vec![Vec::with_capacity(measured); variants.len()];
    for f in 0..warmup + measured {
        let t = f as f64 * STEP;
        let poses: Vec<Pose> = actors.iter().map(|a| a.evaluate(t)).collect();
        // Each frame starts with the next variant, so none is always
        // drawn first.
        for j in 0..variants.len() {
            let i = (j + f) % variants.len();
            let variant = &variants[i];
            let items: Vec<Item<'_>> = variant
                .models
                .iter()
                .zip(variant.gpus)
                .zip(&poses)
                .zip(offsets)
                .map(|(((robot, gpu), pose), offset)| Item {
                    robot,
                    gpu,
                    pose,
                    offset: *offset,
                    knit_detail_px: variant.detail,
                })
                .collect();
            let scene = Scene {
                view,
                width,
                height,
                background: Background::Opaque(BACKGROUND),
                shadows: true,
                items: &items,
            };
            let gpu = renderer.draw(&scene).wait()?;
            if f >= warmup {
                times[i].extend(gpu);
            }
        }
    }
    Ok(times)
}

/// Measures and prints both plazas' GPU frame times and their ratio.
pub fn run(renderer: &Renderer) -> Result<(), RenderError> {
    let info = renderer.adapter();
    println!(
        "knit plaza: {} on {:?}; timestamp queries {}",
        info.name,
        info.backend,
        if renderer.timestamps() { "on" } else { "off" }
    );
    if !renderer.timestamps() {
        println!("knit plaza: no timestamp queries, so no GPU frame times");
        return Ok(());
    }
    let robots: Vec<Model> = (0..CREATURES)
        .map(|i| build(&genome(PLAZA_SEED, i)))
        .collect();
    let proxies: Vec<Model> = robots.iter().map(knitted).collect();
    let (_, placed) = place_plaza(&robots);
    let robot_gpus: Vec<GpuRobot> = robots.iter().map(|r| renderer.upload(r)).collect();
    let proxy_gpus: Vec<GpuRobot> = proxies.iter().map(|r| renderer.upload(r)).collect();
    renderer.finish_uploads()?;

    let triangles = |models: &[Model], knit: bool| -> usize {
        models
            .iter()
            .flat_map(|m| &m.parts)
            .filter(|p| !knit || p.mesh.knit.is_some())
            .map(|p| p.mesh.triangles.len())
            .sum()
    };
    // Pixels a model unit at the plaza's target, and so a proxy row's
    // height on screen for a robot of median height.
    let d = [0, 1, 2].map(|k| placed.view.eye[k] - placed.view.target[k]);
    let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let per_unit = f64::from(PLAZA_SIZE.1)
        / (2.0 * distance * math::tan(0.5 * placed.view.fov_y_degrees.to_radians()));
    let mut heights: Vec<f64> = robots.iter().map(|r| r.motion.height).collect();
    heights.sort_by(f64::total_cmp);
    let median_height = heights[heights.len() / 2];
    println!(
        "knit plaza: {CREATURES} robots of seed {PLAZA_SEED} in a {} x {} frame, {} triangles, {} of them knitted in the proxy",
        PLAZA_SIZE.0,
        PLAZA_SIZE.1,
        triangles(&robots, false),
        triangles(&proxies, true)
    );
    println!(
        "knit plaza: a robot of median height is about {:.0} px tall at the plaza's target, and a proxy row {:.1} px; the proxy is drawn at knit detail {DETAIL}",
        median_height * per_unit,
        median_height / ROWS_PER_HEIGHT * per_unit
    );

    // The robots, then the proxy in plain yarn, in the grooves' tier and
    // in the stitches' tier, frame by frame.
    let details = [0.0, 80.0, DETAIL];
    let mut variants = vec![Variant {
        models: &robots,
        gpus: &robot_gpus,
        detail: 0.0,
    }];
    variants.extend(details.iter().map(|&detail| Variant {
        models: &proxies,
        gpus: &proxy_gpus,
        detail,
    }));
    let mut all = vec![Vec::new(); variants.len()];
    for run in 0..RUNS {
        eprintln!("knit plaza: run {} of {RUNS}", run + 1);
        let times = gpu_times(renderer, &robots, &variants, &placed.offsets, placed.view)?;
        let medians: Vec<String> = times.iter().map(|t| ms(median_p95(t).0)).collect();
        println!(
            "knit plaza: run {}: medians of the robots, then the proxy at detail 0, 80 and {DETAIL}: {}",
            run + 1,
            medians.join(", ")
        );
        for (all, times) in all.iter_mut().zip(times) {
            all.extend(times);
        }
    }
    let (pm, pp) = median_p95(&all[0]);
    println!(
        "knit plaza: GPU frame time over {} frames each: robots median {}, p95 {}",
        all[0].len(),
        ms(pm),
        ms(pp)
    );
    for (times, detail) in all[1..].iter().zip(details) {
        let (km, kp) = median_p95(times);
        // Each frame's time over the robots' in the same frame, drawn at
        // the same clocks.
        let ratios: Vec<f64> = times.iter().zip(&all[0]).map(|(k, p)| k / p).collect();
        let (rm, rp) = median_p95(&ratios);
        println!(
            "knit plaza: knitted proxy at detail {detail}: median {}, p95 {}; over the robots frame by frame {rm:.2}x at the median, {rp:.2}x at p95",
            ms(km),
            ms(kp),
        );
    }
    Ok(())
}
