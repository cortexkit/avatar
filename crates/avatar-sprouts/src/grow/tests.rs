//! Version 4's own checks: what it keeps from version 3, the bytes it never
//! reads, the shape of an even and of a lopsided sprout, and that every
//! genome draws.

use avatar_raster::{rasterize_tree, Alpha, GroundShadow, ImageOptions};
use avatar_svg::wild::mood;
use avatar_svg::Mood;

use super::genes;
use crate::creature::{creature, Creature};
use crate::geometry::inside;
use crate::maths::{cos, sin, TAU};
use crate::mood::Version;
use crate::reader::GENOME_LEN;
use crate::render_tree_v4;

/// Random genomes from a fixed sequence, the same on every machine.
fn genomes(n: usize, seed: u64) -> Vec<Box<[u8; GENOME_LEN]>> {
    let mut state = seed;
    (0..n)
        .map(|_| {
            let mut g = Box::new([0_u8; GENOME_LEN]);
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
    creature(genome, None, Version::V4)
}

/// What version 4 must keep from version 3: every kind, every count and
/// every colour, each by name.
fn census(c: &Creature) -> Vec<(&'static str, String)> {
    let shoots: Vec<_> =
        c.s.iter()
            .map(|s| (s.name, &s.string, s.cactus, s.late))
            .collect();
    let leaf = c.o.leaf.map(|l| (l.form.name, l.parts, l.veins, l.pale));
    let toes: Vec<_> = c.rt.legs.iter().map(|l| l.toe).collect();
    let f = &c.f;
    vec![
        ("colours", format!("{:?}", c.p)),
        ("body", format!("{:?}", c.b.kind)),
        ("shoots", format!("{shoots:?}")),
        ("leaf", format!("{leaf:?}")),
        (
            "flower",
            format!("{:?}", c.o.flower.map(|f| (f.form, f.petals))),
        ),
        ("fruit", format!("{:?}", c.o.fruit.map(|f| f.form))),
        ("lobes", format!("{:?}", c.lobes.as_ref().map(|l| l.n))),
        ("lumps", format!("{}", c.b.welds.len())),
        ("legs", format!("{} {toes:?}", c.rt.layout)),
        ("coat", format!("{} {}", c.k.kind, c.k.sites.len())),
        ("skin", format!("{} {}", c.skin.kind, c.skin.items.len())),
        ("eyes", format!("{} {} {}", f.plan, f.style, f.eyes.len())),
        ("mouth", f.mouth.to_owned()),
        ("brow", f.brow.to_owned()),
        ("cheeks", format!("{} {}", f.cheeks, f.cheek.is_some())),
    ]
}

#[test]
fn version_4_keeps_version_3s_kinds_counts_and_colours() {
    let mut lost = Vec::new();
    for (i, genome) in genomes(300, 11).iter().enumerate() {
        let three = creature(genome, None, Version::V3);
        for (old, new) in census(&three).into_iter().zip(census(&v4(genome))) {
            if old != new {
                lost.push(format!(
                    "genome {i} {:?}: {old:?}, not {new:?}",
                    c_kind(&three)
                ));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

fn c_kind(c: &Creature) -> crate::body::Kind {
    c.b.kind
}

#[test]
fn a_sprout_at_strength_0_is_its_own_mirror_image() {
    for (i, mut genome) in genomes(150, 12).into_iter().enumerate() {
        genome[genes::LOPSIDED] = 0;
        let c = v4(&genome);
        assert!(c.lopsided.is_none());
        let pts = &c.b.ctrl;
        let n = pts.len();
        assert_eq!(pts[0].x, 0.0, "genome {i}");
        for k in 1..n {
            let (a, b) = (pts[k], pts[n - k]);
            assert_eq!((a.x, a.y), (-b.x, b.y), "genome {i}, point {k} of {n}");
        }
    }
}

#[test]
fn the_most_lopsided_sprouts_keep_their_eyes_level_and_on_the_body() {
    for (i, mut genome) in genomes(200, 13).into_iter().enumerate() {
        genome[genes::LOPSIDED] = 255;
        genome[genes::LOPSIDED + 3] = 255;
        let c = v4(&genome);
        assert!(c.lopsided.is_some());
        let two: Vec<_> = c.f.eyes.iter().filter(|e| e.side != 0.0).collect();
        if let [a, b] = two[..] {
            assert_eq!(a.y, b.y, "genome {i}");
        }
        for e in &c.f.eyes {
            for k in 0..16 {
                let a = TAU * f64::from(k) / 16.0;
                let x = e.x + c.f.rx * e.k * cos(a);
                let y = e.y + c.f.ry * e.k * sin(a);
                assert!(inside(&c.b.poly, x, y), "genome {i}: ({x}, {y})");
            }
        }
        // Plainly not its own mirror image.
        let pts = &c.b.ctrl;
        let n = pts.len();
        let most = (1..n)
            .map(|k| {
                (pts[k].x + pts[n - k].x)
                    .abs()
                    .max((pts[k].y - pts[n - k].y).abs())
            })
            .fold(0.0, f64::max);
        assert!(most > 0.2 * c.b.w, "genome {i}: {most}");
    }
}

#[test]
fn every_foot_stands_on_the_ground() {
    for (i, genome) in genomes(200, 16).iter().enumerate() {
        let c = v4(genome);
        for pose in &c.poses {
            for leg in pose.legs.iter().chain(&pose.back_legs) {
                assert!(leg.bx[3] < 3.0, "genome {i}: a foot at {}", leg.bx[3]);
            }
        }
        assert!(c.poses[0].feet[3] > -1.0, "genome {i}");
    }
}

#[test]
fn three_hundred_genomes_draw_in_every_mood_at_both_sizes() {
    let options = ImageOptions {
        ground_shadow: GroundShadow::Keep,
        alpha: Alpha::Premultiplied,
    };
    // Shared out over threads: this many pictures take a while.
    std::thread::scope(|scope| {
        for genomes in genomes(300, 14).chunks(75) {
            let genomes = genomes.to_vec();
            let options = &options;
            scope.spawn(move || {
                for genome in genomes {
                    for mood in mood::ALL {
                        let tree = render_tree_v4(&genome, mood);
                        for px in [256, 48] {
                            let image = rasterize_tree(&tree, px, options);
                            assert!(image.is_ok(), "{mood:?} at {px} px");
                        }
                    }
                }
            });
        }
    });
}

#[test]
fn version_4_never_reads_the_bytes_kept_for_depth_and_colour() {
    let kept: Vec<usize> = (6144..6176)
        .chain(12288..12480)
        .chain(16000..16002)
        .collect();
    for genome in genomes(3, 15) {
        let base = render_tree_v4(&genome, Mood::Neutral);
        for &i in &kept {
            let mut g = genome.clone();
            g[i] ^= 0xff;
            assert_eq!(render_tree_v4(&g, Mood::Neutral), base, "byte {i}");
        }
    }
}
