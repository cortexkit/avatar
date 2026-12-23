//! Version 4's own checks: what it keeps from version 3, what it never
//! reads, and the shape of a lopsided toy.

use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;

use super::genes;
use crate::build::{build, build_grown, Toy};
use crate::decode::{decode_grown, decode_in, Traits};
use crate::geom::sdist;
use crate::render_tree_v4;

type Genome = [u8; GENOME_LEN];

const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

/// Random genomes from a fixed sequence.
fn genomes(n: usize, seed: u64) -> Vec<Box<Genome>> {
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

fn v4(genome: &Genome) -> Toy {
    build_grown(decode_in(genome, None), &decode_grown(genome, None))
}

/// What version 4 must keep of version 3's traits: every kind and every
/// count the genome picks, and how the toy carries its moods.
fn choices(t: &Traits) -> String {
    format!(
        "{:?}",
        [
            format!("{} {} {:?}", t.plan, t.stacked, t.tone),
            format!("{} {:?} {:?}", t.ears.kind, t.ears.inner, t.ears.tip),
            format!(
                "{} {:?} {:?} {:?}",
                t.top.kind, t.top.yarn, t.top.count, t.top.tines
            ),
            format!("{} {:?}", t.arms.kind, t.arms.paw),
            format!("{} {:?} {:?}", t.legs.kind, t.legs.pads, t.legs.count),
            format!("{} {} {:?}", t.tail.kind, t.tail.side, t.tail.tip),
            format!("{:?} {} {}", t.stripes, t.patches.belly, t.patches.spots),
            format!("{} {}", t.patches.mend, t.patches.spot_layout),
            format!("{} {} {}", t.eyes.kind, t.eyes.count, t.eyes.mount),
            format!("{:?} {:?} {:?}", t.eyes.iris, t.eyes.pupil, t.eyes.felt),
            format!("{:?} {} {}", t.eyes.look, t.eyes.lid, t.eyes.wonk),
            format!("{} {:?}", t.snout.kind, t.snout.yarn),
            format!("{} {:?} {}", t.nose.kind, t.nose.shape, t.mouth.kind),
            format!("{} {} {:?}", t.brows.rest, t.cheeks.kind, t.colour),
            format!("{} {:?}", t.mood_side, t.temper),
        ]
    )
}

#[test]
fn version_4_keeps_version_3s_kinds_counts_and_colours() {
    for genome in genomes(200, 21) {
        let (three, four) = (build(decode_in(&genome, None)), v4(&genome));
        assert_eq!(choices(&four.t), choices(&three.t));
        assert_eq!(format!("{:?}", four.pal), format!("{:?}", three.pal));
        // The same parts, by name, and the same features on the face.
        let names = |g: &Toy| {
            let mut names: Vec<_> = g.parts.iter().map(|p| p.id.clone()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&four), names(&three));
        assert_eq!(four.joint_buttons.len(), three.joint_buttons.len());
        let has = |g: &Toy| {
            let f = g.face();
            (f.eyes.len(), f.nose.is_some(), f.cheeks.is_some())
        };
        assert_eq!(has(&four), has(&three));
    }
}

#[test]
fn a_toy_at_strength_0_is_its_own_mirror_image() {
    for mut genome in genomes(150, 22) {
        genome[genes::LOPSIDED] = 0;
        let toy = v4(&genome);
        assert!(toy.bend.is_none());
        for part in toy.parts.iter().filter(|p| p.kind == "piece") {
            let o = &part.outline;
            let n = o.len();
            assert_eq!(o[0][0], 0.0);
            for i in 1..n {
                let (a, b) = (o[i], o[n - i]);
                assert_eq!((a[0], a[1]), (-b[0], b[1]), "{} point {i}", part.id);
            }
        }
    }
}

#[test]
fn the_most_lopsided_toys_keep_their_eyes_level_and_inside_them() {
    for mut genome in genomes(200, 23) {
        genome[genes::LOPSIDED] = 255;
        genome[genes::LOPSIDED + 1] = 255;
        let toy = v4(&genome);
        assert!(toy.bend.is_some());
        let f = toy.face();
        let (first, last) = (f.eyes[0], f.eyes[f.eyes.len() - 1]);
        assert!((first.y - last.y).abs() < 1e-9, "{first:?} {last:?}");
        // An eye on a stalk or a bump lies inside the ball that holds it.
        let inside = |e: &crate::build::EyeSpot| {
            let holder = toy
                .parts
                .iter()
                .rfind(|p| match e.rig {
                    None => p.kind == "piece",
                    Some(rig) => p.rig == rig && p.kind == "ring",
                })
                .expect("something holds the eye");
            sdist([e.x, e.y], &holder.outline) < -e.r
        };
        assert!(f.eyes.iter().all(inside), "{} {:?}", toy.t.plan, f.eyes);
        // Not its own mirror image.
        let uneven = toy.parts.iter().filter(|p| p.kind == "piece").any(|p| {
            let o = &p.outline;
            (1..o.len()).any(|i| {
                let (a, b) = (o[i], o[o.len() - i]);
                (a[0] + b[0]).abs() > 1.0 || (a[1] - b[1]).abs() > 1.0
            })
        });
        assert!(uneven);
    }
}

/// Whatever is sewn on as a tube has the middle of its base inside a stuffed
/// piece, or outside its edge by no more than a quarter of the tube's
/// half-width, so that nothing floats beside its toy.
#[test]
fn every_limb_is_sewn_to_its_toy() {
    for mut genome in genomes(400, 27) {
        for strength in [0, 255] {
            genome[genes::LOPSIDED] = strength;
            let toy = v4(&genome);
            for p in &toy.parts {
                let Some(tube) = &p.tube else { continue };
                // Tines and leaves grow from an antler or a stalk, and a
                // lining from its ear.
                if p.id.starts_with("tine-") || p.id.contains("leaf") || p.id.contains("inner") {
                    continue;
                }
                let root = tube.spine[0];
                let deep = toy
                    .parts
                    .iter()
                    .filter(|q| q.kind == "piece")
                    .map(|q| sdist(root, &q.outline))
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    deep < 0.25 * tube.ws[0],
                    "{} {} at {strength}: {deep}",
                    p.id,
                    p.cls
                );
            }
        }
    }
}

#[test]
fn three_hundred_genomes_draw_in_every_mood_at_both_sizes() {
    for genome in genomes(300, 24) {
        for mood in MOODS {
            for px in [256, 48] {
                let tree = render_tree_v4(&genome, mood, Some(px));
                assert!(!tree.primitives.is_empty());
            }
        }
    }
}

#[test]
fn version_4_never_reads_the_bytes_kept_for_depth_and_colour() {
    let kept = (6144..6176).chain(12288..12480).chain(16000..16002);
    let kept: Vec<usize> = kept.collect();
    for genome in genomes(3, 25) {
        let base = render_tree_v4(&genome, Mood::Neutral, None);
        for &i in &kept {
            let mut g = genome.clone();
            g[i] ^= 0xff;
            assert_eq!(render_tree_v4(&g, Mood::Neutral, None), base, "byte {i}");
        }
    }
}

#[test]
fn a_grown_face_is_as_large_against_its_toy_as_version_3s() {
    for genome in genomes(200, 26) {
        let toy = v4(&genome);
        // The eyes on stalks are drawn a little smaller than on the face.
        if toy.face().off_face {
            continue;
        }
        let kept = toy.kept.as_ref().expect("a grown toy has kept a face");
        let r = toy.face().r / super::kept::measure(&toy);
        assert!(r > 0.9 * kept.r, "{} {r} {}", toy.t.plan, kept.r);
    }
}
