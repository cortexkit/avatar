//! Version 6's own checks: what it keeps from version 5, what it never
//! reads, and the shapes of even and of lopsided creatures.

use super::*;
use crate::wild::{draw_full, mood, outline_at, probe_genome, render_tree};
use crate::Mood;

/// The strongest lopsided strength, whatever the other genes say.
fn crooked(seed: u64) -> [u8; GENOME_LEN] {
    let mut bytes = probe_genome(seed);
    bytes[genes::LOPSIDED] = 255;
    bytes[genes::LOPSIDED + 3] = 255;
    bytes
}

/// The same genome at strength 0.
fn even(seed: u64) -> [u8; GENOME_LEN] {
    let mut bytes = probe_genome(seed);
    bytes[genes::LOPSIDED] = 0;
    bytes
}

fn grown(bytes: &[u8; GENOME_LEN]) -> Grown {
    decode(bytes).grown.expect("version 6 grows its creature")
}

#[test]
fn at_strength_0_the_outline_is_its_own_mirror_image() {
    for seed in 0..200 {
        let g = grown(&even(seed));
        assert!(g.lopsided.is_none());
        for pts in [&g.outline, &g.trunk] {
            let n = pts.len();
            let half = n / 2;
            assert_eq!((n % 2, pts[0].0, pts[half].0), (0, 0.0, 0.0), "seed {seed}");
            for i in 1..half {
                let (a, b) = (pts[i], pts[n - i]);
                assert_eq!((a.0, a.1), (-b.0, b.1), "seed {seed}, point {i} of {n}");
            }
        }
    }
}

#[test]
fn at_strength_1_the_eyes_are_level_and_inside_the_outline() {
    let mut seen = 0;
    for seed in 0..200 {
        let c = decode(&crooked(seed));
        let g = c.grown.as_ref().expect("version 6 grows its creature");
        assert!(g.lopsided.is_some());
        let Some(face) = &g.face else { continue };
        seen += 1;
        let p = face.placement;
        let body = Poly::new(&g.outline, 1);
        for x in [p.fx - p.ipd, p.fx + p.ipd] {
            let depth = -body.sdf(x, p.eye_y);
            assert!(depth >= p.r, "seed {seed}: {depth} for an eye of {}", p.r);
        }
        // Both eyes are drawn at one height, but for the hair's breadth by
        // which the pupil of a smaller eye sits higher in its white.
        let tree = draw_full(&c, Mood::Neutral, 120.0, 120.0, Generation::V6);
        let heights: Vec<i64> = tree
            .iter()
            .filter(|q| q.label == "wild-eye-pupil")
            .filter_map(|q| match q.shape {
                crate::Shape::Ellipse { cy, .. } => Some(cy),
                _ => None,
            })
            .collect();
        if let ([left, right], false) = (
            heights.as_slice(),
            matches!(c.eyes, crate::wild::face::EyeKind::Uneven),
        ) {
            assert!((left - right).abs() < 100, "seed {seed}: {left} {right}");
        }
    }
    assert!(seen > 190);
}

#[test]
fn a_creature_at_strength_1_is_plainly_crooked() {
    // The middle of the outline, row by row, wanders from the axis of the
    // even creature, or one side of the top rises over the other's.
    for seed in 0..200 {
        let g = grown(&crooked(seed));
        let (left, top, right, bottom) = wild::bbox(&g.outline);
        let lopsided = g.lopsided.as_ref().expect("the strongest strength");
        let shown: f64 = (1..20)
            .filter_map(|i| {
                let y = top + (bottom - top) * f64::from(i) / 20.0;
                let rows = wild::extents_at(&g.outline, y);
                Some((rows.first()?.0 + rows.last()?.1).abs())
            })
            .fold(0.0, f64::max);
        let least = 0.12 * (right - left).min(bottom - top) * lopsided.scale;
        assert!(shown > least, "seed {seed}: {shown} of {least}");
    }
}

#[test]
fn random_genomes_draw_in_every_mood() {
    // Version 6 draws one tree for every size, as the earlier versions do;
    // the sizes themselves are checked where trees are rastered.
    for seed in 1000..1300 {
        let bytes = probe_genome(seed);
        for mood in mood::ALL {
            let tree = render_tree(&bytes, mood, Generation::V6);
            assert!(tree.primitives.len() > 1, "seed {seed} {mood:?}");
        }
    }
}

