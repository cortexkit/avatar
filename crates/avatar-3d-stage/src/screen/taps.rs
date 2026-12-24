//! Taps on Wild creatures: each group's coarse box holds its exact box, and
//! taps refined on demand answer what exact boxes worked out with every
//! frame answer, over every mood, the reactions and a plaza mixing both
//! types.

use std::time::Instant;

use avatar_3d::model::BuildOptions;
use avatar_3d::motion::{Actor, REACTIONS};
use avatar_3d_wgpu::plaza;
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::{probe_genome, Generation};

use super::*;
use crate::layout::rest_footprint;

const WIDTH: u32 = 480;
const HEIGHT: u32 = 300;

/// The Wild creature of probe genome `seed`.
fn wild(seed: u64) -> Model {
    avatar_3d::wild::build_with(
        &probe_genome(seed),
        Generation::V3,
        BuildOptions::untextured(),
    )
    .expect("the Wild creature builds")
}

/// The small robot of probe genome `seed`.
fn robot(seed: u64) -> Model {
    avatar_3d::robot::build_with(&probe_genome(seed), BuildOptions::untextured())
}

/// Wild creatures with ears, welded side arms, lobe arms and no hand for
/// hands (probe genomes 0, 1, 2 and 4) and probe genome 10, whose one-box
/// trunk claimed 1.6 times its silhouette in the plaza; then three small
/// robots.
fn cast() -> Vec<Model> {
    let mut models: Vec<Model> = [0, 1, 2, 4, 10].map(wild).into();
    models.extend([100, 101, 102].map(robot));
    models
}

/// The poses the tests try, each with a name: the whole cast in each mood,
/// and playing each reaction a quarter of the way, at its peak (or half
/// way) and three quarters of the way through.
fn pose_sets(models: &[Model]) -> Vec<(String, Vec<Pose>)> {
    let mut sets = Vec::new();
    for mood in MOODS {
        let poses = models
            .iter()
            .map(|m| Actor::new(m, mood).evaluate(1.3))
            .collect();
        sets.push((format!("{mood:?}"), poses));
    }
    for reaction in REACTIONS {
        for share in [0.25, 0.5, 0.75] {
            let poses = models
                .iter()
                .map(|m| {
                    let clip = m.motion.reaction(reaction);
                    let peak = clip.peak.filter(|_| share == 0.5);
                    let mut actor = Actor::new(m, Mood::Neutral);
                    actor.play(0.0, reaction);
                    actor.evaluate(peak.unwrap_or(share * clip.duration))
                })
                .collect();
            sets.push((format!("{reaction:?} at {share}"), poses));
        }
    }
    sets
}

#[test]
fn each_groups_coarse_box_holds_its_exact_box() {
    let models = cast();
    let shapes: Vec<Arc<HitShape>> = models.iter().map(HitShape::of).collect();
    let mut groups = 0;
    for (name, poses) in pose_sets(&models) {
        for ((model, shape), pose) in models.iter().zip(&shapes).zip(&poses) {
            let skins = frame::skin_matrices(model, pose);
            for group in &shape.groups {
                let (coarse, exact) = (group.coarse(&skins), group.exact(&skins));
                for k in 0..3 {
                    assert!(
                        coarse.lo[k] <= exact.lo[k] && exact.hi[k] <= coarse.hi[k],
                        "{name}: {coarse:?} does not hold {exact:?}"
                    );
                }
                groups += 1;
            }
        }
    }
    // Only the Wild creatures have groups; the robots keep part boxes.
    assert!(shapes[5..].iter().all(|s| s.groups.is_empty()));
    assert!(groups > 1000, "{groups} groups checked");
}

/// A cast laid out in a plaza of `WIDTH` × `HEIGHT`: the projection, and
/// where each creature stands.
fn laid_out(models: &[Model]) -> (Projection, Vec<[f64; 3]>) {
    let prints: Vec<_> = models.iter().map(rest_footprint).collect();
    let placed = plaza::layout(&prints, WIDTH, HEIGHT);
    let projection = Projection {
        view: placed.view,
        width_px: WIDTH,
        height_px: HEIGHT,
        scale: 1.0,
    };
    (projection, placed.offsets)
}

