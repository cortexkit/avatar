//! Version 4's own checks: the even and the lopsided outlines, creatures
//! that draw in every mood, nothing loose beside a body, the choices version
//! 4 keeps from version 3, and the bytes version 4 must never read.

use avatar_svg::Mood;

use crate::fit::fit;
use crate::grid::{Mask, AX, CELLS, CH, CW, N};
use crate::grow::frame::Tame;
use crate::grow::genes;
use crate::render::finish;
use crate::sprite::{Built, MOODS};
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
    for seed in 0..600 {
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
    for seed in 2000..2300 {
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
                (names, b.markings())
            })
        };
        let (a, b) = (shows(&a), shows(&b));
        assert_eq!(a.0, b.0, "seed {seed}");
        // A few lose their markings to a limb that grew over them; none
        // gains any.
        assert!(a.1 > 0 || b.1 == 0, "seed {seed} gains markings");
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

/// Prints how often a creature gives back what it grew to fit its frame. A
/// measurement, not a check: run it on its own with `--ignored --nocapture`.
#[test]
#[ignore]
fn count_what_grown_creatures_give_back() {
    for crook in [false, true] {
        let mut counts = std::collections::BTreeMap::new();
        for seed in 0..1000 {
            let bytes = if crook { crooked(seed) } else { genome(seed) };
            let c = decode_v4(&bytes);
            let first = c.grown.as_ref().expect("a grown creature").picks.lim;
            built(&c, Mood::Neutral, |b| {
                let (calm, lim) = (b.ctx.calm, b.ctx.lim);
                for (name, on) in [
                    ("body", calm.body > 0),
                    ("body all", calm.body == 6),
                    ("top", calm.top),
                    ("bend", calm.bend > 0),
                    ("limbs plain", calm.tame == [Tame::Plain; 4]),
                    ("top reaching", calm.tame[0] == Tame::Reaching),
                    ("top plain", calm.tame[0] == Tame::Plain),
                    ("arm reaching", calm.tame[1] == Tame::Reaching),
                    ("arm plain", calm.tame[1] == Tame::Plain),
                    ("leg reaching", calm.tame[2] == Tame::Reaching),
                    ("leg plain", calm.tame[2] == Tame::Plain),
                    ("tail reaching", calm.tame[3] == Tame::Reaching),
                    ("tail plain", calm.tame[3] == Tame::Plain),
                    ("arm", lim.arm > first.arm),
                    ("wing", lim.wing > first.wing),
                    ("tail", lim.tail > first.tail),
                    ("leg", lim.leg > first.leg),
                    ("ears", lim.top > first.top),
                ] {
                    *counts.entry(name).or_insert(0) += i32::from(on);
                }
            });
        }
        println!("crooked {crook}, of 1000: {counts:?}");
    }
}

/// Prints how uneven the bodies of the strongest lopsided creatures are, by
/// their main form: the share of the body's cells whose mirror image is not
/// in it. A measurement, as above.
#[test]
#[ignore]
fn measure_the_most_lopsided_bodies() {
    let mut by: std::collections::BTreeMap<String, Vec<(i32, u64)>> = Default::default();
    for seed in 0..1000 {
        let c = decode_v4(&crooked(seed));
        let form = c.grown.as_ref().and_then(|g| g.lopsided.as_ref());
        let kind = format!("{:?}", form.expect("a lopsided creature").forms[0].kind);
        let odd = built(&c, Mood::Neutral, |b| {
            let mut m = Mask::new();
            for i in [Some(b.ctx.head), b.ctx.torso].into_iter().flatten() {
                m.union(&b.ctx.parts[i].mask);
            }
            let cells = m.cells();
            let odd = cells.iter().filter(|&&c| {
                let x = c % CW;
                !m.at(c - x + CW - 1 - x)
            });
            (1000 * odd.count() / cells.len()) as i32
        });
        by.entry(kind).or_default().push((odd, seed));
    }
    for (kind, mut list) in by {
        list.sort_unstable();
        let at = |k: usize| list[list.len() * k / 10];
        println!(
            "{kind}: {} bodies, thousandths uneven {:?}, least {:?}",
            list.len(),
            (0..10).map(|k| at(k).0).collect::<Vec<_>>(),
            &list[..12]
        );
    }
}

#[test]
#[ignore]
fn dump() {
    let mut bytes = genome(0);
    if let Ok(seed) = std::env::var("SEED") {
        bytes = genome(seed.parse().expect("a number"));
    } else {
        let path = std::env::var("GENOME").expect("the path of a .hex file");
        let hex = std::fs::read_to_string(path).expect("a genome file");
        let hex = hex.trim().as_bytes();
        let digit = |c: u8| (c as char).to_digit(16).expect("a hex digit") as u8;
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = digit(hex[2 * i]) << 4 | digit(hex[2 * i + 1]);
        }
    }
    for c in [decode_v3(&bytes), decode_v4(&bytes)] {
        built(&c, Mood::Neutral, |b| {
            println!("{:?} {:?} {:?}", b.ctx.calm, b.ctx.lim, b.ctx.f);
            println!("{:?}", b.ctx.g);
            for (i, p) in b.ctx.parts.iter().enumerate() {
                println!("{} {} z {}", (b'a' + i as u8) as char, p.name, p.z);
            }
            for y in 16..43 {
                let row: String = (8..40)
                    .map(|x| {
                        let c = (y * CW + x) as usize;
                        if b.ctx.face.iter().any(|e| e.x == x && e.y == y) {
                            '*'
                        } else if b.comp.own[c] < 0 {
                            '.'
                        } else {
                            (b'a' + b.comp.own[c] as u8) as char
                        }
                    })
                    .collect();
                println!("{y} {row}");
            }
        });
    }
}

