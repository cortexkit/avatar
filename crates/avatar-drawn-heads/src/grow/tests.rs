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
fn a_chin_grows_out_of_the_jaw_and_never_hangs_from_it() {
    for genome in genomes(300, 16) {
        let hd = v4(&genome).head;
        if hd.lopsided.is_some() {
            continue;
        }
        // The jaw, the three points below it, and the middle of the chin,
        // where a cleft may lift the last one.
        let mut line: Vec<_> = hd.pts[8..12].to_vec();
        line.push(crate::geom::pt(0.0, 0.0));
        for w in line.windows(3) {
            let (dx, dy) = (w[2].x - w[0].x, w[2].y - w[0].y);
            let (ex, ey) = (w[1].x - w[0].x, w[1].y - w[0].y);
            let out = (ex * dy - ey * dx) / crate::geom::hyp(dx, dy);
            assert!(out > -0.025 * hd.w, "{} {out} {line:?}", hd.kind);
        }
    }
}

#[test]
fn a_gap_that_shapes_enclose_is_patched_and_an_open_one_is_not() {
    use crate::geom::{pt, sharp};
    use crate::grow::gaps::close_gaps;
    use crate::hair::{Edge, Fill, Mass};
    let shape = |pts: &[(f64, f64)]| Fill::Shape {
        pts: pts.iter().map(|&(x, y)| sharp(x, y)).collect(),
        edge: Edge::Thick,
        skin: false,
    };
    let base = shape(&[(0.0, 0.0), (60.0, 0.0), (60.0, 20.0), (0.0, 20.0)]);
    let left = [(10.0, 2.0), (28.0, -30.0), (32.0, -30.0), (18.0, 2.0)];
    // Two locks that lean together until they cross leave a triangle.
    let leaning = [(50.0, 2.0), (30.0, -30.0), (26.0, -30.0), (42.0, 2.0)];
    let mut shut = Mass {
        fills: vec![base.clone(), shape(&left), shape(&leaning)],
        ..Mass::default()
    };
    // The middle of the gap, on its floor, half way up and near its top.
    let patched = |m: &Mass, y: f64| m.patches.iter().any(|p| inside_poly(p, pt(30.0, y)));
    close_gaps(&mut shut);
    for y in [-1.0, -10.0, -18.0] {
        assert!(patched(&shut, y), "{y}");
    }
    // The same two locks leaning apart leave the hair as it is.
    let apart = [(50.0, 2.0), (70.0, -30.0), (66.0, -30.0), (42.0, 2.0)];
    let mut open = Mass {
        fills: vec![base, shape(&left), shape(&apart)],
        ..Mass::default()
    };
    close_gaps(&mut open);
    for y in [-1.0, -10.0, -18.0] {
        assert!(!patched(&open, y), "{y}");
    }
}

#[test]
fn a_lopsided_outline_strays_clearly_from_its_mirror_image() {
    use crate::grow::lopsided::stray;
    for mut genome in genomes(200, 17) {
        genome[crate::genes::grown::LOPSIDED] = 0;
        let hd = v4(&genome).head;
        let seen = stray(&hd.poly);
        assert!(seen > 0.045, "{} {seen}", hd.kind);
        genome[crate::genes::grown::LOPSIDED] = 255;
        assert!(stray(&v4(&genome).head.poly) < 1e-6);
    }
}