impl Screen {
    /// The key a tap finds against the outlines as published, without
    /// refining any group's coarse outline.
    fn tap_coarse(&self, x: f64, y: f64) -> Option<&str> {
        self.outlines
            .iter()
            .filter(|o| contains(&o.hull, [x, y], self.borders[o.key]))
            .min_by(|a, b| a.near.total_cmp(&b.near))
            .map(|o| self.keys[o.key].as_str())
    }
}

#[test]
fn taps_refined_on_demand_answer_as_exact_boxes_every_frame_do() {
    let models = cast();
    let shapes: Vec<Arc<HitShape>> = models.iter().map(HitShape::of).collect();
    let (projection, offsets) = laid_out(&models);
    let keys: Vec<String> = (0..models.len()).map(|i| format!("k{i}")).collect();
    let (mut taps, mut hits, mut refined, mut coarse_wrong) = (0, 0, 0, 0);
    for (name, poses) in pose_sets(&models) {
        let drawn: Vec<Drawn<'_>> = (0..models.len())
            .map(|i| Drawn {
                key: &keys[i],
                robot: &models[i],
                shape: &shapes[i],
                pose: &poses[i],
                offset: offsets[i],
            })
            .collect();
        let on_tap = Screen::of(&projection, &drawn);
        let now = Screen::with(&projection, &drawn, Refine::Now);
        assert_eq!(on_tap.anchors, now.anchors);
        for y in (0..HEIGHT).step_by(3) {
            for x in (0..WIDTH).step_by(3) {
                let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let exact = now.tap(x, y);
                assert_eq!(on_tap.tap(x, y), exact, "{name} at {x}, {y}");
                taps += 1;
                hits += usize::from(exact.is_some());
                coarse_wrong += usize::from(on_tap.tap_coarse(x, y) != exact);
            }
        }
        refined += on_tap
            .posed
            .iter()
            .flat_map(|p| &p.exact)
            .filter(|e| e.get().is_some())
            .count();
    }
    // The taps found creatures, and the coarse outlines alone would have
    // answered some of them otherwise, so the refinement was tested.
    assert!(
        hits > 10_000 && refined > 100 && coarse_wrong > 0,
        "{taps} taps, {hits} hits, {refined} groups refined, {coarse_wrong} coarse answers wrong"
    );
}

#[test]
#[ignore = "prints timings; run with --release"]
fn the_tap_outlines_of_the_mixed_plaza_cost_this_per_frame() {
    let models: Vec<Model> = (0..21).flat_map(|i| [wild(i), robot(100 + i)]).collect();
    let shapes: Vec<Arc<HitShape>> = models.iter().map(HitShape::of).collect();
    let prints: Vec<_> = models.iter().map(rest_footprint).collect();
    let placed = plaza::layout(&prints, 1600, 1000);
    let projection = Projection {
        view: placed.view,
        width_px: 1600,
        height_px: 1000,
        scale: 1.0,
    };
    let poses: Vec<Pose> = models
        .iter()
        .map(|m| Actor::new(m, Mood::Neutral).evaluate(1.3))
        .collect();
    let keys: Vec<String> = (0..42).map(|i| format!("k{i}")).collect();
    for (name, wild_ones) in [("21 Wild creatures", 0), ("21 small robots", 1)] {
        let drawn: Vec<Drawn<'_>> = (0..42)
            .filter(|i| i % 2 == wild_ones)
            .map(|i| Drawn {
                key: &keys[i],
                robot: &models[i],
                shape: &shapes[i],
                pose: &poses[i],
                offset: placed.offsets[i],
            })
            .collect();
        let runs = 200;
        let start = Instant::now();
        let mut outlines = 0;
        for _ in 0..runs {
            outlines = Screen::of(&projection, &drawn).outlines.len();
        }
        let frame = start.elapsed().as_secs_f64() / f64::from(runs);
        let screen = Screen::of(&projection, &drawn);
        let start = Instant::now();
        let mut found = 0;
        for y in (0..1000).step_by(10) {
            for x in (0..1600).step_by(10) {
                found += usize::from(screen.tap(f64::from(x), f64::from(y)).is_some());
            }
        }
        let tap = start.elapsed().as_secs_f64() / 16_000.0;
        eprintln!(
            "{name}: {:.3} ms of screen data per frame, {outlines} outlines; \
             a tap {:.2} us on average over 16,000, {found} hits",
            frame * 1e3,
            tap * 1e6
        );
    }
}
