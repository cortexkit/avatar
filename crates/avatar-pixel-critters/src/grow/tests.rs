//! Version 4's own checks: the even and the lopsided outlines, creatures
//! that draw in every mood, nothing loose beside a body, the choices version
//! 4 keeps from version 3, and the bytes version 4 must never read.

use avatar_svg::Mood;

use crate::fit::fit;
use crate::genes::TopKind;
use crate::grid::{Mask, AX, CELLS, CH, CW, N};
use crate::grow::genes;
use crate::render::finish;
use crate::sprite::{Built, Car, MOODS};
use crate::{decode_v3, decode_v4, render_tree_v4, Creature, GENOME_LEN};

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

/// The same genome with the strongest lopsided strength.
pub(super) fn crooked(seed: u64) -> Box<[u8; GENOME_LEN]> {
    let mut bytes = genome(seed);
    bytes[genes::LOPSIDED] = 255;
    bytes[genes::LOPSIDED + 3] = 255;
    bytes
}

/// Passes the finished creature of one mood to `check`.
pub(super) fn built<T>(c: &Creature, mood: Mood, check: impl FnOnce(&Built) -> T) -> T {
    let mut memo = c.memo();
    let fit = fit(&mut memo, Some(mood));
    let sprite = finish(&mut memo, &fit, mood);
    check(&sprite.built)
}

fn whole(b: &Built) -> Mask {
    let mut m = Mask::new();
    for p in &b.ctx.parts {
        m.union(&p.mask);
    }
    m
}

/// The pieces a mask falls into, cells that touch at a corner being joined.
fn pieces(m: &Mask) -> Vec<Vec<i32>> {
    let mut seen = Mask::new();
    let mut out = Vec::new();
    for start in 0..CELLS as i32 {
        if !m.at(start) || seen.at(start) {
            continue;
        }
        seen.set_at(start);
        let mut list = vec![start];
        let mut next = 0;
        while next < list.len() {
            let c = list[next];
            next += 1;
            for (dx, dy) in crate::compose::NB8 {
                let n = c + dy * CW + dx;
                if m.at(n) && !seen.at(n) {
                    seen.set_at(n);
                    list.push(n);
                }
            }
        }
        out.push(list);
    }
    out
}

#[test]
fn nothing_floats_beside_the_creature() {
    let mut loose = Vec::new();
    for seed in 0..400 {
        for bytes in [genome(seed), crooked(seed)] {
            let c = decode_v4(&bytes);
            for mood in [Mood::Neutral, Mood::Happy, Mood::Sad] {
                built(&c, mood, |b| {
                    let mut all = pieces(&whole(b));
                    all.sort_by_key(|p| p.len());
                    all.pop();
                    for piece in all {
                        let names: Vec<&str> = b
                            .ctx
                            .parts
                            .iter()
                            .filter(|p| p.mask.at(piece[0]))
                            .map(|p| p.name.as_str())
                            .collect();
                        loose.push(format!("seed {seed} {mood:?}: {names:?} {}", piece.len()));
                    }
                });
            }
        }
    }
    assert!(loose.is_empty(), "{}: {loose:#?}", loose.len());
}

#[test]
fn every_creature_fits_its_frame_at_rest() {
    // The last ones fit only with version 3's outline.
    for seed in (0..600).chain([635, 1364, 1616, 1862, 1977, 2706, 3618]) {
        for bytes in [genome(seed), crooked(seed)] {
            built(&decode_v4(&bytes), Mood::Neutral, |b| {
                let boxes: Vec<_> = b
                    .ctx
                    .parts
                    .iter()
                    .map(|p| (&p.name, p.mask.bounds()))
                    .collect();
                assert!(
                    b.bounds.w <= N && b.bounds.h <= N,
                    "seed {seed}: {:?} {:?} {boxes:?}",
                    b.bounds,
                    b.ctx.calm
                );
            });
        }
    }
}

