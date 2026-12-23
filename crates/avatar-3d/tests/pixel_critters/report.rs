//! What the builder reports per critter: parts, triangles, sprite-detached
//! parts, omitted caps and bridge voxels, and the scale against the
//! robots'.

use std::time::Instant;

use avatar_3d::model::BuildOptions;
use avatar_3d::pixel_critters::{self, base, extension, Version};
use avatar_3d::robot;
use avatar_pixel_critters::Ramp;

use crate::support::{cases, models};

/// Prints, for each case, the model's `Part` count and triangles, and what
/// the builder reports; run with `--nocapture` to read it.
#[test]
fn the_builder_reports_each_critter() {
    let mut parts = Vec::new();
    let mut triangles = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let ext = extension(model);
        let detached: Vec<&str> = ext
            .detached
            .iter()
            .map(|&i| ext.anatomy[i].name.as_str())
            .collect();
        let omitted: Vec<&str> = ext
            .caps_omitted
            .iter()
            .map(|&i| ext.anatomy[i].name.as_str())
            .collect();
        println!(
            "{}\tparts {}\ttriangles {}\tdetached {:?}\tcaps omitted {:?}\tbridges {:?}",
            case.label,
            model.parts.len(),
            model.triangle_count(),
            detached,
            omitted,
            ext.bridges
        );
        parts.push(model.parts.len());
        triangles.push(model.triangle_count());
        assert!(model.triangle_count() <= 12_000, "{}", case.label);
    }
    parts.sort_unstable();
    triangles.sort_unstable();
    let (mut moving, mut omitted) = (0, 0);
    for model in models() {
        let ext = extension(model);
        moving += ext
            .anatomy
            .iter()
            .filter(|p| p.moving && !p.detached)
            .count();
        omitted += ext.caps_omitted.len();
    }
    println!(
        "joint caps: {} of {moving} attached moving parts have one",
        moving - omitted
    );
    println!(
        "parts: median {} max {}; triangles: median {} max {}",
        parts[parts.len() / 2],
        parts[parts.len() - 1],
        triangles[triangles.len() / 2],
        triangles[triangles.len() - 1]
    );
}

/// The median rest height of the corpus critters is within 5% of the
/// median of the robots the same genomes build, the rule the Wild and
/// Wild++ creature types' 3D scales were chosen by.
#[test]
fn the_corpus_stands_as_tall_as_the_robots() {
    let mut critters = Vec::new();
    let mut robots = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        if !case.label.starts_with("corpus/") {
            continue;
        }
        critters.push(model.reach_free_height());
        let robot = robot::build_with(&case.genome, BuildOptions::untextured());
        robots.push(robot.reach_free_height());
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (c, r) = (median(&mut critters), median(&mut robots));
    println!("median rest height: critters {c}, robots {r}");
    assert!((c / r - 1.0).abs() <= 0.05, "critters {c}, robots {r}");
}

/// Build time of one untextured build, for the record.
#[test]
fn a_build_takes_this_long() {
    let case = &cases()[0];
    let start = Instant::now();
    for _ in 0..4 {
        pixel_critters::build_with(&case.genome, case.version, BuildOptions::untextured());
    }
    println!("one build: {:?}", start.elapsed() / 4);
}

/// Every material is the colour the sprite paints (checked slot by slot in
/// `colours`); this reports how the sprite's body colour, the base of its
/// body ramp, compares with `avatar::identity_colour` over the corpus rows.
#[test]
fn report_the_body_ramp_against_the_identity_colour() {
    let (mut equal, mut rows, mut most) = (0, 0, 0);
    for case in cases().iter().filter(|c| c.label.starts_with("corpus/")) {
        let number = match case.version {
            Version::V1 => 1,
            Version::V2 => 2,
            Version::V3 => 3,
            Version::V4 => 4,
        };
        let identity =
            avatar::identity_colour(&case.genome[..], avatar_pixel_critters::TYPE, number)
                .expect("Pixel critters rows have an identity colour");
        let grid = pixel_critters::creature(&case.genome, case.version).grid();
        let body = grid.palette().slot_colour(base(Ramp::Body));
        let gap = [
            body.r.abs_diff(identity.r),
            body.g.abs_diff(identity.g),
            body.b.abs_diff(identity.b),
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        rows += 1;
        equal += usize::from(gap == 0);
        most = most.max(gap);
        println!("{}: body {body:?}, identity {identity:?}", case.label);
    }
    println!("the body ramp's base equals the identity colour in {equal} of {rows} rows; at most {most} apart in a channel");
}

/// The highest rest point of a model.
trait Height {
    fn reach_free_height(&self) -> f64;
}

impl Height for avatar_3d::model::Model {
    fn reach_free_height(&self) -> f64 {
        self.parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max)
    }
}