#[test]
fn version_6_keeps_version_5s_kinds_counts_and_colours() {
    for seed in 2000..2300 {
        let bytes = probe_genome(seed);
        let old = crate::wild::decode_genome_in(&bytes, Scheme::of_genome(&bytes));
        let new = decode(&bytes);
        let picks = |c: &Creature| {
            (
                (format!("{:?} {:?}", c.eyes, c.mouth), c.face_style.brow),
                (c.wb.spokes.len(), c.exts.len(), c.ext_fills.clone()),
                (c.recipe, c.hue.to_bits(), c.topology, c.belly_variant),
                (
                    c.voronoi,
                    c.sites.iter().map(|s| s.shade).collect::<Vec<_>>(),
                ),
            )
        };
        assert_eq!(picks(&new), picks(&old), "seed {seed}");

        // The drawn parts: as many of each, in the same colours. Version 6
        // leaves out a brow that the body would hide, which version 5 draws.
        let parts = |c: &Creature, generation| {
            let mut parts: Vec<String> = draw_full(c, Mood::Neutral, 120.0, 120.0, generation)
                .iter()
                .filter(|p| p.label != "wild-voronoi-cell" && p.label != "wild-mood-brow")
                .map(|p| {
                    let stroke = p.stroke.as_ref().map(|s| s.color);
                    format!("{} {:?} {stroke:?}", p.label, p.paint)
                })
                .collect();
            parts.sort();
            parts
        };
        assert_eq!(
            parts(&new, Generation::V6),
            parts(&old, Generation::V5),
            "seed {seed}"
        );
    }
}

#[test]
fn version_6_never_reads_the_bytes_kept_for_depth_and_background() {
    for seed in 3000..3020 {
        let bytes = probe_genome(seed);
        let mut other = bytes;
        for i in (6144..6176).chain(12288..12480).chain(16000..16002) {
            other[i] = other[i].wrapping_add(97);
        }
        for mood in [Mood::Neutral, Mood::Happy, Mood::Blocked] {
            assert_eq!(
                render_tree(&bytes, mood, Generation::V6),
                render_tree(&other, mood, Generation::V6),
                "seed {seed} {mood:?}"
            );
        }
    }
}

#[test]
fn a_grown_face_is_nearly_as_large_as_version_5s() {
    let mut small = 0;
    for seed in 4000..4300 {
        let bytes = even(seed);
        let c = decode(&bytes);
        let old = outline_at(&c, 120.0, 120.0, Generation::V5);
        let style = &c.face_style;
        let was = face_placement(&old, style.mouth_w, style.mouth_d, 120.0, Generation::V5);
        let is = c.grown.as_ref().and_then(|g| g.face);
        assert_eq!(was.is_some(), is.is_some(), "seed {seed}");
        if let (Some(was), Some(is)) = (was, is) {
            assert_eq!(was.mouth_fits, is.placement.mouth_fits, "seed {seed}");
            assert!(is.placement.r > 0.6 * was.r, "seed {seed}");
            small += usize::from(is.placement.r < 0.9 * was.r);
        }
    }
    assert!(small <= 15, "{small} of 300 faces came out small");
}

#[test]
fn at_least_half_of_a_drawn_brow_is_on_the_body() {
    for seed in 5000..5300 {
        let g = grown(&probe_genome(seed));
        let Some(face) = &g.face else { continue };
        let p = face.placement;
        let body = Poly::new(&g.outline, 1);
        for (show, offsets) in face.brows_show.into_iter().zip([
            mood::brow_offsets(Brows::Focus, p.r),
            mood::brow_offsets(Brows::Raised, p.r),
        ]) {
            for side in [-1.0, 1.0] {
                let eye = (p.fx + face.brows_dx + side * p.ipd, p.eye_y);
                let offsets = offsets.expect("these brows have offsets");
                let [a, b, c] = face::brow_curve(&face.form.brows, offsets, eye, p.r, side);
                let on = |t: f64| {
                    let q = face::on_curve(a, b, c, t);
                    body.sdf(q.0, q.1) < 0.0
                };
                let on: Vec<bool> = (0..=60).map(|k| on(f64::from(k) / 60.0)).collect();
                let count = on.iter().filter(|&&o| o).count();
                assert!(
                    !show || count >= 28,
                    "seed {seed}: {count} of 61 points show"
                );
            }
        }
    }
}

#[test]
fn a_layout_refuses_version_6() {
    let bytes = probe_genome(1);
    assert_eq!(
        crate::wild::Layout::from_genome(&bytes, Generation::V6).err(),
        Some(crate::wild::LayoutError::UnsupportedGeneration(
            Generation::V6
        ))
    );
}

// The regions stay inside bytes 2,048 to 3,071.
const _: () = assert!(genes::END <= 3072);