#[test]
fn random_genomes_draw_in_every_mood() {
    // A tree is a grid of cells and has no size of its own: it is the same
    // at 256 and at 48 pixels, where each cell takes 10 and 2.
    use avatar_raster::{rasterize_tree, Alpha, GroundShadow, ImageOptions};
    let options = ImageOptions {
        ground_shadow: GroundShadow::Drop,
        alpha: Alpha::Premultiplied,
    };
    for seed in 1000..1300 {
        let bytes = genome(seed);
        for mood in MOODS {
            let tree = render_tree_v4(&bytes, mood);
            assert!(!tree.primitives.is_empty(), "seed {seed} {mood:?}");
            for px in [256, 48] {
                let image = rasterize_tree(&tree, px, &options);
                assert!(image.is_ok(), "seed {seed} {mood:?} {px}");
            }
        }
    }
}

/// The cells of a part in the rows above the head, from the tip down, each
/// row as columns counted from the tip's first cell. Beside the head the
/// pits between it and the part are filled, and those depend on the pose.
fn standing_rows(b: &Built, name: &str) -> Vec<Vec<i32>> {
    let Some(p) = b.ctx.parts.iter().find(|p| p.name == name) else {
        return Vec::new();
    };
    let head = b.ctx.parts[b.ctx.head].mask.bounds().expect("a head");
    let rows: Vec<Vec<i32>> = (0..head.y0)
        .map(|y| (0..CW).filter(|&x| p.mask.has(x, y)).collect())
        .filter(|row: &Vec<i32>| !row.is_empty())
        .collect();
    let tip = rows.first().map_or(0, |r| r[0]);
    let from_tip = |r: &Vec<i32>| r.iter().map(|x| x - tip).collect();
    rows.iter().map(from_tip).collect()
}

#[test]
fn a_mood_lifts_ears_and_horns_without_reshaping_them() {
    let mut raised = 0;
    for seed in 0..700 {
        let mut bytes = genome(seed);
        // A lopsided body bends what stands on it with the pose.
        bytes[genes::LOPSIDED] = 0;
        let c = decode_v4(&bytes);
        let horned = matches!(
            c.genes.top.kind,
            TopKind::Horns | TopKind::Bull | TopKind::Knobs | TopKind::Antlers
        );
        // The names of its parts, and which side stands as it does at rest.
        let names = match c.genes.top.kind {
            TopKind::Long | TopKind::Cat | TopKind::Lynx | TopKind::Bat => ["ear-r", "ear-l"],
            TopKind::Horns | TopKind::Bull | TopKind::Knobs => ["horn-r", "horn-l"],
            TopKind::Antlers => ["antler-r", "antler-l"],
            TopKind::Antennae => ["antenna-r", "antenna-l"],
            _ => continue,
        };
        // A flopped ear stands up only when it is raised.
        let flopped = c.genes.top.kind == TopKind::Long && c.genes.top.quirk == 3;
        for name in &names[usize::from(flopped)..] {
            let rest = built(&c, Mood::Neutral, |b| standing_rows(b, name));
            for mood in MOODS {
                built(&c, mood, |b| {
                    let up = match b.ctx.pose.ears {
                        Car::Rest => 0,
                        Car::Up => i32::from(!horned),
                        _ if horned => 0,
                        _ => return,
                    };
                    let rows = standing_rows(b, name);
                    // The head of a pose may stand a row or two higher beside
                    // the root.
                    let at = format!("seed {seed} {mood:?} {name}");
                    assert!(rows.len() + 2 >= rest.len(), "{at}: {rows:?} {rest:?}");
                    let both = rest.len().min(rows.len());
                    assert_eq!(rows[..both], rest[..both], "{at}");
                    raised += up;
                });
            }
        }
    }
    assert!(raised > 200, "{raised} raised ears");
}

#[test]
fn at_strength_0_the_body_is_its_own_mirror_image() {
    for seed in 0..300 {
        let mut bytes = genome(seed);
        bytes[genes::LOPSIDED] = 0;
        built(&decode_v4(&bytes), Mood::Neutral, |b| {
            for i in [Some(b.ctx.head), b.ctx.torso].into_iter().flatten() {
                let m = &b.ctx.parts[i].mask;
                assert!(*m == m.mirrored(), "seed {seed}: {}", b.ctx.parts[i].name);
            }
        });
    }
}

