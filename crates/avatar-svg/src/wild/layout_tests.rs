//! The Wild layout reports what version 3 draws, and the face, talking and
//! blink drawings it adds keep the promises a 3D creature relies on. Checks
//! on rastered pixels need a rasterizer, which this crate does not have;
//! they are in the `avatar-vectors` crate's `wild_layout` tests.

use super::bounds::{ink_bounds, path_bounds, union};
use super::face::{has_open_eyes, EyeKind, TALK_STEPS};
use super::layout::{Bounds, Side, Topology, WELDED_DRAWN_POINTS};
use super::*;
use crate::Mood;

/// The genomes of the Wild reference corpus (`vectors/wild`), drawn here at
/// version 3 whatever version their corpus rows pin.
const CORPUS: [&str; 13] = [
    include_str!("../../../../vectors/wild/wild-port-0000.hex"),
    include_str!("../../../../vectors/wild/wild-port-0001.hex"),
    include_str!("../../../../vectors/wild/wild-port-0002.hex"),
    include_str!("../../../../vectors/wild/wild-port-0005.hex"),
    include_str!("../../../../vectors/wild/wild-port-0007.hex"),
    include_str!("../../../../vectors/wild/wild-port-0009.hex"),
    include_str!("../../../../vectors/wild/wild-port-0016.hex"),
    include_str!("../../../../vectors/wild/wild-port-0021.hex"),
    include_str!("../../../../vectors/wild/wild-port-0022.hex"),
    include_str!("../../../../vectors/wild/wild-port-0031.hex"),
    include_str!("../../../../vectors/wild/wild-port-0043.hex"),
    include_str!("../../../../vectors/wild/wild-port-0077.hex"),
    include_str!("../../../../vectors/wild/wild-port-0869.hex"),
];

/// Probe genomes whose face has eyes but no mouth: the placement search
/// found no spot where a mouth fits, so the creature draws none. These are
/// all such genomes among seeds 0 to 1999.
const MOUTHLESS_SEEDS: [u64; 3] = [231, 1596, 1612];

/// A probe genome with no room for a face at version 3. None of seeds 0 to
/// 1999 has none; this is the first of the two among seeds 2000 to 29999.
const FACELESS_SEED: u64 = 20_373;

/// A probe genome whose limbs are welded on, one pair of which came loose:
/// only its first six spine points lie inside the outline, while the other
/// pairs are drawn.
const LOOSE_LIMB_SEED: u64 = 189;

/// A probe genome with welded limbs that are drawn although their pointed
/// tips were shaved off by the trace and lie outside the outline.
const SHAVED_TIP_SEED: u64 = 4;

fn hex_genome(hex: &str) -> [u8; GENOME_LEN] {
    let hex = hex.trim();
    assert_eq!(hex.len(), 2 * GENOME_LEN);
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex genome"))
}

/// What every check here runs over: the corpus genomes and probe genomes
/// 0 to 63, each named for failure messages, with its layout.
fn sample() -> Vec<(String, [u8; GENOME_LEN], Layout)> {
    let corpus = CORPUS
        .iter()
        .enumerate()
        .map(|(i, hex)| (format!("corpus genome {i}"), hex_genome(hex)));
    let probes = (0..64).map(|seed| (format!("seed {seed}"), probe_genome(seed)));
    corpus
        .chain(probes)
        .map(|(name, bytes)| {
            let layout = Layout::from_genome(&bytes, Generation::V3).expect("version 3 layout");
            (name, bytes, layout)
        })
        .collect()
}

/// Whether a primitive with `label` is one of the face's features, as
/// opposed to the body, its marks, or a mood adjunct drawn outside the body.
fn is_face_feature(label: &str) -> bool {
    label.starts_with("wild-eye")
        || label.starts_with("wild-mouth")
        || (label.starts_with("wild-mood-") && !matches!(label, "wild-mood-z" | "wild-mood-sweat"))
}

