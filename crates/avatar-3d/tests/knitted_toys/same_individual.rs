//! A 3D toy is the same individual as its 2D toy: for every case, its plan,
//! its pieces, its parts (kind, host, side, over or behind), its eye mount
//! and its colours are the 2D's, and each part stands where the 2D draws
//! it.

use avatar_3d::knitted_toys::{self, to_model, Source};
use avatar_knitted_toys::layout::{
    ArmKind, Form, Host, Layout, Material as ToyMaterial, PartKind, Version,
};

use crate::support::{cases, corpus, median, models, with_scheme};

/// How far, in canvas units, a part's spine may stand from the 2D's in the
/// front view where it lies off the floor.
const LANDMARK: f64 = 0.5;

/// How much farther a grown tube's end may stand from its 2D's, over the
/// part's half-width there. A grown limb may be fatter than its bend is wide;
/// its rounds then give way on the inside of the bend and keep the outside, so
/// that their middle moves outward, by less than half that width.
const GIVES_WAY: f64 = 0.5;

/// Every case's plan, pieces, parts and eye mount are the 2D's.
#[test]
fn the_parts_are_the_2d_toys() {
    let mut failures = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let ext = knitted_toys::extension(model);
        let label = &case.label;
        if ext.plan != layout.plan() || ext.plan_name != layout.plan_name() {
            failures.push(format!("{label}: plan {}", ext.plan_name));
        }
        if ext.eye_mount != layout.eye_mount() {
            failures.push(format!("{label}: eye mount {:?}", ext.eye_mount));
        }
        if ext.pieces.len() != layout.pieces().len() || ext.face != ext.pieces[layout.face_piece()]
        {
            failures.push(format!("{label}: pieces {:?}", ext.pieces));
        }
        for (k, &part) in ext.pieces.iter().enumerate() {
            if ext.sources[part] != Source::Piece(k) {
                failures.push(format!("{label}: piece {k} is part {part}"));
            }
        }
        if ext.parts.len() != layout.parts().len() {
            failures.push(format!(
                "{label}: {} parts, 2D {}",
                ext.parts.len(),
                layout.parts().len()
            ));
            continue;
        }
        for (k, (p, l)) in ext.parts.iter().zip(layout.parts()).enumerate() {
            if ext.sources[p.part] != Source::Part(k) {
                failures.push(format!("{label}: part {} is not its own", l.name));
            }
            if p.kind != l.kind || p.side != l.side || p.placement != l.placement {
                failures.push(format!("{label}: {} is {:?} {:?}", l.name, p.kind, p.side));
            }
            let host = match l.host {
                Host::Piece(h) => ext.pieces[h],
                Host::Part(h) => ext.parts[h].part,
            };
            if p.host != host {
                failures.push(format!("{label}: {} sewn to part {}", l.name, p.host));
            }
            if model.parts[p.part].name != l.name {
                failures.push(format!(
                    "{label}: {} named {}",
                    l.name, model.parts[p.part].name
                ));
            }
        }
        let mounted = layout
            .eyes()
            .iter()
            .filter(|e| matches!(e.owner, avatar_knitted_toys::layout::FaceOwner::Eye(_)))
            .count();
        if ext.eyes.len() != mounted {
            failures.push(format!(
                "{label}: {} mounted eyes, 2D {mounted}",
                ext.eyes.len()
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}

/// Each tube's spine starts and ends where the 2D's does in the front
/// view, and each round's centre lies where the 2D's does, but for a long
/// arm the 3D rests on the floor and what the floor presses: a lost,
/// reflected or doubly moved part fails even when the counts match.
#[test]
fn every_part_stands_where_the_2d_draws_it() {
    let mut failures = Vec::new();
    let mut checked = 0;
    let mut on_floor = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let ext = knitted_toys::extension(model);
        let point = |p: (f64, f64)| to_model([p.0, p.1], 0.0, ext.axis, ext.ground);
        for (p, l) in ext.parts.iter().zip(layout.parts()) {
            let grown = layout.version() == Version::V4;
            let give = |w: f64| if grown { GIVES_WAY * w } else { 0.0 };
            let landmarks: Vec<((f64, f64), [f64; 3], f64)> = match &l.form {
                Form::Tube { spine, .. } | Form::Strand { spine, .. } if p.spine.len() >= 2 => {
                    let (first, last) = match &l.form {
                        Form::Tube { half_widths, .. } => {
                            (half_widths[0], half_widths[half_widths.len() - 1])
                        }
                        _ => (0.0, 0.0),
                    };
                    vec![
                        (spine[0], p.spine[0], give(first)),
                        (
                            spine[spine.len() - 1],
                            p.spine[p.spine.len() - 1],
                            give(last),
                        ),
                    ]
                }
                Form::Round { centre, .. } | Form::Pompom { centre, .. } => {
                    vec![(*centre, p.spine[0], 0.0)]
                }
                _ => Vec::new(),
            };
            for (drawn, built, give) in landmarks {
                checked += 1;
                let want = point(drawn);
                let d = ((want[0] - built[0]) * (want[0] - built[0])
                    + (want[1] - built[1]) * (want[1] - built[1]))
                    .sqrt()
                    / knitted_toys::SCALE;
                let low = built[1] / knitted_toys::SCALE < 3.0 * knitted_toys::PLANT_FLOOR;
                if d > LANDMARK + give {
                    if low || matches!(l.kind, PartKind::Arm(ArmKind::Long | ArmKind::Tentacle)) {
                        on_floor.push(format!("{} {} {d:.2}", case.label, l.name));
                    } else {
                        failures.push(format!(
                            "{} {}: {d:.2} units off, {give:.2} given",
                            case.label, l.name
                        ));
                    }
                }
            }
        }
    }
    println!("landmarks checked: {checked}; moved onto or along the floor: {on_floor:#?}");
    assert!(
        failures.is_empty(),
        "{} failures: {failures:#?}",
        failures.len()
    );
}

/// Every material is the colour the 2D fills its part with: a piece's its
/// yarn's, a part's its yarn's, felt's or button's.
#[test]
fn every_material_is_its_2d_fill() {
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let ext = knitted_toys::extension(model);
        for (i, part) in model.parts.iter().enumerate() {
            let want = match ext.sources[i] {
                Source::Piece(k) => layout.pieces()[k].knit.yarn.base,
                Source::Part(k) => knitted_toys::fill(&layout.parts()[k].material),
                _ => continue,
            };
            assert_eq!(
                model.materials[part.material].base, want,
                "{} {}",
                case.label, part.name
            );
            if let (Source::Part(k), Some(yarn)) =
                (ext.sources[i], &model.materials[part.material].yarn)
            {
                if let ToyMaterial::Knit(y) = layout.parts()[k].material {
                    assert_eq!(yarn.own().base, y.base, "{} {}", case.label, part.name);
                }
            }
        }
    }
}

/// How the toy's main yarn compares with `avatar::identity_colour`, over
/// the corpus and 64 probe genomes at both versions, both colour schemes
/// at version 2: how often they differ and by how much at most (the
/// largest difference in one channel). It reports and asserts nothing.
#[test]
fn report_the_main_yarn_against_the_identity_colour() {
    let mut genomes: Vec<(String, Box<[u8; 16_384]>, Version)> = corpus()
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
    let (mut differ, mut largest, mut spreads) = (0, 0, Vec::new());
    for (_, genome, version) in &genomes {
        let layout = Layout::from_genome(genome, *version);
        let number = if *version == Version::V1 { 1 } else { 2 };
        let identity = avatar::identity_colour(&genome[..], avatar::KNITTED_TOYS, number)
            .expect("Knitted toys are known");
        let main = layout.main_yarn().base;
        if main != identity {
            differ += 1;
            let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
            let spread = d(main.r, identity.r)
                .max(d(main.g, identity.g))
                .max(d(main.b, identity.b));
            largest = largest.max(spread);
            spreads.push(f64::from(spread));
        }
    }
    println!(
        "the main yarn differs from the identity colour in {differ} of {} rows, by a median of {} and at most {largest} in a channel",
        genomes.len(),
        if spreads.is_empty() { 0.0 } else { median(spreads) }
    );
}