/// Prints how many bits of each of version 4's regions change the neutral
/// drawing, over 60 genomes. A measurement, as above.
#[test]
#[ignore]
fn count_the_bits_each_region_uses() {
    let regions = [
        ("lopsided", genes::LOPSIDED),
        ("body", genes::BODY),
        ("top", genes::TOP),
        ("arms", genes::ARMS),
        ("wings", genes::WINGS),
        ("legs", genes::LEGS),
        ("tail", genes::TAIL),
        ("marks", genes::MARKS),
        ("belly", genes::BELLY),
        ("shade", genes::SHADE),
        ("coat", genes::COAT),
        ("face", genes::FACE),
        ("end", genes::END),
    ];
    let mut rows = Vec::new();
    for seed in 5000..5030 {
        let mut bytes = genome(seed);
        let base = render_tree_v4(&bytes, Mood::Neutral);
        let used: Vec<usize> = regions
            .windows(2)
            .map(|pair| {
                (pair[0].1 * 8..pair[1].1 * 8)
                    .filter(|bit| {
                        bytes[bit / 8] ^= 1 << (bit % 8);
                        let changed = render_tree_v4(&bytes, Mood::Neutral) != base;
                        bytes[bit / 8] ^= 1 << (bit % 8);
                        changed
                    })
                    .count()
            })
            .collect();
        rows.push(used);
    }
    for (k, (name, _)) in regions[..regions.len() - 1].iter().enumerate() {
        let mut list: Vec<usize> = rows.iter().map(|r| r[k]).collect();
        list.sort_unstable();
        println!(
            "{name}: least {}, median {}, most {}",
            list[0],
            list[list.len() / 2],
            list[list.len() - 1]
        );
    }
    let mut sums: Vec<usize> = rows.iter().map(|r| r.iter().sum()).collect();
    sums.sort_unstable();
    println!(
        "all: {} {} {}",
        sums[0],
        sums[sums.len() / 2],
        sums[sums.len() - 1]
    );
}

/// Prints how large the markings are that show at versions 3 and 4, in
/// cells, over the creatures whose genes ask for spots or patches.
#[test]
#[ignore]
fn measure_the_markings() {
    let mut sizes = [Vec::new(), Vec::new()];
    let mut lost = Vec::new();
    for seed in 0..1000 {
        let bytes = genome(seed);
        let [a, b] = [decode_v3(&bytes), decode_v4(&bytes)]
            .map(|c| built(&c, Mood::Neutral, |b| b.markings()));
        if a > 0 {
            sizes[0].push(a);
            sizes[1].push(b);
            if b == 0 {
                lost.push(seed);
            }
        }
        assert!(a > 0 || b == 0, "seed {seed} gains markings");
    }
    for (name, list) in ["3", "4"].into_iter().zip(&mut sizes) {
        list.sort_unstable();
        let at = |k: usize| list[(list.len() - 1) * k / 10];
        println!(
            "version {name}: {:?} of {}",
            (0..=10).map(at).collect::<Vec<_>>(),
            list.len()
        );
    }
    println!("lost: {lost:?}");
}

/// Prints the median time to draw and rasterize a critter at 288 px, as
/// `avatar::render_image` does, at version 3 and at version 4, over 100
/// genomes in the neutral mood. A measurement, as above.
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

/// Prints how many two by two checkerboards creatures show inside their
/// outline at versions 3 and 4. A measurement, as above.
#[test]
#[ignore]
fn measure_the_checkerboards() {
    let count = |b: &Built| {
        let (col, own) = (&b.comp.col, &b.comp.own);
        let cw = CW as usize;
        (0..CELLS - cw - 1)
            .filter(|&c| {
                [c, c + 1, c + cw, c + cw + 1].iter().all(|&c| own[c] >= 0)
                    && col[c] == col[c + cw + 1]
                    && col[c + 1] == col[c + cw]
                    && col[c] != col[c + 1]
            })
            .count()
    };
    let mut lists = [Vec::new(), Vec::new()];
    for seed in 0..1000 {
        let bytes = genome(seed);
        lists[0].push((built(&decode_v3(&bytes), Mood::Neutral, count), seed));
        lists[1].push((built(&decode_v4(&bytes), Mood::Neutral, count), seed));
    }
    for (name, list) in ["3", "4"].into_iter().zip(&mut lists) {
        list.sort_unstable();
        let at = |k: usize| list[(list.len() - 1) * k / 20].0;
        println!(
            "version {name}: {:?}, most {:?}",
            (0..=20).map(at).collect::<Vec<_>>(),
            &list[list.len() - 8..]
        );
    }
}
