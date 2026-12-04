//! Wild creatures drawn by the wgpu renderer: taps on a posed Wild creature
//! cover what it draws without claiming much more or its neighbours, in the
//! mixed plaza of 42; and how long a Wild creature shown alone takes from
//! entering the cast to its first framed frame.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Reaction, Rest};
use avatar_3d_stage::{
    rest_footprint, Alpha, Background, BuildMode, BuildRequest, Builder, CreatureBuilder,
    CreatureSpec, Event, Footprint, Image, LayoutRequest, Plaza, Stage, StageOptions, StageView,
    WgpuRenderer, WILD,
};
use avatar_3d_wgpu::plaza;
use avatar_small_robots::GENOME_LEN;
use avatar_svg::wild::{probe_genome, Generation};

use crate::{drawn, renderer, TICK};

/// The mixed plaza's frame.
const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;

/// The Wild creatures whose taps are tested, each in the mixed plaza:
/// probe genomes 0 to 20.
const TAPPED: [&str; 21] = [
    "w0", "w1", "w2", "w3", "w4", "w5", "w6", "w7", "w8", "w9", "w10", "w11", "w12", "w13", "w14",
    "w15", "w16", "w17", "w18", "w19", "w20",
];

/// The mixed cast of 42: Wild creatures of probe genomes 0 to 20 and small
/// robots of probe genomes 100 to 120, alternating.
fn mixed_cast() -> Vec<CreatureSpec> {
    (0..21)
        .flat_map(|i| {
            [
                CreatureSpec::wild(format!("w{i}"), probe_genome(i).to_vec(), 3),
                CreatureSpec::small_robot(format!("r{i}"), probe_genome(100 + i).to_vec()),
            ]
        })
        .collect()
}

/// The untextured creature a row builds.
fn untextured(spec: &CreatureSpec) -> Model {
    let genome: &[u8; GENOME_LEN] = spec.genome.as_slice().try_into().expect("a full genome");
    if spec.avatar_type == WILD {
        avatar_3d::wild::build_with(genome, Generation::V3, BuildOptions::untextured())
            .expect("the Wild creature builds")
    } else {
        avatar_3d::robot::build_with(genome, BuildOptions::untextured())
    }
}

/// The stage's own builder, but placing every creature where one plaza
/// layout of the whole mixed cast places it, whatever cast a layout job
/// holds: a stage of one of them draws it where the whole cast's stage
/// does, through the same camera.
struct Fixed {
    places: HashMap<String, [f64; 3]>,
    plaza: Plaza,
}

impl Builder for Fixed {
    fn build(&self, request: &BuildRequest<'_>) -> Model {
        CreatureBuilder.build(request)
    }

    fn layout(&self, request: &LayoutRequest<'_>) -> Plaza {
        let offsets = request
            .robots
            .iter()
            .map(|(key, _)| self.places[key])
            .collect();
        Plaza {
            offsets,
            ..self.plaza.clone()
        }
    }
}

/// A stage of `cast` over a transparent background without shadows,
/// building inline and placing the creatures as `fixed` does; `None`
/// without an adapter.
fn plaza_stage(cast: &[CreatureSpec], fixed: &Arc<Fixed>) -> Option<Stage<WgpuRenderer>> {
    let renderer = renderer(Background::Transparent, Alpha::Straight)?.without_shadows();
    let options = StageOptions {
        build: BuildMode::Inline,
        build_threads: 1,
    };
    let builder = Arc::clone(fixed) as Arc<dyn Builder>;
    let stage =
        Stage::with_builder(renderer, WIDTH, HEIGHT, 1.0, options, builder).expect("a valid scale");
    stage.set_creatures(cast);
    Some(stage)
}

/// Renders each stage at `t`, and returns their images.
fn render_all(stages: &[&Stage<WgpuRenderer>], t: f64) -> Vec<Image> {
    stages.iter().map(|s| drawn(s.render_to_image(t))).collect()
}

/// What the taps of one frame of the tapped creature give.
struct Taps {
    /// Pixels the creature alone draws, with any alpha.
    silhouette: usize,
    /// Of those, the pixels whose centre a tap finds it at.
    hit: usize,
    /// Pixels whose centre a tap finds it at, over the whole frame.
    claimed: usize,
}

