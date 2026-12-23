//! Version 4's own checks: the symmetric and the lopsided outlines,
//! creatures that draw in every mood and size, what version 4 keeps from
//! version 3, and the bytes it must never read.

use avatar_svg::wild::math::{cos, sin};
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;

use super::hiding::{outline as ring, smoothed};
use super::{eye_size, genes, grown, ratio};
use crate::creature::{creature, Built};
use crate::face::FaceEye;
use crate::face_draw::rests_with_brows;
use crate::geom::{dist, poly_sdf, P};
use crate::mood::{Version, MOODS};
use crate::render_tree_v4;

/// A genome filled from `seed` by a fixed xorshift, the same on every
/// machine.
fn genome(seed: u64) -> Box<[u8; GENOME_LEN]> {
    let mut g = Box::new([0_u8; GENOME_LEN]);
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for b in g.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = (x >> 24) as u8;
    }
    g
}

/// `seed`'s creature at the strength the two bytes of the strength give when
/// both are `byte`.
fn at_strength(seed: u64, byte: u8) -> Built {
    let mut bytes = genome(seed);
    bytes[genes::LOPSIDED] = byte;
    bytes[genes::LOPSIDED + 1] = byte;
    grown(&bytes[..], None)
}

/// The points the main outline runs through.
fn outline(c: &Built) -> Vec<P> {
    let ends = c.body_segs.iter().map(|s| s.end());
    std::iter::once(c.body_start).chain(ends).collect()
}

#[test]
fn at_strength_0_the_outline_is_its_own_mirror_image() {
    for seed in 0..150 {
        let c = at_strength(seed, 0);
        assert!(c.lopsided.is_none(), "seed {seed}");
        let points = outline(&c);
        // The path runs down the right side and back up the left, so point
        // `i` mirrors the point as far from the end.
        for (p, q) in points.iter().zip(points.iter().rev()) {
            assert_eq!([240.0 - p[0], p[1]], *q, "seed {seed}");
        }
    }
}

#[test]
fn at_strength_1_the_eyes_are_level_and_inside_the_outline() {
    for seed in 0..150 {
        let c = at_strength(seed, 255);
        assert!(c.lopsided.is_some(), "seed {seed}");
        let points = outline(&c);
        // Every version sets one eye of a pair up to a quarter of an eye
        // radius higher than the other, and a small odd eye a little lower.
        // The bend adds nothing to that, and nothing to extra eyes at all.
        for e in c.face.eyes.iter().filter(|e| e.side < 0.0) {
            let near = |o: &&FaceEye| o.side > 0.0 && o.main == e.main;
            let slack = if e.main { 0.4 * c.face.p.r } else { 1e-9 };
            let twin = c.face.eyes.iter().filter(near);
            let step = twin.fold(f64::INFINITY, |d, o| d.min((o.y - e.y).abs()));
            assert!(step <= slack, "seed {seed}: eyes at two heights");
        }
        for e in c.face.eyes.iter().filter(|e| e.part.is_none()) {
            let room = -poly_sdf(&points, e.x, e.y);
            // Version 3 lets a small extra eye come this close to the edge.
            let least = if e.main { 0.9 } else { 0.8 };
            assert!(room > least * e.r, "seed {seed}: an eye leaves the body");
        }
    }
}

/// How lopsided the mass of a body looks: the farthest any point of its
/// outline lies from the outline's mirror image, as a share of half the
/// body's size. The outline is smoothed over a tenth of its height first,
/// because a move of the tips of its spikes is not what one sees.
fn looks_lopsided(c: &Built) -> f64 {
    let [x0, y0, x1, y1] = c.bbox;
    let mass = smoothed(&ring(c), 0.1 * (y1 - y0));
    let most = mass.iter().fold(0.0, |m: f64, p| {
        m.max(poly_sdf(&mass, 240.0 - p[0], p[1]).abs())
    });
    2.0 * most / ((x1 - x0) * (y1 - y0)).sqrt()
}

#[test]
fn the_strongest_lopsidedness_shows_on_the_mass_of_every_kind_of_body() {
    // Restless or narrow bodies, which hide it, and all the others.
    let (mut hiding, mut plain) = (Vec::new(), Vec::new());
    for seed in 0..150 {
        let c = at_strength(seed, 255);
        let hides = c.hiding.restless.max(c.hiding.narrow) > 0.5;
        if hides { &mut hiding } else { &mut plain }.push(looks_lopsided(&c));
    }
    let weak = hiding.iter().chain(&plain).filter(|v| **v < 0.35).count();
    let median = |set: &mut Vec<f64>| {
        set.sort_by(f64::total_cmp);
        set[set.len() / 2]
    };
    let (hiding, plain) = (median(&mut hiding), median(&mut plain));
    assert!(
        weak <= 9 && hiding >= plain,
        "{weak} of 150 hardly look lopsided; median {hiding:.2} where it hides, {plain:.2} elsewhere"
    );
}

#[test]
fn smoothing_an_outline_takes_its_spikes_off() {
    let star: Vec<P> = (0..=80)
        .map(|i| {
            let a = std::f64::consts::PI * f64::from(i % 80) / 40.0;
            let r = if i % 2 == 0 { 110.0 } else { 90.0 };
            [r * cos(a), r * sin(a)]
        })
        .collect();
    for p in smoothed(&star, 20.0) {
        let r = dist(p[0], p[1], 0.0, 0.0);
        assert!((r - 100.0).abs() < 4.0, "{r}");
    }
}