#[test]
fn versions_1_and_2_have_no_layout() {
    let bytes = probe_genome(0);
    for generation in [Generation::V1, Generation::V2] {
        assert_eq!(
            Layout::from_genome(&bytes, generation).unwrap_err(),
            LayoutError::UnsupportedGeneration(generation)
        );
        let c = decode_genome(&bytes);
        assert!(Layout::new_without_face(&c, generation).is_err());
    }
    for generation in [
        Generation::V3,
        Generation::V4,
        Generation::V5,
        Generation::V6,
    ] {
        assert_eq!(
            Layout::from_genome(&bytes, generation)
                .unwrap()
                .generation(),
            generation
        );
    }
}

/// Version 4 lays a creature out exactly as version 3 does, and takes its
/// colours from the scheme its genome picks: today's colours are version 3's.
#[test]
fn version_4_has_version_3_geometry_in_the_colours_the_genome_picks() {
    for (i, hex) in CORPUS.iter().enumerate() {
        for pick in [0u8, 1] {
            let mut bytes = hex_genome(hex);
            bytes[16_002] = (bytes[16_002] & !1) | pick;
            let v3 = Layout::from_genome(&bytes, Generation::V3).unwrap();
            let v4 = Layout::from_genome(&bytes, Generation::V4).unwrap();
            let case = format!("corpus genome {i}, scheme bit {pick}");
            assert_eq!(v4.outline(), v3.outline(), "{case}");
            assert_eq!(v4.placement(), v3.placement(), "{case}");
            assert_eq!(v4.face_box(), v3.face_box(), "{case}");
            if pick == 0 {
                assert_eq!(v4.colours(), v3.colours(), "{case}");
            } else {
                assert_ne!(v4.colours().body, v3.colours().body, "{case}");
            }
        }
    }
}

