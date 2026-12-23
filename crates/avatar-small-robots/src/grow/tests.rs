//! Version 4's own checks: the symmetric and the lopsided outlines, robots
//! that draw in every mood and size, the choices version 4 keeps from
//! version 3, and the bytes version 4 must never read.

use avatar_svg::Mood;

use crate::geom::box_of;
use crate::grow::genes;
use crate::kit::P2;
use crate::mood::{Version, MOODS};
use crate::robot::{creature, Robot};
use crate::{decode_v3, decode_v4, render_tree_v4, GENOME_LEN};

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

fn robot(bytes: &[u8; GENOME_LEN]) -> Robot {
    creature(bytes, None, Version::V4)
}

/// Whether `p` lies inside the closed polyline `poly`.
fn inside(poly: &[P2], p: P2) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]);
            if p[0] < x {
                odd = !odd;
            }
        }
    }
    odd
}

/// Every point of `poly` has its mirror image about x = 0 in it.
fn mirror_of_itself(poly: &[P2]) -> bool {
    poly.iter()
        .all(|p| poly.iter().any(|q| q[0] == -p[0] && q[1] == p[1]))
}

#[test]
fn at_strength_0_every_hull_is_its_own_mirror_image() {
    for seed in 0..120 {
        let mut bytes = genome(seed);
        bytes[genes::LOPSIDED] = 0;
        let c = robot(&bytes);
        assert!(!c.head.lopsided(), "seed {seed}: head");
        assert!(mirror_of_itself(&c.head.poly), "seed {seed}: head outline");
        for hull in [&c.body, &c.pelvis].into_iter().flatten() {
            assert!(mirror_of_itself(&hull.poly), "seed {seed}: {}", hull.kind);
        }
    }
}

#[test]
fn a_lopsided_robots_eyes_are_level_and_inside_the_outline() {
    let mut lopsided = 0;
    for seed in 0..120 {
        let mut bytes = genome(seed);
        bytes[genes::LOPSIDED] = 230;
        let c = robot(&bytes);
        assert!(c.head.lopsided(), "seed {seed}");
        lopsided += 1;
        let f = &c.f;
        // Two eyes side by side, or on a screen, are level.
        let paired: Vec<_> = f.eyes.iter().filter(|e| e.side != 0.0 && !e.big).collect();
        if f.tech == crate::face::Tech::Lens || f.tech == crate::face::Tech::Lamp {
            assert_eq!(paired.len(), 2, "seed {seed}");
            assert_eq!(paired[0].y, paired[1].y, "seed {seed}: level eyes");
        }
        for e in &f.eyes {
            for k in 0..8 {
                let a = f64::from(k) * std::f64::consts::FRAC_PI_4;
                // Eight points round the eye's housing, by the same ring the
                // fit uses.
                let (s, co) = (crate::kit::sin(a), crate::kit::cos(a));
                let p = [e.x + co * e.rx, e.y + s * e.ry];
                assert!(inside(&c.head.poly, p), "seed {seed}: eye at {p:?}");
            }
        }
        if let Some(s) = &f.screen {
            let x = f.x0;
            for p in [
                [x - s.w, s.cy],
                [x + s.w, s.cy],
                [x, s.cy - s.h],
                [x, s.cy + s.h],
            ] {
                assert!(inside(&c.head.poly, p), "seed {seed}: screen edge {p:?}");
            }
        }
        // The base stays where it was: the head still stands on y = 0, to
        // within the twentieth of a unit an outline is simplified by.
        assert!(box_of(&c.head.poly)[3].abs() <= 0.051, "seed {seed}: base");
    }
    assert_eq!(lopsided, 120);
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

#[test]
fn version_4_keeps_version_3_kinds_counts_and_colours() {
    for seed in 2000..2300 {
        let bytes = genome(seed);
        let (a, b) = (decode_v3(&bytes), decode_v4(&bytes));
        let picks = |c: &crate::Creature| {
            (
                (c.plan, c.hull, c.chassis, c.neck, c.face, c.screen, c.mouth),
                (c.top, c.side, c.arms, c.hand, c.hand_left, c.gear),
                (c.chest, c.back, c.metal, c.palette_recipe, c.body),
            )
        };
        assert_eq!(picks(&a), picks(&b), "seed {seed}");
        let (ra, rb) = (&a.robot, &b.robot);
        let counts = |r: &Robot| {
            (
                r.f.eyes.len(),
                r.masts.len(),
                r.parts.len(),
                r.f.cheeks.is_some(),
                r.f.has_tear(),
                r.f.brow_kind,
                r.f.brow_room,
                r.gear.wheels(),
                (r.chest.n, r.chest.text.clone()),
                r.decor.rows.len(),
                (
                    r.decor.decal.is_some(),
                    r.decor.wear.is_some(),
                    r.decor.scheme,
                ),
                (r.tip, r.side_vents.is_some(), r.f.mouth.bars),
            )
        };
        assert_eq!(counts(ra), counts(rb), "seed {seed}");
        assert_eq!(format!("{:?}", ra.p), format!("{:?}", rb.p), "seed {seed}");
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

// The regions stay inside bytes 2,048 to 3,071.
const _: () = assert!(genes::END <= 3072);

#[test]
fn the_fine_genes_end_where_the_regions_begin() {
    assert_eq!(genes::fine_byte(1151, 7), Some(genes::LOPSIDED - 1));
    assert_eq!(genes::fine_byte(1024, 0), Some(genes::FINE));
}

/// Prints the median time to draw and rasterize a robot at 288 px, as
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
                let image = rasterize_tree(&tree, 288, &options).expect("a robot rasterizes");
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

/// The strongest strength, whatever a robot's other bytes say.
fn crooked(seed: u64) -> Box<[u8; GENOME_LEN]> {
    let mut bytes = genome(seed);
    bytes[genes::LOPSIDED] = 255;
    bytes[genes::LOPSIDED + 3] = 255;
    bytes
}

#[test]
fn eyes_on_stalks_stay_level_on_the_most_lopsided_heads() {
    let mut seen = 0;
    for seed in 0..600 {
        let c = robot(&crooked(seed));
        if c.f.stalk.is_none() {
            continue;
        }
        seen += 1;
        let md = c.mood(Mood::Neutral);
        let [l, r] = [-1.0, 1.0].map(|side| crate::parts::stalk_at(&c, side, md).0);
        assert!(
            (l.t[1] - r.t[1]).abs() < 0.01,
            "seed {seed}: {:?} {:?}",
            l.t,
            r.t
        );
    }
    assert!(seen > 20);
}

#[test]
fn the_most_lopsided_heads_still_hold_a_large_face() {
    for seed in 0..600 {
        let bytes = crooked(seed);
        let c = robot(&bytes);
        let mut even = bytes.clone();
        even[genes::LOPSIDED] = 0;
        let e = robot(&even);
        for k in 0..2 {
            assert!(
                c.f.fit[k] >= 0.55 * e.f.fit[k],
                "seed {seed}: {:?} against {:?}",
                c.f.fit,
                e.f.fit
            );
        }
    }
}