/// Taps every pixel's centre of a frame of `stage`, which shows the
/// creature `tapped` alone, against `image`, that frame.
fn taps(stage: &Stage<WgpuRenderer>, image: &Image, tapped: &str) -> Taps {
    let mut taps = Taps {
        silhouette: 0,
        hit: 0,
        claimed: 0,
    };
    for y in 0..image.height {
        for x in 0..image.width {
            let inside = image.pixels[4 * (y * image.width + x) as usize + 3] > 0;
            let found =
                stage.hit(f64::from(x) + 0.5, f64::from(y) + 0.5).as_deref() == Some(tapped);
            taps.silhouette += usize::from(inside);
            taps.hit += usize::from(inside && found);
            taps.claimed += usize::from(found);
        }
    }
    taps
}

/// The screen box `[x0, y0, x1, y1]` of a footprint placed at `offset`.
fn screen_box(plaza: &Plaza, print: &Footprint, offset: [f64; 3]) -> [f64; 4] {
    let mut r = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in &print.vertices {
        let p = [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]];
        let [x, y] = plaza
            .view
            .to_screen(p, plaza.width, plaza.height)
            .expect("in front of the camera");
        r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
    }
    r
}

#[test]
#[ignore = "needs a GPU adapter"]
fn taps_cover_a_posed_wild_creature_and_leave_its_neighbours_theirs() {
    let cast = mixed_cast();
    let prints: Vec<Footprint> = cast
        .iter()
        .map(|spec| rest_footprint(&untextured(spec)))
        .collect();
    let laid_out = plaza::layout(&prints, WIDTH, HEIGHT);
    assert_eq!(plaza::clashes(&laid_out, &prints), []);
    let places: HashMap<String, [f64; 3]> = cast
        .iter()
        .zip(&laid_out.offsets)
        .map(|(spec, offset)| (spec.key.clone(), *offset))
        .collect();
    let fixed = Arc::new(Fixed {
        places,
        plaza: laid_out.clone(),
    });
    let mut failures = Vec::new();
    for tapped in TAPPED {
        let Some(failed) = check_taps(&cast, &prints, &fixed, tapped) else {
            return;
        };
        failures.extend(failed);
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Checks the taps of Wild creature `tapped` of the mixed `cast`, whose
/// rest footprints are `prints`, placed as `fixed` places it, at rest, at
/// ask's peak and at done's apex. Returns what failed, or `None` without an
/// adapter.
fn check_taps(
    cast: &[CreatureSpec],
    prints: &[Footprint],
    fixed: &Arc<Fixed>,
    tapped: &str,
) -> Option<Vec<String>> {
    let laid_out = &fixed.plaza;
    let spec = cast.iter().find(|s| s.key == tapped).unwrap().clone();
    let alone = plaza_stage(std::slice::from_ref(&spec), fixed)?;
    let whole = plaza_stage(cast, fixed)?;
    let mut failures = Vec::new();

    // The neighbours: every creature whose box on screen comes within a
    // quarter of the tapped creature's width of the tapped creature's.
    let at = cast.iter().position(|s| s.key == tapped).unwrap();
    let own = screen_box(laid_out, &prints[at], laid_out.offsets[at]);
    let margin = 0.25 * (own[2] - own[0]);
    let near = [
        own[0] - margin,
        own[1] - margin,
        own[2] + margin,
        own[3] + margin,
    ];
    let neighbours: Vec<&str> = cast
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != at)
        .filter(|(i, _)| {
            let b = screen_box(laid_out, &prints[*i], laid_out.offsets[*i]);
            b[0] < near[2] && near[0] < b[2] && b[1] < near[3] && near[1] < b[3]
        })
        .map(|(_, s)| s.key.as_str())
        .collect();
    eprintln!("{tapped}'s neighbours: {neighbours:?}");
    if neighbours.is_empty() {
        failures.push(format!("{tapped} has no neighbours"));
    }

    let mut t = 10.0;
    for _ in 0..2 {
        t += TICK;
        render_all(&[&alone, &whole], t);
    }
    let ready = |stage: &Stage<WgpuRenderer>| {
        stage
            .events()
            .iter()
            .filter(|e| matches!(e, Event::Ready { .. }))
            .count()
    };
    assert_eq!(
        (ready(&alone), ready(&whole)),
        (1, 42),
        "every creature is drawn"
    );

    // At rest, held at ask's peak and held at done's apex: each pose is
    // reached by the same commands at the same times on both stages.
    let model = untextured(&spec);
    let peak = |r: Reaction| {
        let clip = model.motion.reaction(r);
        clip.peak.expect("the reaction has a peak")
    };
    let poses: [(&str, Option<Reaction>); 3] = [
        ("rest", None),
        ("ask's peak", Some(Reaction::Ask)),
        ("done's apex", Some(Reaction::Done)),
    ];
    for (name, reaction) in poses {
        for stage in [&alone, &whole] {
            match reaction {
                None => stage.settle_instantly(tapped, Rest::Awake),
                Some(r) => stage.play(tapped, r),
            }
        }
        // The frame that takes the command, then on to the pose in steps
        // the clock takes whole.
        t += 1.0;
        let mut images = render_all(&[&alone, &whole], t);
        if let Some(r) = reaction {
            let end = t + peak(r);
            while t < end {
                t = (t + 0.2).min(end);
                images = render_all(&[&alone, &whole], t);
            }
        } else {
            t += TICK;
            images = render_all(&[&alone, &whole], t);
        }
        let found = taps(&alone, &images[0], tapped);
        let covered = found.hit as f64 / found.silhouette as f64;
        let claimed = found.claimed as f64 / found.silhouette as f64;
        eprintln!(
            "{tapped} at {name}: {} silhouette pixels, {covered:.4} of them hit, \
             boxes claim {claimed:.3} times as many",
            found.silhouette
        );
        if found.silhouette < 1000 {
            failures.push(format!(
                "{tapped} at {name}: shows {} pixels",
                found.silhouette
            ));
        }
        if covered < 0.99 {
            failures.push(format!(
                "{tapped} at {name}: {covered} of the silhouette hit"
            ));
        }
        if claimed > 1.5 {
            failures.push(format!(
                "{tapped} at {name}: the boxes claim {claimed} times the silhouette"
            ));
        }

        // A tap at each neighbour's face, which the plaza keeps clear of
        // the creatures in front of it, finds that neighbour.
        let anchors = whole.anchors();
        for key in &neighbours {
            let face = anchors
                .iter()
                .find(|a| a.key == *key && a.name == "face")
                .unwrap_or_else(|| panic!("{key}'s face anchor"));
            let hit = whole.hit(face.x, face.y);
            if hit.as_deref() != Some(*key) {
                failures.push(format!(
                    "{tapped} at {name}: a tap at {key}'s face finds {hit:?}"
                ));
            }
        }
    }
    Some(failures)
}

/// The Wild creatures whose entry the timing below measures: probe genomes
/// 0 to 15.
const ENTERING: u64 = 16;

#[test]
#[ignore = "needs a GPU adapter; prints timings, best run with --release on the host's GPU"]
fn a_wild_creature_alone_is_framed_once_its_build_lands() {
    let Some(renderer) = renderer(Background::Transparent, Alpha::Straight) else {
        return;
    };
    eprintln!("adapter: {:?}", renderer.adapter());
    let options = StageOptions {
        build: BuildMode::Workers,
        ..StageOptions::default()
    };
    let stage = Stage::new(renderer, 288, 288, 1.0, options).expect("a valid scale");
    let mut t = 10.0;
    let mut entries = Vec::new();
    // The longest render call, with the creature being waited for and how
    // many calls into the wait it came.
    let mut longest = (Duration::ZERO, 0, 0);
    for seed in 0..ENTERING {
        let key = format!("w{seed}");
        let entered = Instant::now();
        stage.set_creatures(&[CreatureSpec::wild(
            key.clone(),
            probe_genome(seed).to_vec(),
            3,
        )]);
        stage.set_view(StageView::Stage { key: key.clone() });
        let mut framed = None;
        for call_index in 0..100_000 {
            t += TICK;
            let call = Instant::now();
            drawn(stage.render_to_image(t));
            let took = call.elapsed();
            if took > longest.0 {
                longest = (took, seed, call_index);
            }
            if stage
                .events()
                .iter()
                .any(|e| matches!(e, Event::Ready { key: k, .. } if *k == key))
            {
                framed = Some((entered.elapsed(), took));
                break;
            }
            // Frames come at most every millisecond, so the wait is
            // measured to about that.
            std::thread::sleep(Duration::from_millis(1));
        }
        let (framed, took) = framed.unwrap_or_else(|| panic!("{key} framed"));
        eprintln!(
            "probe/{seed}: framed {:.1} ms after entering; that render call took {:.2} ms",
            framed.as_secs_f64() * 1e3,
            took.as_secs_f64() * 1e3
        );
        entries.push(framed);
    }
    entries.sort_unstable();
    eprintln!(
        "{ENTERING} Wild creatures entering alone: median {:.1} ms, worst {:.1} ms to the first \
         framed frame; the longest render call meanwhile took {:.2} ms, call {} of the wait \
         for probe/{}",
        entries[entries.len() / 2].as_secs_f64() * 1e3,
        entries[entries.len() - 1].as_secs_f64() * 1e3,
        longest.0.as_secs_f64() * 1e3,
        longest.2,
        longest.1
    );
}
