//! Version 4's own checks: what it keeps from version 3, what it never
//! reads, and the shape of a lopsided head.

use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;

use crate::creature::{decode_in, Creature};
use crate::face::eye_geom;
use crate::geom::inside_poly;
use crate::mood::{Version, MOODS};
use crate::render::render;

/// Random genomes from a fixed sequence.
fn genomes(n: usize, seed: u64) -> Vec<Box<[u8; GENOME_LEN]>> {
    let mut state = seed;
    (0..n)
        .map(|_| {
            let mut g = Box::new([0u8; GENOME_LEN]);
            for b in g.iter_mut() {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                *b = (state >> 56) as u8;
            }
            g
        })
        .collect()
}

fn v4(genome: &[u8; GENOME_LEN]) -> Creature {
    decode_in(genome, None, Version::V4)
}

/// What version 4 must keep from version 3: every kind, every count the
/// genome picks, every colour and how the head carries its moods.
fn census(c: &Creature) -> String {
    format!(
        "{:?} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {:?} {:?}",
        c.palette,
        c.head.kind,
        c.hair.style.name(),
        c.ears.kind,
        c.ears.odd,
        c.eyes.kind,
        c.eyes.lash,
        c.eyes.iris,
        c.eyes.crease,
        c.eyes.odd,
        c.brows.kind,
        c.brows.odd,
        c.nose.kind,
        c.nose.side,
        c.mouth.kind,
        c.mouth.side,
        c.mouth.dimples,
        c.beard.kind.name(),
        c.beard.tash,
        c.beard.covers,
        c.neck.is_some(),
        crate::mood::Marks {
            grown: None,
            ..c.marks.clone()
        },
        c.temper,
    )
}

#[test]
fn version_4_keeps_version_3s_kinds_counts_and_colours() {
    for genome in genomes(200, 11) {
        let three = decode_in(&genome, None, Version::V3);
        assert_eq!(census(&v4(&genome)), census(&three));
    }
}

#[test]
fn a_head_with_the_gate_shut_is_its_own_mirror_image() {
    let mut seen = 0;
    for genome in genomes(120, 12) {
        if genome[crate::genes::grown::LOPSIDED] < crate::grow::lopsided::GATE {
            continue;
        }
        seen += 1;
        let pts = &v4(&genome).head.pts;
        let n = pts.len();
        assert_eq!(pts[0].x, 0.0);
        for i in 1..n {
            let (a, b) = (pts[i], pts[n - i]);
            assert_eq!((a.x, a.y), (-b.x, b.y), "point {i} of {n}");
        }
    }
    assert!(seen > 100);
}

#[test]
fn a_lopsided_head_keeps_its_eyes_level_and_inside_it() {
    for mut genome in genomes(150, 13) {
        genome[crate::genes::grown::LOPSIDED] = 0;
        let c = v4(&genome);
        assert!(c.head.lopsided.is_some());
        let pose = c.pose(Mood::Neutral);
        let dx = c.face.shift.eyes;
        let left = eye_geom(&c.eyes, -1.0, &pose.eye_l);
        let right = eye_geom(&c.eyes, 1.0, &pose.eye_r);
        assert_eq!(left.cy, right.cy);
        for g in [left, right] {
            for p in &g.poly {
                let q = crate::geom::pt(p.x + dx, p.y);
                assert!(inside_poly(&c.head.poly, q), "{q:?}");
            }
        }
        // Not its own mirror image.
        let pts = &c.head.pts;
        let n = pts.len();
        assert!((1..n).any(|i| (pts[i].x + pts[n - i].x).abs() > 0.5 || pts[i].y != pts[n - i].y));
    }
}

