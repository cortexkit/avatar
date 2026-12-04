//! The 3D creature is the 2D creature of its row: its body is the colour
//! the 2D fills it with, and it stands as tall as the robots the same
//! genomes build.

use std::collections::BTreeMap;

use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::robot;
use avatar_3d::wild_plus::{self, SCALE};
use avatar_wild_plus::layout::{AnatomyPart, Geometry, MassKind};
use avatar_wild_plus::{Layout, Version, LIMB_KINDS};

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

/// What a layout part is, as the decode's notes count it: its class, from
/// the drawing's name for it, and its kind. A crest of kind "horn" and a
/// limb of kind "horn" are told apart by their class.
pub fn class(part: &AnatomyPart) -> (&'static str, &'static str) {
    let name = part.name.as_str();
    let class = if name == "crest" {
        "crest"
    } else if name.starts_with("limb-") {
        "limb"
    } else if name == "arm-r" || name == "arm-l" {
        "arm"
    } else if name.starts_with("arm-") {
        // The suckers drawn over a tentacle.
        "sucker"
    } else if name == "tail" {
        "tail"
    } else if name.starts_with("foot-") {
        "foot"
    } else if name.starts_with("eyestalk-") {
        "eye stalk"
    } else {
        "leg"
    };
    (class, part.kind)
}

/// Whether a part has a shape the 3D creature builds: every shape but a
/// glow.
fn buildable(part: &AnatomyPart) -> bool {
    part.shapes
        .iter()
        .any(|s| !matches!(s.geometry, Geometry::Glow { .. }))
}

/// How many of a layout's parts there are of each class and kind, counting
/// only those with a shape to build when `built_only`.
pub fn layout_counts(
    layout: &Layout,
    built_only: bool,
) -> BTreeMap<(&'static str, &'static str), usize> {
    let mut counts = BTreeMap::new();
    for part in layout.parts() {
        if !built_only || buildable(part) {
            *counts.entry(class(part)).or_insert(0) += 1;
        }
    }
    counts
}

/// How many layout parts of each class and kind the model's parts record
/// they were built from ([`wild_plus::WildPlusExtension::part_of`]), each
/// layout part once.
pub fn model_counts(
    layout: &Layout,
    model: &Model,
) -> BTreeMap<(&'static str, &'static str), usize> {
    let mut recorded: Vec<usize> = wild_plus::extension(model)
        .part_of
        .iter()
        .flatten()
        .copied()
        .collect();
    recorded.sort_unstable();
    recorded.dedup();
    let mut counts = BTreeMap::new();
    for i in recorded {
        *counts.entry(class(&layout.parts()[i])).or_insert(0) += 1;
    }
    counts
}