#[test]
fn the_layout_reports_the_body_and_limbs_version_3_draws() {
    let mut topologies = Vec::new();
    for (name, bytes, layout) in sample() {
        let tree = render_tree(&bytes, Mood::Neutral, Generation::V3);
        let body = tree
            .primitives
            .iter()
            .find(|p| p.label == "wild-body")
            .unwrap();
        assert_eq!(body.shape, render::polygon(layout.outline()), "{name}");
        assert_eq!(layout.fill_rule(), crate::FillRule::NonZero);
        assert_eq!(layout.axis_x(), 120.0);
        let lowest = layout
            .outline()
            .iter()
            .map(|p| p.1)
            .fold(f64::MIN, f64::max);
        assert_eq!(layout.ground_y(), lowest, "{name}");

        let drawn_limbs: Vec<&Primitive> = tree
            .primitives
            .iter()
            .filter(|p| p.label == "wild-extremity")
            .collect();
        let c = decode_genome(&bytes);
        match layout.topology() {
            Topology::Bare => {
                assert!(layout.limbs().is_empty(), "{name}");
                assert!(drawn_limbs.is_empty(), "{name}");
            }
            Topology::Layered | Topology::LayeredAccent => {
                assert_eq!(layout.limbs().len(), drawn_limbs.len(), "{name}");
                assert_eq!(layout.limbs().len(), 2 * c.exts.len(), "{name}");
                for (limb, drawn) in layout.limbs().iter().zip(&drawn_limbs) {
                    assert!(limb.drawn && !limb.welded, "{name}");
                    assert_eq!(drawn.shape, render::polygon(&limb.outline), "{name}");
                    assert_eq!(
                        drawn.paint,
                        crate::Paint::Solid {
                            color: limb.fill.color
                        },
                        "{name}"
                    );
                }
            }
            Topology::Welded => {
                assert!(drawn_limbs.is_empty(), "{name}");
                for limb in layout.limbs() {
                    assert!(limb.welded, "{name}");
                    let inside = limb
                        .spine
                        .iter()
                        .take_while(|&&point| layout.contains(point))
                        .count();
                    assert!(inside > 0, "{name}: a limb whose root is outside");
                    assert_eq!(limb.spine_inside, inside, "{name}");
                    assert_eq!(limb.drawn, inside >= WELDED_DRAWN_POINTS, "{name}");
                    assert_eq!(limb.fill, layout.colours().body, "{name}");
                }
            }
        }
        if layout.topology() != Topology::Welded {
            assert_eq!(layout.trunk(), layout.outline(), "{name}");
        }
        for limb in layout.limbs() {
            assert_eq!(limb.spine.len(), 15, "{name}");
            assert_eq!(limb.half_widths.len(), 15, "{name}");
            assert!(
                limb.half_widths
                    .windows(2)
                    .all(|w| 0.0 < w[1] && w[1] <= w[0]),
                "{name}: half-widths taper from the root"
            );
            // Each pair is mirror-symmetric about the axis: the mirror of
            // every reported limb is the other copy of its pair.
            let partner = layout
                .limbs()
                .iter()
                .find(|other| other.pair == limb.pair && other.side != limb.side);
            if let Some(partner) = partner {
                for (a, b) in limb.spine.iter().zip(&partner.spine) {
                    assert!((a.0 + b.0 - 240.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
                }
                let right = if limb.side == Side::Right {
                    limb
                } else {
                    partner
                };
                assert!(right.spine[14].0 >= 120.0 - 1e-9, "{name}");
            }
        }
        topologies.push(layout.topology());
    }
    for topology in [
        Topology::Bare,
        Topology::Welded,
        Topology::Layered,
        Topology::LayeredAccent,
    ] {
        assert!(
            topologies.contains(&topology),
            "the sample lacks {topology:?}"
        );
    }
}

#[test]
fn face_layers_at_rest_are_the_faces_the_tree_draws() {
    let (mut uneven, mut wonk_left, mut wonk_right) = (false, false, false);
    for (name, bytes, layout) in sample() {
        for mood in mood::ALL {
            let tree = render_tree(&bytes, mood, Generation::V3);
            let drawn: Vec<&Primitive> = tree
                .primitives
                .iter()
                .filter(|p| is_face_feature(&p.label))
                .collect();
            let layer = layout.face_layer(mood, 0, false).unwrap();
            assert_eq!(layer.canvas, 240);
            assert_eq!(
                layer.primitives.iter().collect::<Vec<_>>(),
                drawn,
                "{name} in {mood:?}"
            );
            assert!(!drawn.is_empty(), "{name} draws no face");
        }
        let wonk = layout.face_style().eye_wonk;
        match layout.eyes() {
            EyeKind::Uneven => uneven = true,
            _ if wonk < -0.05 => wonk_left = true,
            _ if wonk > 0.05 => wonk_right = true,
            _ => {}
        }
    }
    assert!(
        uneven && wonk_left && wonk_right,
        "the sample needs uneven eyes and eyes shrunk on each side"
    );
}

#[test]
fn front_marks_are_the_marks_the_tree_draws_and_the_back_has_only_hide() {
    let (mut hides, mut bellies) = (0, 0);
    for (name, bytes, layout) in sample() {
        let tree = render_tree(&bytes, Mood::Neutral, Generation::V3);
        let drawn: Vec<Primitive> = tree
            .primitives
            .iter()
            .filter(|p| {
                matches!(
                    p.label.as_str(),
                    "wild-voronoi-cell" | "wild-belly" | "wild-blush"
                )
            })
            .cloned()
            .collect();
        let front = layout.front_marks();
        assert_eq!(front.primitives, drawn, "{name}");
        assert_eq!(
            layout.belly().is_some(),
            drawn.iter().any(|p| p.label == "wild-belly"),
            "{name}"
        );
        assert_eq!(layout.blush().len(), 2, "{name}");

        let back = layout.back_hide();
        let front_cells: Vec<&Primitive> = front
            .primitives
            .iter()
            .filter(|p| p.label == "wild-voronoi-cell")
            .collect();
        assert_eq!(back.primitives.len(), layout.hide().len(), "{name}");
        assert_eq!(back.primitives.len(), front_cells.len(), "{name}");
        for (back, front) in back.primitives.iter().zip(front_cells) {
            assert_eq!(
                back.label, "wild-voronoi-cell",
                "{name}: the back draws a belly or blush"
            );
            assert_eq!(back.shape, front.shape, "{name}");
            // The back keeps the body clip and loses only the face fade.
            assert_eq!(back.effects[..], front.effects[..1], "{name}");
            assert_eq!(front.effects.len(), 2, "{name}");
        }
        hides += usize::from(!layout.hide().is_empty());
        bellies += usize::from(layout.belly().is_some());
    }
    assert!(
        hides >= 5 && bellies >= 5,
        "{hides} hides, {bellies} bellies"
    );
}

#[test]
fn a_blink_shuts_every_open_eye_and_changes_nothing_else() {
    for (name, _, layout) in sample() {
        let p = layout.placement().unwrap();
        for mood in mood::ALL {
            for opening in 0..=layout.talking_steps() {
                let open = layout.face_layer(mood, opening, false).unwrap();
                let shut = layout.face_layer(mood, opening, true).unwrap();
                let split = |tree: &crate::RenderTree| -> (Vec<Primitive>, Vec<Primitive>) {
                    tree.primitives
                        .iter()
                        .cloned()
                        .partition(|p| p.label.starts_with("wild-eye"))
                };
                let (open_eyes, open_rest) = split(&open);
                let (shut_eyes, shut_rest) = split(&shut);
                // The mouth, lids, squints and brows are the open face's.
                assert_eq!(open_rest, shut_rest, "{name} in {mood:?} at {opening}");
                if !has_open_eyes(layout.eyes()) {
                    assert_eq!(open_eyes, shut_eyes, "{name}: closed eyes changed");
                    continue;
                }
                assert!(open_eyes.iter().all(|p| p.label != "wild-eye-shut"));
                assert_eq!(shut_eyes.len(), 2, "{name}");
                for (line, side) in shut_eyes.iter().zip([-1.0, 1.0]) {
                    assert_eq!(line.label, "wild-eye-shut", "{name}");
                    let crate::Shape::Path {
                        segments, closed, ..
                    } = &line.shape
                    else {
                        panic!("{name}: a shut eye is not a path")
                    };
                    let [crate::Segment::MoveTo { y: y0, .. }, crate::Segment::LineTo { y: y1, .. }] =
                        segments[..]
                    else {
                        panic!("{name}: a shut eye is not one line")
                    };
                    assert!(!closed && y0 == y1, "{name}: a shut eye is not flat");
                    // It lies across the eye it shuts.
                    let eye = union(
                        open_eyes
                            .iter()
                            .filter_map(ink_bounds)
                            .filter(|b| (b.left + b.right - 2.0 * p.fx) * side > 0.0),
                    )
                    .unwrap();
                    let b = path_bounds(line).unwrap();
                    let centre = ((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0);
                    assert!(
                        eye.left < centre.0
                            && centre.0 < eye.right
                            && eye.top < centre.1
                            && centre.1 < eye.bottom,
                        "{name}: a shut eye is off its eye"
                    );
                }
            }
        }
    }
}

#[test]
fn talking_steps_open_from_the_resting_mouth_inside_the_tested_envelope() {
    let (mut narrow, mut wide, mut shallow, mut deep) = (false, false, false, false);
    for (name, _, layout) in sample() {
        let p = layout.placement().unwrap();
        assert!(p.mouth_fits, "{name}: no mouth fits");
        assert_eq!(layout.talking_steps(), TALK_STEPS);
        let style = layout.face_style();
        let (w, d) = (style.mouth_w, style.mouth_d);
        // Every mouth is drawn about the line eye_y + 0.15h, then scaled by
        // the creature's mouth proportions about mouth_y_for, unless both
        // are within 0.02 of 1.
        let line = p.eye_y + p.r / 0.085 * 0.15;
        let pivot = mouth_y_for(p.eye_y, p.r);
        let scaled = (w - 1.0).abs() > 0.02 || (d - 1.0).abs() > 0.02;
        let drawn_line = if scaled {
            pivot + (line - pivot) * d
        } else {
            line
        };
        for mood in mood::ALL {
            let mut previous: Option<Bounds> = None;
            for step in 1..=TALK_STEPS {
                let layer = layout.face_layer(mood, step, false).unwrap();
                let mouth = union(
                    layer
                        .primitives
                        .iter()
                        .filter(|p| p.label.starts_with("wild-mouth"))
                        .filter_map(path_bounds),
                )
                .unwrap_or_else(|| panic!("{name}: no talking mouth"));
                let at = format!("{name} in {mood:?} at step {step}: {mouth:?}");
                assert!(mouth.left >= p.fx - 0.8 * p.r * w, "{at}");
                assert!(mouth.right <= p.fx + 0.8 * p.r * w, "{at}");
                assert!(
                    mouth.bottom <= p.eye_y + 2.71 * p.r + 0.62 * p.r * d,
                    "{at}"
                );
                assert!(
                    ((mouth.left + mouth.right) / 2.0 - p.fx).abs() <= 0.02,
                    "{at}"
                );
                assert!((mouth.top - drawn_line).abs() <= 0.1 * p.r * d, "{at}");
                if let Some(previous) = previous {
                    assert!(mouth.bottom > previous.bottom, "{at}: not deeper");
                    assert!(
                        mouth.right - mouth.left >= previous.right - previous.left - 0.02,
                        "{at}: narrower"
                    );
                }
                previous = Some(mouth);
            }
            assert!(layout.face_layer(mood, TALK_STEPS + 1, false).is_none());
        }
        narrow |= w < 0.85;
        wide |= w > 1.15;
        shallow |= d < 0.85;
        deep |= d > 1.15;
    }
    assert!(
        narrow && wide && shallow && deep,
        "the sample needs mouth proportions far from 1 both ways"
    );
}

#[test]
fn a_face_whose_mouth_does_not_fit_has_no_talking_steps() {
    for seed in MOUTHLESS_SEEDS {
        let layout = Layout::from_genome(&probe_genome(seed), Generation::V3).unwrap();
        let p = layout.placement().unwrap();
        assert!(!p.mouth_fits, "seed {seed}");
        assert_eq!(layout.talking_steps(), 0, "seed {seed}");
        for mood in mood::ALL {
            for blinking in [false, true] {
                let rest = layout.face_layer(mood, 0, blinking).unwrap();
                assert!(!rest.primitives.is_empty(), "seed {seed}");
                assert!(rest
                    .primitives
                    .iter()
                    .all(|p| !p.label.starts_with("wild-mouth")));
                assert!(
                    layout.face_layer(mood, 1, blinking).is_none(),
                    "seed {seed}"
                );
            }
        }
    }
}

#[test]
fn the_face_canvas_is_the_smallest_even_square_on_the_axis_covering_the_face_box() {
    for (name, _, layout) in sample() {
        let face_box = layout.face_box().unwrap();
        let canvas = layout.face_canvas().unwrap();
        let extent = f64::from(canvas.extent);
        assert_eq!(canvas.extent % 2, 0, "{name}");
        assert_eq!(f64::from(canvas.origin.0), 120.0 - extent / 2.0, "{name}");
        assert_eq!(f64::from(canvas.origin.1), face_box.top.floor(), "{name}");
        let covers = |extent: f64| {
            120.0 - extent / 2.0 <= face_box.left
                && 120.0 + extent / 2.0 >= face_box.right
                && face_box.top.floor() + extent >= face_box.bottom
        };
        assert!(covers(extent), "{name}: {face_box:?} {canvas:?}");
        assert!(
            !covers(extent - 2.0),
            "{name}: {canvas:?} is not the smallest"
        );
        // The face box holds every drawing of the face.
        for mood in mood::ALL {
            for opening in 0..=layout.talking_steps() {
                for blinking in [false, true] {
                    let layer = layout.face_layer(mood, opening, blinking).unwrap();
                    for b in layer.primitives.iter().filter_map(ink_bounds) {
                        assert!(
                            face_box.left <= b.left
                                && face_box.top <= b.top
                                && b.right <= face_box.right
                                && b.bottom <= face_box.bottom
                        );
                    }
                }
            }
        }
        // Placing a drawing on the canvas shifts it by the canvas origin.
        let placed = canvas.place(&layout.face_layer(Mood::Neutral, 0, false).unwrap());
        assert_eq!(placed.canvas, canvas.extent);
        let moved = path_bounds(&placed.primitives[0]).unwrap();
        let original = path_bounds(
            &layout
                .face_layer(Mood::Neutral, 0, false)
                .unwrap()
                .primitives[0],
        )
        .unwrap();
        assert!((moved.left - (original.left - f64::from(canvas.origin.0))).abs() < 1e-9);
        assert!((moved.top - (original.top - f64::from(canvas.origin.1))).abs() < 1e-9);
    }
}

#[test]
fn a_welded_limb_is_drawn_when_three_quarters_of_its_spine_is_inside() {
    // A pair that came loose leaves the outline near its root and is not
    // drawn; the other pairs are.
    let layout = Layout::from_genome(&probe_genome(LOOSE_LIMB_SEED), Generation::V3).unwrap();
    assert_eq!(layout.topology(), Topology::Welded);
    let limbs = layout.limbs();
    assert!(limbs.iter().any(|limb| !limb.drawn));
    assert!(limbs.iter().any(|limb| limb.drawn));
    for limb in limbs {
        let tip = limb.spine[14];
        if limb.drawn {
            assert!(limb.spine[..WELDED_DRAWN_POINTS]
                .iter()
                .all(|&point| layout.contains(point)));
        } else {
            assert!(limb.spine_inside < WELDED_DRAWN_POINTS);
            assert!(!layout.contains(tip));
        }
    }
    assert_eq!(
        layout.drawn_limbs().count(),
        limbs.iter().filter(|limb| limb.drawn).count()
    );

    // A limb whose pointed tip the trace shaved off is still drawn.
    let layout = Layout::from_genome(&probe_genome(SHAVED_TIP_SEED), Generation::V3).unwrap();
    assert!(layout
        .limbs()
        .iter()
        .any(|limb| limb.drawn && !layout.contains(limb.spine[14])));
}

/// What a layout without a face must hold, whether the face search found
/// no room for one or the face was removed.
fn assert_faceless(layout: &Layout, name: &str) {
    assert!(layout.placement().is_none(), "{name}");
    assert_eq!(layout.face_box(), None, "{name}");
    assert_eq!(layout.face_canvas(), None, "{name}");
    assert_eq!(layout.talking_steps(), 0, "{name}");
    assert!(
        layout.belly().is_none() && layout.blush().is_empty(),
        "{name}"
    );
    for mood in mood::ALL {
        for blinking in [false, true] {
            let layer = layout.face_layer(mood, 0, blinking).unwrap();
            assert!(layer.primitives.is_empty(), "{name}");
            assert!(layout.face_layer(mood, 1, blinking).is_none(), "{name}");
        }
    }
    // With no face to fade around, the front shows the hide exactly as the
    // back does.
    assert_eq!(layout.front_marks(), layout.back_hide(), "{name}");
}

#[test]
fn a_creature_without_a_face_has_no_face_drawings_box_or_canvas() {
    let bytes = probe_genome(FACELESS_SEED);
    let layout = Layout::from_genome(&bytes, Generation::V3).unwrap();
    assert_faceless(&layout, "the faceless seed");
    let tree = render_tree(&bytes, Mood::Neutral, Generation::V3);
    assert!(tree
        .primitives
        .iter()
        .all(|p| !is_face_feature(&p.label) && p.label != "wild-belly" && p.label != "wild-blush"));

    // Removing the face from any creature gives the same, and leaves its
    // body as it was.
    for (name, bytes, layout) in sample().into_iter().take(CORPUS.len()) {
        let faceless = Layout::new_without_face(&decode_genome(&bytes), Generation::V3).unwrap();
        assert_faceless(&faceless, &name);
        assert_eq!(faceless.outline(), layout.outline(), "{name}");
        assert_eq!(faceless.limbs(), layout.limbs(), "{name}");
        assert_eq!(faceless.hide(), layout.hide(), "{name}");
        assert_eq!(faceless.back_hide(), layout.back_hide(), "{name}");
    }
}