#[test]
#[ignore]
fn probe_stray() {
    use crate::grow::lopsided::{stray, Lopsided};
    use crate::grow::Grow;
    let dir = std::env::var("PROBE_DIR").unwrap();
    for i in 0..28 {
        let hex = std::fs::read_to_string(format!("{dir}/{i}.hex")).unwrap();
        let hex = hex.trim();
        let mut g = Box::new([0u8; GENOME_LEN]);
        for (j, b) in g.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * j..2 * j + 2], 16).unwrap();
        }
        g[crate::genes::grown::LOPSIDED] = 255;
        let c = v4(&g);
        g[crate::genes::grown::LOPSIDED] = 0;
        let lop = Lopsided::read(&Grow::new(&g), c.head.h, c.head.w).unwrap();
        let m = |l: &Lopsided| {
            let bent: Vec<_> = c.head.pts.iter().map(|&p| l.warp(p)).collect();
            stray(&crate::geom::sample(&bent, true, 8))
        };
        println!(
            "cell {i}: {:?} old {:.3} new {:.3}",
            lop.forms.iter().map(|f| f.kind).collect::<Vec<_>>(),
            m(&lop.stronger(18.0 / 26.0)),
            m(&lop)
        );
    }
}

#[test]
#[ignore]
fn probe_twins() {
    use avatar_raster::{rasterize_tree, Alpha, GroundShadow, ImageOptions};
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Premultiplied,
    };
    let n = 600;
    let mut masks = Vec::new();
    let mut names = Vec::new();
    for index in 0..n as u64 {
        let mut key = [0_u8; 32];
        key[..8].copy_from_slice(&2u64.to_le_bytes());
        key[8..16].copy_from_slice(&index.to_le_bytes());
        let mut hasher = blake3::Hasher::new_keyed(&key);
        hasher.update(b"avatar random_sheet genome");
        let mut g = Box::new([0u8; GENOME_LEN]);
        hasher.finalize_xof().fill(&mut g[..]);
        let tree = crate::render_tree_v4(&g, Mood::Neutral, Some(48));
        let img = rasterize_tree(&tree, 48, &options).unwrap();
        let mask: Vec<bool> = img.pixels.chunks(4).map(|p| p[3] > 127).collect();
        masks.push(mask);
        let c = v4(&g);
        names.push(format!(
            "{} {} {} neck:{} lop:{}",
            c.hair.style.name(),
            c.head.kind,
            c.beard.kind.name(),
            c.neck.is_some(),
            c.head.lopsided.is_some()
        ));
    }
    let mut by_style = std::collections::BTreeMap::new();
    for a in 0..n {
        let mut best = (1.0, 0);
        for b in 0..n {
            if a == b {
                continue;
            }
            let (mut both, mut either) = (0, 0);
            for (x, y) in masks[a].iter().zip(&masks[b]) {
                both += usize::from(*x && *y);
                either += usize::from(*x || *y);
            }
            let d = 1.0 - both as f64 / either.max(1) as f64;
            if d < best.0 {
                best = (d, b);
            }
        }
        let style = names[a].split(' ').next().unwrap().to_owned();
        let e = by_style.entry(style).or_insert((0, 0));
        e.1 += 1;
        if best.0 < 0.1 {
            e.0 += 1;
            if std::env::var("PROBE_PAIRS").is_ok() {
                println!(
                    "{a} [{}] ~ {} [{}] {:.3}",
                    names[a], best.1, names[best.1], best.0
                );
            }
        }
    }
    let near: usize = by_style.values().map(|v: &(usize, usize)| v.0).sum();
    println!("near twins {near} of {n}: {by_style:?}");
}

#[test]
fn three_hundred_genomes_draw_in_every_mood_at_both_sizes() {
    for genome in genomes(300, 14) {
        let c = v4(&genome);
        for mood in MOODS {
            for px in [256, 48] {
                assert!(!render(&c, mood, Some(px)).primitives.is_empty());
            }
        }
    }
}

#[test]
fn version_4_never_reads_the_bytes_kept_for_depth_and_colour() {
    let kept = (6144..6176).chain(12288..12480).chain(16000..16002);
    let kept: Vec<usize> = kept.collect();
    for genome in genomes(3, 15) {
        let base = crate::render_tree_v4(&genome, Mood::Neutral, None);
        for &i in &kept {
            let mut g = genome.clone();
            g[i] ^= 0xff;
            assert_eq!(
                crate::render_tree_v4(&g, Mood::Neutral, None),
                base,
                "byte {i}"
            );
        }
    }
}
