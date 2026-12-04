//! The 3D creature is the 2D creature of its row: its body is the colour
//! the 2D fills it with, and it stands as tall as the robots the same
//! genomes build.

use avatar_3d::model::BuildOptions;
use avatar_3d::robot;
use avatar_3d::wild_plus::{self, SCALE};
use avatar_wild_plus::Version;

use crate::support::{cases, corpus, median, models, with_scheme};

/// The body's material is the colour the 2D drawing fills the body with,
/// and every part's is its shape's 2D colour: the 3D creature is the same
/// individual as its 2D drawing.
#[test]
fn the_body_is_its_2d_fill() {
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        assert_eq!(
            model.materials[model.parts[0].material].base,
            layout.colours().body,
            "{}",
            case.label
        );
        // Each opaque filled shape's part takes the shape's fill.
        let shape = wild_plus::shape(&layout, &wild_plus::Depth::new(&case.genome))
            .expect("every case builds");
        let ext = wild_plus::extension(model);
        for (b, chain) in shape.parts.iter().zip(&ext.chains) {
            let lp = &layout.parts()[b.layout];
            for (piece, &part) in b.pieces.iter().zip(&chain.parts) {
                let s = &lp.shapes[piece.shape];
                let line = matches!(s.geometry, avatar_wild_plus::layout::Geometry::Line(_));
                if let (Some(fill), false, true) = (s.fill, line, s.opacity == 1.0) {
                    let base = model.materials[model.parts[part].material].base;
                    assert_eq!(base, fill, "{} {}", case.label, model.parts[part].name);
                }
            }
        }
    }
}

/// How the 2D body fill compares with `avatar::identity_colour`, over the
/// corpus and 64 probe genomes at both versions, both colour schemes at
/// version 2: how often they differ, by how much at most (the largest
/// difference in one channel), and whether any colour the 2D drawing
/// fills a mass or a part with is the identity colour. It reports and
/// asserts nothing.
#[test]
fn report_the_body_fill_against_the_identity_colour() {
    let mut genomes: Vec<(String, Box<[u8; avatar_svg::wild::GENOME_LEN]>, Version)> = corpus()
        .into_iter()
        .map(|(id, v, g)| (format!("corpus/{id}"), g, v))
        .collect();
    for seed in 0..64 {
        let g = avatar_svg::wild::probe_genome(seed);
        genomes.push((format!("probe/{seed}"), Box::new(g), Version::V1));
        for tog in [false, true] {
            genomes.push((
                format!("probe/{seed}/{tog}"),
                with_scheme(&g, tog),
                Version::V2,
            ));
        }
    }
    let (mut differ, mut largest, mut used) = (0, 0, Vec::new());
    for (label, genome, version) in &genomes {
        let layout = avatar_wild_plus::Layout::from_genome(genome, *version);
        let number = if *version == Version::V1 { 1 } else { 2 };
        let identity = avatar::identity_colour(&genome[..], avatar::WILD_PLUS, number)
            .expect("Wild++ is known");
        let body = layout.colours().body;
        if body != identity {
            differ += 1;
            let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
            largest = largest
                .max(d(body.r, identity.r))
                .max(d(body.g, identity.g))
                .max(d(body.b, identity.b));
        }
        let c = layout.colours();
        let fills = [c.body, c.torso, c.belly].into_iter().chain(
            layout
                .parts()
                .iter()
                .flat_map(|p| p.shapes.iter().filter_map(|s| s.fill)),
        );
        if fills.into_iter().any(|f| f == identity) {
            used.push(label.clone());
        }
    }
    println!(
        "2D body fill differs from the identity colour in {differ} of {} rows, by at most {largest} in a channel; rows whose drawing fills something with the identity colour: {} {used:?}",
        genomes.len(),
        used.len()
    );
}

/// The median rest height of the corpus creatures is within 5% of the
/// median of the robots the same genomes build.
#[test]
fn the_corpus_stands_as_tall_as_the_robots() {
    let top = |model: &avatar_3d::model::Model| {
        model
            .parts
            .iter()
            .flat_map(|p| p.mesh.positions.iter())
            .map(|p| p[1])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (mut ours, mut robots) = (Vec::new(), Vec::new());
    for (_, version, genome) in corpus().into_iter().filter(|(_, v, _)| *v == Version::V1) {
        let model = wild_plus::build_with(&genome, version, BuildOptions::untextured())
            .expect("the corpus builds");
        ours.push(top(&model));
        robots.push(top(&robot::build_with(&genome, BuildOptions::untextured())));
    }
    let (ours, robots) = (median(ours), median(robots));
    println!("median height {ours} (scale {SCALE}), robots' {robots}");
    assert!(
        (ours / robots - 1.0).abs() <= 0.05,
        "{ours} against {robots}"
    );
}