/// The parts the decode's anatomy notes name, by class and kind: the least
/// and most of each there may be. A crest, a limb or an arm may be welded
/// whole into the outline and have no part of its own, so the least of
/// those is 0; tentacles carry suckers on every one or on none.
fn noted_parts(
    notes: &[String],
    eye_plan: &str,
) -> BTreeMap<(&'static str, &'static str), (usize, usize)> {
    let mut want = BTreeMap::new();
    let mut add = |class: &'static str, kind: &'static str, least: usize, most: usize| {
        let entry = want.entry((class, kind)).or_insert((0, 0));
        entry.0 += least;
        entry.1 += most;
    };
    let limb = |name: &str| LIMB_KINDS.iter().copied().find(|k| *k == name);
    for note in notes {
        let leading = |suffix: &str| -> Option<usize> { note.strip_suffix(suffix)?.parse().ok() };
        // The limb kinds: "nub", "2 pairs of horn", joined by commas.
        let items: Option<Vec<(&'static str, usize)>> = note
            .split(", ")
            .map(|item| match item.split_once(" pairs of ") {
                Some((n, kind)) => Some((limb(kind)?, n.parse().ok()?)),
                None => Some((limb(item)?, 1)),
            })
            .collect();
        if let Some(items) = items {
            for (kind, pairs) in items {
                add("limb", kind, 0, 2 * pairs);
            }
        } else if let Some(crest) = note.strip_suffix(" crest") {
            let kind = avatar_wild_plus::CRESTS
                .iter()
                .copied()
                .find(|c| *c == crest)
                .unwrap_or_else(|| panic!("an unknown crest {crest}"));
            add("crest", kind, 0, 1);
        } else if note == "arms" {
            add("arm", "nub", 0, 2);
        } else if let Some(kind) = note.strip_suffix(" arms") {
            add("arm", limb(kind).expect("an arm is a limb kind"), 0, 2);
        } else if note.ends_with(" tail") {
            add("tail", "tail", 1, 1);
        } else if ["feet", "toed feet", "clawed feet", "two thick legs"].contains(&note.as_str()) {
            add("foot", "foot", 2, 2);
        } else if note == "four legs" {
            add("foot", "foot", 2, 2);
            add("leg", "hind leg", 2, 2);
        } else if note == "bird legs" {
            add("leg", "bird leg", 2, 2);
        } else if let Some(n) = leading(" arched legs") {
            add("leg", "arched leg", n, n);
        } else if let Some(n) = leading(" tentacles") {
            add("sucker", "tentacle", 0, n);
        }
    }
    if eye_plan == "stalks" {
        add("eye stalk", "eye stalk", 2, 2);
    }
    want
}

/// The 3D creature has its 2D creature's anatomy, as the 2D decode's notes
/// name it (`avatar_wild_plus::decode`): its body plan; the masses a plan
/// counts (tentacles, segments, lobe pairs); and the kinds and counts of
/// its crest, limbs, arms, tail, feet, legs, suckers and eye stalks. The
/// layout has every part the notes name and no other, and the model's
/// parts record, kind for kind, every layout part with a shape to build.
/// Parts a note names but the layout lacks, welded whole into the outline,
/// are listed.
#[test]
fn the_anatomy_is_the_2d_decodes() {
    let mut failures = Vec::new();
    let mut welded = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let at = &case.label;
        let layout = case.layout();
        let creature = avatar_wild_plus::decode(&case.genome);
        let notes = &creature.anatomy;
        let ext = wild_plus::extension(model);
        if layout.plan() != creature.plan || ext.plan != creature.plan {
            failures.push(format!(
                "{at}: plan {} in the layout and {} in the model, {} in the decode",
                layout.plan(),
                ext.plan,
                creature.plan
            ));
        }
        let masses = |kind: MassKind| layout.masses().iter().filter(|m| m.kind == kind).count();
        for note in notes {
            let leading =
                |suffix: &str| -> Option<usize> { note.strip_suffix(suffix)?.parse().ok() };
            let counted = leading(" tentacles")
                .map(|n| (MassKind::Tentacle, n))
                .or_else(|| {
                    leading(" segments")
                        .or_else(|| leading(" segments with knobs"))
                        .map(|n| (MassKind::Segment, n))
                })
                .or_else(|| {
                    leading(" lobe pair")
                        .or_else(|| leading(" lobe pairs"))
                        .map(|n| (MassKind::Lobe, 2 * n))
                });
            if let Some((kind, n)) = counted {
                if masses(kind) != n {
                    failures.push(format!(
                        "{at}: {} {kind:?} masses for {note:?}",
                        masses(kind)
                    ));
                }
            }
        }
        let want = noted_parts(notes, creature.eye_plan);
        let have = layout_counts(&layout, false);
        for (key, &n) in &have {
            match want.get(key) {
                Some(&(_, most)) if n <= most => {}
                _ => failures.push(format!("{at}: {n} {key:?} parts, notes {notes:?}")),
            }
        }
        for (key, &(least, most)) in &want {
            let n = have.get(key).copied().unwrap_or(0);
            if n < least {
                failures.push(format!("{at}: {n} {key:?} parts, notes {notes:?}"));
            } else if n < most && key.0 != "sucker" {
                welded.push(format!("{at}: {} of {most} {key:?}", most - n));
            }
        }
        if layout_counts(&layout, true) != model_counts(&layout, model) {
            failures.push(format!(
                "{at}: the model's parts record {:?}, the layout builds {:?}",
                model_counts(&layout, model),
                layout_counts(&layout, true)
            ));
        }
        let eyes = model.parts.iter().filter(|p| p.face_slot >= 2).count();
        if eyes != layout.stalk_eyes().len() {
            failures.push(format!(
                "{at}: {eyes} stalk eyes, {} in the layout",
                layout.stalk_eyes().len()
            ));
        }
    }
    println!("parts the notes name that are welded whole into the outline: {welded:#?}");
    assert!(failures.is_empty(), "{failures:#?}");
}