#[test]
fn the_most_lopsided_creatures_have_level_eyes_inside_the_outline() {
    let mut bent = 0;
    for seed in 0..600 {
        built(&decode_v4(&crooked(seed)), Mood::Neutral, |b| {
            let f = &b.ctx.f;
            let pair: Vec<_> = f.eyes.iter().filter(|e| !e.third && e.side != 0).collect();
            assert!(pair.windows(2).all(|p| p[0].y == p[1].y), "seed {seed}");
            let all = whole(b);
            let (dx, dy) = (b.ctx.fdx + b.ctx.head_dx + b.ctx.face_dx.0, b.ctx.fdy);
            for e in &f.eyes {
                for y in e.y..e.y + e.h {
                    for x in e.x - 1..=e.x + e.w {
                        assert!(all.has(x + dx, y + dy), "seed {seed}: ({x}, {y}) {f:?}");
                    }
                }
            }
            let even = (0..CH).all(|y| (0..AX).all(|x| all.has(x, y) == all.has(CW - 1 - x, y)));
            bent += i32::from(!even);
        });
    }
    assert!(bent > 500, "{bent} of 600 are lopsided");
}

#[test]
fn version_4_keeps_version_3_kinds_counts_and_colours() {
    for seed in 2000..2600 {
        let bytes = genome(seed);
        let (a, b) = (decode_v3(&bytes), decode_v4(&bytes));
        assert_eq!(
            format!("{:?}", a.genes),
            format!("{:?}", b.genes),
            "seed {seed}"
        );
        assert_eq!(
            format!("{:?}", a.palette),
            format!("{:?}", b.palette),
            "seed {seed}"
        );
        assert_eq!(a.drawn_face(), b.drawn_face(), "seed {seed}");
        // The parts drawn, and what the face shows.
        let shows = |c: &Creature| {
            built(c, Mood::Neutral, |b| {
                let mut names: Vec<String> = b.ctx.parts.iter().map(|p| p.name.clone()).collect();
                names.extend(b.ctx.face.iter().map(|e| e.group.to_owned()));
                names.sort();
                names.dedup();
                (names, !b.markings().is_empty())
            })
        };
        assert_eq!(shows(&a), shows(&b), "seed {seed}: parts, or markings");
    }
}

#[test]
fn version_4_reads_none_of_the_depth_or_background_bytes() {
    for seed in 3000..3060 {
        let bytes = genome(seed);
        let mut other = bytes.clone();
        for i in (6144..6176).chain(12288..12480).chain(16000..16002) {
            other[i] = other[i].wrapping_add(97);
        }
        for mood in [Mood::Neutral, Mood::Happy, Mood::Blocked] {
            assert_eq!(
                render_tree_v4(&bytes, mood),
                render_tree_v4(&other, mood),
                "seed {seed} {mood:?}"
            );
        }
    }
}

// The regions stay inside bytes 2,048 to 3,071.
const _: () = assert!(genes::END <= 3072);

/// Prints the median time to draw and rasterize a critter at 288 px, as
/// `avatar::render_image` does, at version 3 and at version 4, over 100
/// genomes in the neutral mood. A measurement, not a check: run it on its
/// own in release mode with `--ignored --nocapture`.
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
    let median = |draw: &dyn Fn(&[u8; GENOME_LEN]) -> avatar_svg::RenderTree, whole: bool| {
        let mut times: Vec<f64> = genomes
            .iter()
            .map(|g| {
                let start = Instant::now();
                let tree = draw(g);
                if whole {
                    let image = rasterize_tree(&tree, 288, &options);
                    assert!(!image.expect("a critter rasterizes").pixels.is_empty());
                }
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    // A first pass warms the caches for both.
    for whole in [false, true, true] {
        let v3 = median(&|g| crate::render_tree_v3(g, Mood::Neutral), whole);
        let v4 = median(&|g| render_tree_v4(g, Mood::Neutral), whole);
        let what = if whole {
            "render_image at 288 px"
        } else {
            "the tree alone"
        };
        println!("{what}, median of 100: version 3 {v3:.3} ms, version 4 {v4:.3} ms");
    }
}
