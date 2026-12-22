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
    use crate::hair::HairStyle;
    for genome in genomes(200, 11) {
        let three = decode_in(&genome, None, Version::V3);
        let four = v4(&genome);
        assert_eq!(census(&four), census(&three));
        // As many locks, falls and tufts. Rounds of curly hair are spaced
        // by their size, so their number grows and shrinks with them.
        if !matches!(three.hair.style, HairStyle::Curls | HairStyle::Afro) {
            for (a, b) in [
                (&four.hair.front, &three.hair.front),
                (&four.hair.back, &three.hair.back),
            ] {
                assert_eq!(a.fills.len(), b.fills.len(), "{}", three.hair.style.name());
                assert_eq!(a.rims.len(), b.rims.len());
                assert_eq!(a.dots.len(), b.dots.len());
            }
        }
        assert_eq!(four.beard.mass.fills.len(), three.beard.mass.fills.len());
        assert_eq!(four.beard.mass.rims.len(), three.beard.mass.rims.len());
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
        let lop = Lopsided::read(&Grow::new(&g), c.hair.style, c.head.h, c.head.w).unwrap();
        let m = |l: &Lopsided| {
            let bent: Vec<_> = c.head.pts.iter().map(|&p| l.warp(p)).collect();
            stray(&crate::geom::sample(&bent, true, 8))
        };
        g[crate::genes::grown::LOPSIDED] = 0;
        let bent = v4(&g);
        let l2 = bent.head.lopsided.as_ref().unwrap();
        println!(
            "cell {i}: {:?} {} {:?} genes {:.3} final {:.3} amounts {:?}",
            lop.forms.iter().map(|f| f.kind).collect::<Vec<_>>(),
            bent.hair.style.name(),
            bent.head.kind,
            m(&lop),
            stray(&bent.head.poly),
            l2.forms
                .iter()
                .map(|f| (100.0 * f.amount / c.head.w).round())
                .collect::<Vec<_>>(),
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
#[ignore]
fn probe_speed() {
    use avatar_raster::{rasterize_tree, Alpha, GroundShadow, ImageOptions};
    use std::time::Instant;
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Premultiplied,
    };
    let gs = genomes(100, 99);
    let time = |f: &dyn Fn(&[u8; GENOME_LEN]) -> avatar_svg::RenderTree| {
        let mut t: Vec<f64> = gs
            .iter()
            .map(|g| {
                let start = Instant::now();
                let tree = f(g);
                let img = rasterize_tree(&tree, 288, &options).unwrap();
                assert!(!img.pixels.is_empty());
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        t.sort_by(f64::total_cmp);
        (t[50], t[99])
    };
    // Warm up, then measure each version twice.
    let _ = time(&|g| crate::render_tree_v3(g, Mood::Neutral, Some(288)));
    for _ in 0..2 {
        let v3 = time(&|g| crate::render_tree_v3(g, Mood::Neutral, Some(288)));
        let v4 = time(&|g| crate::render_tree_v4(g, Mood::Neutral, Some(288)));
        println!(
            "median ms v3 {:.3} v4 {:.3}; slowest v3 {:.3} v4 {:.3}",
            v3.0, v4.0, v3.1, v4.1
        );
    }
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

#[test]
#[ignore]
fn probe_locks() {
    let hex = std::fs::read_to_string(std::env::var("PROBE_HEX").unwrap()).unwrap();
    let hex = hex.trim();
    let mut g = Box::new([0u8; GENOME_LEN]);
    for (j, b) in g.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * j..2 * j + 2], 16).unwrap();
    }
    let c = v4(&g);
    println!("{:?} cy {} fit {:?}", c.hair.style, c.head.cy, c.fit);
    for (i, f) in c.hair.front.fills.iter().enumerate() {
        if let crate::hair::Fill::Shape { pts, edge, .. } = f {
            print!("{i} {edge:?}:");
            for p in pts.iter().take(9) {
                print!(
                    " ({:.0},{:.0}{})",
                    p.x * c.fit.s + c.fit.x,
                    p.y * c.fit.s + c.fit.y,
                    if p.sharp { "s" } else { "" }
                );
            }
            println!(" n={}", pts.len());
        }
    }
}

#[test]
#[ignore]
fn probe_patches() {
    let hex = std::fs::read_to_string(std::env::var("PROBE_HEX").unwrap()).unwrap();
    let hex = hex.trim();
    let mut g = Box::new([0u8; GENOME_LEN]);
    for (j, b) in g.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * j..2 * j + 2], 16).unwrap();
    }
    let c = v4(&g);
    if std::env::var("DBG").is_ok() {
        for f in &c.hair.front.fills {
            if let crate::hair::Fill::Shape { pts, .. } = f {
                if pts.len() < 9 {
                    println!(
                        "DBG fin {:?}",
                        pts.iter()
                            .map(|p| (p.x.round(), p.y.round(), p.sharp))
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
        println!("DBG lop {}", c.head.lopsided.is_some());
    }
    for p in &c.hair.front.patches {
        let b = crate::geom::box_of(p);
        println!(
            "patch {:.0},{:.0} to {:.0},{:.0}",
            b[0] * c.fit.s + c.fit.x,
            b[1] * c.fit.s + c.fit.y,
            b[2] * c.fit.s + c.fit.x,
            b[3] * c.fit.s + c.fit.y
        );
    }
    for y in [58.0, 59.0, 60.0, 61.0, 62.0, 63.0] {
        for x in [112.0, 118.0, 124.0, 128.0] {
            let q = crate::geom::pt((x - c.fit.x) / c.fit.s, (y - c.fit.y) / c.fit.s);
            let l: Vec<usize> = c
                .hair
                .front
                .fills
                .iter()
                .enumerate()
                .filter(|(_, f)| match f {
                    crate::hair::Fill::Shape { pts, .. } => {
                        inside_poly(&crate::geom::sample(pts, true, 8), q)
                    }
                    _ => false,
                })
                .map(|(i, _)| i)
                .collect();
            print!("({x},{y}) {l:?}  ");
        }
        println!("at");
    }
    for p in &c.hair.front.pens {
        println!(
            "pen {:?} {:?}",
            p.tone,
            p.ctrl
                .iter()
                .map(|q| (
                    (q.x * c.fit.s + c.fit.x).round(),
                    (q.y * c.fit.s + c.fit.y).round()
                ))
                .collect::<Vec<_>>()
        );
    }
}