#[test]
fn random_genomes_draw_in_every_mood_at_both_sizes() {
    for seed in 1000..1300 {
        let bytes = genome(seed);
        for mood in MOODS {
            for px in [256, 48] {
                let tree = render_tree_v4(&bytes, mood, Some(px));
                assert!(!tree.primitives.is_empty(), "seed {seed} {mood:?} {px}");
            }
        }
    }
}

/// What a creature is made of: every kind, count and colour.
fn makeup(c: &Built) -> String {
    let f = &c.face;
    let parts: Vec<_> = c
        .parts
        .iter()
        .map(|p| {
            let layers: Vec<_> = p.layers.iter().map(|l| (l.cls, l.fill)).collect();
            (p.name.clone(), p.kind, layers)
        })
        .collect();
    format!(
        "{:?} {:?} {:?} {:?} {:?} {parts:?}",
        (c.b.plan, &c.b.notes, c.coat_kind, &c.surface.notes),
        (f.eye_plan, f.style, f.eyes.len(), f.iris, f.marking),
        (f.mouth_plan, f.p.mouth_fits, f.nose, f.kind, f.teeth),
        (rests_with_brows(c), f.blush, f.whiskers, f.freckles.len()),
        (f.mole, c.p.body, c.p.outline, c.p.belly, c.p.mark),
    )
}

#[test]
fn version_4_keeps_version_3_kinds_counts_and_colours() {
    for seed in 2000..2300 {
        let bytes = genome(seed);
        let old = makeup(&creature(&bytes[..], None, Version::V3));
        assert_eq!(makeup(&grown(&bytes[..], None)), old, "seed {seed}");
    }
}

#[test]
fn version_4_keeps_the_creatures_build_and_the_size_of_its_eyes() {
    for seed in 2000..2300 {
        let bytes = genome(seed);
        let old = creature(&bytes[..], None, Version::V3);
        let new = grown(&bytes[..], None);
        if new.lopsided.is_some() {
            continue;
        }
        let k = ratio(new.bbox) / ratio(old.bbox);
        assert!((0.77..1.3).contains(&k), "seed {seed}: {k} as wide");
        let k = eye_size(&new) / eye_size(&old);
        assert!(k > 0.8, "seed {seed}: eyes {k} the size");
    }
}

#[test]
fn version_4_reads_none_of_the_depth_or_background_bytes() {
    for seed in 3000..3040 {
        let bytes = genome(seed);
        let mut other = bytes.clone();
        for i in (6144..6176).chain(12288..12480).chain(16000..16002) {
            other[i] = other[i].wrapping_add(97);
        }
        for mood in [Mood::Neutral, Mood::Happy, Mood::Blocked] {
            assert_eq!(
                render_tree_v4(&bytes, mood, None),
                render_tree_v4(&other, mood, None),
                "seed {seed} {mood:?}"
            );
        }
    }
}

// The regions stay inside bytes 3,072 to 4,095.
const _: () = assert!(genes::END <= 4096);

#[test]
fn eyes_on_stalks_stay_level_and_on_their_stalks() {
    let mut seen = 0;
    for seed in 0..600 {
        let c = at_strength(seed, 255);
        if c.face.eye_plan != 5 {
            continue;
        }
        seen += 1;
        let [l, r] = &c.face.eyes[..] else {
            panic!("seed {seed}: two eyes on stalks");
        };
        assert!((l.y - r.y).abs() < 0.01, "seed {seed}: {} {}", l.y, r.y);
        assert!(
            dist(l.x, l.y, r.x, r.y) > l.r + r.r,
            "seed {seed}: eyes touch"
        );
    }
    assert!(seen > 20);
}

/// Prints the median time to draw and rasterize a creature at 288 px, as
/// `avatar::render_image` does, at version 3 and at version 4, over 100
/// genomes in the neutral mood. A measurement, not a check: run it on its
/// own, in release, with `--ignored --nocapture`.
#[test]
#[ignore]
fn time_render_image_at_288_px() {
    use avatar_raster::{rasterize_tree, Alpha, GroundShadow, ImageOptions};
    use std::time::Instant;
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Premultiplied,
    };
    let genomes: Vec<_> = (4000..4100).map(genome).collect();
    let median = |draw: &dyn Fn(&[u8; GENOME_LEN]) -> avatar_svg::RenderTree| {
        let mut times: Vec<f64> = genomes
            .iter()
            .map(|g| {
                let start = Instant::now();
                let tree = draw(g);
                let image = rasterize_tree(&tree, 288, &options).expect("a creature rasterizes");
                assert!(!image.pixels.is_empty());
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    // A first pass warms the caches for both.
    median(&|g| crate::render_tree_v3(g, Mood::Neutral, Some(288)));
    let v3 = median(&|g| crate::render_tree_v3(g, Mood::Neutral, Some(288)));
    let v4 = median(&|g| render_tree_v4(g, Mood::Neutral, Some(288)));
    println!("render_image at 288 px, median of 100: version 3 {v3:.3} ms, version 4 {v4:.3} ms");
}
