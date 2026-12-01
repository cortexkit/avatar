//! Version 3 of the wild generator draws every creature exactly
//! mirror-symmetric: its body outline and its face. These tests check that
//! over 2,000 probe genomes, that the face search still places faces safely,
//! and that version 3 draws exactly what version 2 drew wherever version 2
//! already was symmetric.

use super::*;

/// How many probe genomes each test draws. About a quarter of them have the
/// merged silhouette that welds limbs onto the body, and enough of both kinds
/// are lopsided at version 2 for the sample to exercise each fix.
const SEEDS: u64 = 2_000;

/// The largest distance from a point of `outline` to the outline's mirror
/// image about the canvas axis x = 120, measured to the mirrored polygon's
/// edges rather than its points, so a mirror image sampled at different
/// places along the same curve still measures zero.
fn mirror_distance(outline: &[(f64, f64)]) -> f64 {
    let mirrored: Vec<(f64, f64)> = outline.iter().map(|&(x, y)| (240.0 - x, y)).collect();
    distance_to(outline, &mirrored)
}

/// The largest distance from a point of `points` to the closed polygon
/// `polygon`.
fn distance_to(points: &[(f64, f64)], polygon: &[(f64, f64)]) -> f64 {
    let n = polygon.len();
    let mut worst = 0.0_f64;
    for &(px, py) in points {
        let mut nearest = f64::MAX;
        for i in 0..n {
            let (ax, ay) = polygon[i];
            let (bx, by) = polygon[(i + 1) % n];
            let (ex, ey) = (bx - ax, by - ay);
            let length2 = ex * ex + ey * ey;
            let t = if length2 > 0.0 {
                (((px - ax) * ex + (py - ay) * ey) / length2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (dx, dy) = (ax + ex * t - px, ay + ey * t - py);
            nearest = nearest.min(dx * dx + dy * dy);
        }
        worst = worst.max(nearest.sqrt());
    }
    worst
}

/// Whether `c` draws the merged silhouette that welds its limbs onto the
/// body, as `draw_full` decides it.
fn is_merged(c: &Creature) -> bool {
    c.topology == 0 && !c.exts.is_empty()
}

fn face(outline: &[(f64, f64)], c: &Creature, generation: Generation) -> Option<FacePlacement> {
    face_placement(
        outline,
        c.face_style.mouth_w,
        c.face_style.mouth_d,
        120.0,
        generation,
    )
}

#[test]
fn version_3_outlines_are_mirror_symmetric() {
    let (mut plain, mut merged) = ((0, 0), (0, 0));
    for seed in 0..SEEDS {
        let c = decode_genome(&probe_genome(seed));
        let v3 = outline_at(&c, 120.0, 120.0, Generation::V3);
        let distance = mirror_distance(&v3);
        assert!(
            distance <= 1e-9,
            "seed {seed}: the version 3 outline is {distance} off its mirror image"
        );
        // Count the bodies version 2 drew visibly lopsided, which this
        // sample must contain for the check to mean anything.
        let lopsided = mirror_distance(&outline_at(&c, 120.0, 120.0, Generation::V2)) > 1.0;
        let kind = if is_merged(&c) {
            &mut merged
        } else {
            &mut plain
        };
        kind.0 += 1;
        kind.1 += usize::from(lopsided);
    }
    println!(
        "{} plain bodies ({} lopsided at version 2) and {} merged bodies ({} lopsided) are symmetric at version 3",
        plain.0, plain.1, merged.0, merged.1
    );
    assert!(plain.1 >= 5 && merged.1 >= 100, "{plain:?} {merged:?}");
}

#[test]
fn version_3_faces_sit_exactly_on_the_axis_wherever_version_2_placed_one() {
    let mut off_axis_at_version_2 = 0;
    for seed in 0..SEEDS {
        let c = decode_genome(&probe_genome(seed));
        let v2 = face(&outline_for(&c, 120.0, 120.0), &c, Generation::V2);
        let v3 = face(
            &outline_at(&c, 120.0, 120.0, Generation::V3),
            &c,
            Generation::V3,
        );
        match (v2, v3) {
            (_, Some(p)) => assert_eq!(p.fx, 120.0, "seed {seed}"),
            (Some(_), None) => panic!("seed {seed}: version 3 lost the face version 2 drew"),
            (None, None) => {}
        }
        if v2.is_some_and(|p| (p.fx - 120.0).abs() > 1.0) {
            off_axis_at_version_2 += 1;
        }
    }
    // The faces version 2 put on one lobe of the body must be in the sample.
    assert!(
        off_axis_at_version_2 >= 10,
        "only {off_axis_at_version_2} version 2 faces are off the axis"
    );
}

/// Version 3 changes only what version 2 drew asymmetrically. Two kinds of
/// genome are compared:
///
/// - Plain bodies whose version 2 outline already was symmetric, whose
///   version 2 face sat exactly on the axis, and where every row the face
///   search tries either had the axis on its widest gap or has the axis
///   outside the body. Version 3 builds the same outline, tries the same
///   candidate faces on the first kind of row and none on the second, and
///   version 2's face came from the first kind, so version 3 must draw
///   byte-identical trees in every mood. Without the row condition a centred
///   face can still move: a row that version 2 spent on one lobe while the
///   axis ran through the body can offer version 3 a better candidate on the
///   axis.
/// - Merged bodies whose version 2 outline already was symmetric. Version 3
///   traces their silhouette anew, as one half and its mirror image, so the
///   tree is not byte-identical, but the outline must not move.
#[test]
fn version_3_draws_version_2_wherever_version_2_already_was_symmetric() {
    let (mut plain, mut merged) = (0, 0);
    for seed in 0..SEEDS {
        let bytes = probe_genome(seed);
        let c = decode_genome(&bytes);
        let v2 = outline_for(&c, 120.0, 120.0);
        if mirror_distance(&v2) > 1e-9 {
            continue;
        }
        if is_merged(&c) {
            let v3 = outline_at(&c, 120.0, 120.0, Generation::V3);
            let moved = distance_to(&v2, &v3).max(distance_to(&v3, &v2));
            assert!(moved <= 1e-9, "seed {seed}: the outline moved by {moved}");
            merged += 1;
            continue;
        }
        let centred = face(&v2, &c, Generation::V2).is_some_and(|p| p.fx == 120.0);
        let rows_agree = face_rows(&v2).all(|y| {
            let axis_span = wild::extents_at(&v2, y)
                .into_iter()
                .find(|&(l, rgt)| l <= 120.0 && 120.0 <= rgt);
            axis_span.is_none() || wild::extent_at(&v2, y) == axis_span
        });
        if !(centred && rows_agree) {
            continue;
        }
        for mood in mood::ALL {
            assert_eq!(
                render_tree(&bytes, mood, Generation::V3),
                render_tree(&bytes, mood, Generation::V2),
                "seed {seed} in {mood:?}"
            );
        }
        plain += 1;
    }
    println!("{plain} plain genomes draw identically; {merged} merged outlines stay in place");
    assert!(plain >= 500, "only {plain} plain genomes compared");
    assert!(merged >= 20, "only {merged} merged outlines compared");
}

/// The face search guarantees, by construction, that both eyes fit inside
/// the body with room to spare, that they do not touch, and that a mouth is
/// drawn only where it fits. These are measured here on every version 3
/// face against the full-resolution outline, which the search itself does
/// not use.
#[test]
fn version_3_eyes_and_mouths_fit_inside_the_body() {
    let mut mouths = 0;
    for seed in 0..SEEDS {
        let c = decode_genome(&probe_genome(seed));
        let outline = outline_at(&c, 120.0, 120.0, Generation::V3);
        let Some(p) = face(&outline, &c, Generation::V3) else {
            continue;
        };
        let body = merge::Poly::new(&outline, 1);
        for x in [p.fx - p.ipd, p.fx + p.ipd] {
            let depth = -body.sdf(x, p.eye_y);
            assert!(
                depth >= p.r,
                "seed {seed}: an eye of radius {} has {depth} of room",
                p.r
            );
        }
        // The widest eye reaches about 1.25 r from its centre, so the search
        // caps r at the eye spacing over 1.45.
        assert!(p.r <= p.ipd / 1.45, "seed {seed}: the eyes touch");
        if p.mouth_fits {
            let (mouth_y, half) = (p.eye_y + p.r * 2.71, p.r * 0.8 * c.face_style.mouth_w);
            let deep = p.r * 0.62 * c.face_style.mouth_d;
            for (x, y) in [
                (p.fx - half, mouth_y),
                (p.fx + half, mouth_y),
                (p.fx, mouth_y + deep),
            ] {
                assert!(
                    body.sdf(x, y) < 0.0,
                    "seed {seed}: the mouth leaves the body"
                );
            }
            mouths += 1;
        }
    }
    assert!(mouths >= 1_500, "only {mouths} mouths checked");
}
