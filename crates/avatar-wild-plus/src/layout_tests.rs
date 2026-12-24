//! Checks that [`crate::layout::Layout`] describes the shipped drawing: its
//! parts and drawings, posed as each mood poses the creature, redraw the
//! shipped tree; its face drawings blink and talk only where they should;
//! and its face canvas holds every face drawing.

use std::sync::atomic::{AtomicUsize, Ordering};

use avatar_svg::wild::render::prepend_transform;
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::{
    Effect, GradientStop, Mood, Paint, Primitive, RenderTree, Segment, Shape, StrokeCap,
    StrokeJoin, TransformOp,
};

use crate::creature::Built;
use crate::draw::{
    circle, filled, lined, path_of, plain_stroke, prim, q1, q2, q32, rotate, round_stroke, scale,
    solid, stroke, translate, PathB,
};
use crate::grow::genes::LOPSIDED;
use crate::ink::{ink_bounds, union, Affine};
use crate::layout::{
    AnatomyPart, Bounds, DrawOrder, Geometry, Layout, MassKind, OutlineStep, PartBend, Run, Side,
};
use crate::mood::{Version, MOODS};
use crate::parts::{Part, Shape as PartShape};
use crate::tests::reference_genomes;
use crate::{decode, render_tree, render_tree_v2, LIMB_KINDS};

/// The byte whose bit 0 picks version 2's colours.
const SCHEME_BYTE: usize = 16_002;

/// Probe genomes kept as fixtures beside the corpus, for what the corpus
/// lacks: probe 210 has eyes on stalks and is shifted sideways, so its
/// stalk eyes are drawn about shifted pivots. (The corpus has a shifted
/// creature, wild-port-0001, stalk-eyed ones, wild-port-0002 and
/// wild-port-0022, and many with both a hide pattern and a belly.)
const FIXTURE_SEEDS: &[u64] = &[210];

/// One creature drawn at one version.
struct Case {
    name: String,
    genome: [u8; GENOME_LEN],
    version: Version,
}

impl Case {
    fn tree(&self, mood: Mood) -> RenderTree {
        match self.version {
            Version::V1 => render_tree(&self.genome, mood, None),
            Version::V2 => render_tree_v2(&self.genome, mood, None),
            Version::V3 => crate::render_tree_v3(&self.genome, mood, None),
            Version::V4 => crate::render_tree_v4(&self.genome, mood, None),
        }
    }

    fn layout(&self) -> Layout {
        Layout::from_genome(&self.genome, self.version)
    }
}

/// Every corpus genome and every fixture at version 1, and at version 2
/// with bit 0 of byte 16,002 clear and set.
fn cases() -> Vec<Case> {
    let mut genomes = reference_genomes();
    for &seed in FIXTURE_SEEDS {
        genomes.push((
            format!("probe-{seed}"),
            avatar_svg::wild::probe_genome(seed),
        ));
    }
    let mut cases = Vec::new();
    for (name, genome) in genomes {
        cases.push(Case {
            name: format!("{name} v1"),
            genome,
            version: Version::V1,
        });
        for bit in [0, 1] {
            let mut genome = genome;
            genome[SCHEME_BYTE] = (genome[SCHEME_BYTE] & !1) | bit;
            cases.push(Case {
                name: format!("{name} v2 bit {bit}"),
                genome,
                version: Version::V2,
            });
        }
    }
    cases
}

/// Runs `check` on each case, each on a thread of its own, and panics if
/// any check panicked.
fn each_case(check: impl Fn(&Case) + Sync) {
    let cases = cases();
    let check = &check;
    std::thread::scope(|scope| {
        for case in &cases {
            scope.spawn(move || check(case));
        }
    });
}

/// The transform a mood's posture gives the rest drawing, about the
/// layout's shifted ground point, as the 2D drawing writes it.
fn posture_ops(layout: &Layout, mood: Mood) -> Vec<TransformOp> {
    let posture = layout.posture(mood);
    let temper = layout.temper();
    let (axis, ground) = (q1(layout.axis_x()), q1(layout.ground_y()));
    let mut ops = Vec::new();
    if posture.lift != 0.0 {
        ops.push(translate(0, q2(-posture.lift * temper.squash)));
    }
    if posture.tilt != 0.0 {
        ops.push(rotate(
            posture.tilt * temper.tilt * temper.side,
            axis,
            ground,
        ));
    }
    if posture.squash != (1.0, 1.0) {
        ops.push(translate(axis, ground));
        ops.push(scale(
            1.0 + (posture.squash.0 - 1.0) * temper.squash,
            1.0 + (posture.squash.1 - 1.0) * temper.squash,
        ));
        ops.push(translate(-axis, -ground));
    }
    ops
}

/// The operations a mood applies to one part at rest: the posture, then
/// the part's own turn about its root.
fn part_ops(layout: &Layout, part: &AnatomyPart, mood: Mood) -> Vec<TransformOp> {
    let mut ops = posture_ops(layout, mood);
    if part.turn(mood) != 0.0 {
        ops.push(rotate(part.turn(mood), q1(part.root.0), q1(part.root.1)));
    }
    ops
}

/// `primitives`, drawn at rest, moved by `ops` first.
fn posed(mut primitives: Vec<Primitive>, ops: &[TransformOp]) -> Vec<Primitive> {
    prepend_transform(&mut primitives, ops);
    primitives
}

fn points(pts: &[(f64, f64)]) -> Vec<[f64; 2]> {
    pts.iter().map(|&(x, y)| [x, y]).collect()
}

/// The primitives the 2D drawing draws for `part`, rebuilt from the
/// layout's description of it alone.
fn part_primitives(part: &AnatomyPart) -> Vec<Primitive> {
    let mut out = Vec::new();
    for shape in &part.shapes {
        let label = &format!("wp-{} wp-{}", part.kind.replace(' ', "-"), shape.piece);
        let op = (shape.opacity < 1.0).then_some(shape.opacity);
        let fill = || shape.fill.expect("a filled shape");
        let width = |w: f64| q2(w);
        match &shape.geometry {
            Geometry::Polygon(pts) => out.push(prim(
                path_of(&points(pts), true),
                solid(fill()),
                shape
                    .outline
                    .map(|o| stroke(o.colour, width(o.width), StrokeCap::Butt, StrokeJoin::Round)),
                op,
                label,
            )),
            Geometry::Polygons(polys) => {
                for p in polys {
                    out.push(prim(
                        path_of(&points(p), true),
                        solid(fill()),
                        shape.outline.map(|o| {
                            stroke(o.colour, width(o.width), StrokeCap::Butt, StrokeJoin::Round)
                        }),
                        None,
                        label,
                    ));
                }
                for p in polys {
                    out.push(filled(path_of(&points(p), true), fill(), None, label));
                }
            }
            Geometry::Tube { path, half_widths } => {
                assert!(
                    half_widths.iter().all(|&h| h == half_widths[0]),
                    "the drawing draws a tube one width along"
                );
                if let Some(o) = shape.outline {
                    out.push(lined(
                        path_of(&points(path), false),
                        round_stroke(o.colour, width(o.width)),
                        None,
                        label,
                    ));
                }
                out.push(lined(
                    path_of(&points(path), false),
                    round_stroke(fill(), width(half_widths[0] * 2.0)),
                    None,
                    label,
                ));
            }
            Geometry::Line(path) => {
                let o = shape.outline.expect("a line is its stroke");
                out.push(lined(
                    path_of(&points(path), false),
                    round_stroke(o.colour, width(o.width)),
                    op,
                    label,
                ));
            }
            Geometry::Disc { centre, radius } => out.push(prim(
                circle(q1(centre.0), q1(centre.1), q2(*radius)),
                solid(fill()),
                shape
                    .outline
                    .map(|o| plain_stroke(o.colour, width(o.width))),
                op,
                label,
            )),
            Geometry::Glow { centre, radius } => {
                let color = fill();
                out.push(prim(
                    circle(q1(centre.0), q1(centre.1), q2(*radius)),
                    Paint::RadialGradient {
                        stops: vec![
                            GradientStop::with_opacity(q32(0.2), color, q32(0.6)),
                            GradientStop::with_opacity(q32(1.0), color, q32(0.0)),
                        ],
                    },
                    None,
                    None,
                    label,
                ));
            }
        }
    }
    out
}

/// The body as the layout describes it, at rest.
fn body_primitive(layout: &Layout) -> Primitive {
    let outline = layout.outline();
    let mut d = PathB::new();
    d.m1(outline.start.0, outline.start.1);
    for step in &outline.steps {
        match *step {
            OutlineStep::Line(p) => d.l1(p.0, p.1),
            OutlineStep::Cubic(a, b, p) => {
                d.cq([q1(a.0), q1(a.1), q1(b.0), q1(b.1), q1(p.0), q1(p.1)])
            }
        }
    }
    d.z();
    prim(
        d.shape(),
        solid(layout.colours().body),
        Some(stroke(
            layout.colours().outline,
            q2(layout.outline_width()),
            StrokeCap::Butt,
            StrokeJoin::Round,
        )),
        None,
        "wp-body",
    )
}

/// The primitives of every part drawn in `order`, with the stalk eyes they
/// carry, posed for `mood`.
fn parts_in(layout: &Layout, order: DrawOrder, mood: Mood) -> Vec<(String, Vec<Primitive>)> {
    layout
        .parts()
        .iter()
        .filter(|part| part.order == order)
        .map(|part| {
            let mut primitives = part_primitives(part);
            if let Some(eye) = part.stalk_eye {
                let layer = layout
                    .stalk_eye_layer(eye, mood, false)
                    .expect("a stalk eye's layer");
                primitives.extend(layer.primitives);
            }
            (
                part.name.clone(),
                posed(primitives, &part_ops(layout, part, mood)),
            )
        })
        .collect()
}

/// The labels of the mood adjuncts drawn beside the creature.
const ADJUNCTS: [&str; 5] = ["wp-sweat", "wp-sparkle", "wp-dots", "wp-fume", "wp-zz"];

/// The labels of what the face paints on the skin.
const SKIN: [&str; 7] = [
    "wp-eye-patch",
    "wp-eye-streak",
    "wp-blush",
    "wp-freckle",
    "wp-muzzle",
    "wp-pad",
    "wp-mole",
];

/// The labels of an eye's own drawing and its lids.
const EYE: [&str; 10] = [
    "wp-sclera",
    "wp-pupil",
    "wp-shine",
    "wp-iris",
    "wp-crease",
    "wp-lash",
    "wp-eye-arc",
    "wp-lid",
    "wp-lid-line",
    "wp-squint",
];

/// The labels of a mouth and what goes with it.
const MOUTH: [&str; 8] = [
    "wp-mouth",
    "wp-teeth",
    "wp-tooth",
    "wp-fang",
    "wp-tusk",
    "wp-tongue",
    "wp-beak",
    "wp-nostril",
];

fn labelled(primitive: &Primitive, labels: &[&str]) -> bool {
    labels
        .iter()
        .any(|label| primitive.label == *label || primitive.label.starts_with(&format!("{label}-")))
}

/// How far apart two drawn values may lie, in tree units, for floating
/// point rounding in composing two equal chains of transforms in different
/// orders: far below the tenth of a unit (ten tree units) the drawing
/// writes its points to.
const EPS: f64 = 1e-3;

/// The structure of `shape` and the values it is drawn at once `map` is
/// applied: its points, or an ellipse's centre and its mapped axes.
fn drawn(shape: &Shape, map: &Affine) -> (String, Vec<f64>) {
    let mut kinds = String::new();
    let mut values = Vec::new();
    let point = |x: i64, y: i64, values: &mut Vec<f64>| {
        let (x, y) = map.apply((x as f64, y as f64));
        values.push(x);
        values.push(y);
    };
    let segments = |segments: &[Segment], kinds: &mut String, values: &mut Vec<f64>| {
        for segment in segments {
            match *segment {
                Segment::MoveTo { x, y } => {
                    kinds.push('M');
                    point(x, y, values);
                }
                Segment::LineTo { x, y } => {
                    kinds.push('L');
                    point(x, y, values);
                }
                Segment::CubicTo {
                    cp1x,
                    cp1y,
                    cp2x,
                    cp2y,
                    x,
                    y,
                } => {
                    kinds.push('C');
                    point(cp1x, cp1y, values);
                    point(cp2x, cp2y, values);
                    point(x, y, values);
                }
            }
        }
    };
    match shape {
        Shape::Path {
            segments: s,
            closed,
            fill_rule,
        } => {
            kinds.push_str(&format!("path {closed} {fill_rule:?} "));
            segments(s, &mut kinds, &mut values);
        }
        Shape::CompoundPath {
            subpaths,
            fill_rule,
        } => {
            kinds.push_str(&format!("compound {fill_rule:?} "));
            for subpath in subpaths {
                kinds.push_str(&format!("[{}] ", subpath.closed));
                segments(&subpath.segments, &mut kinds, &mut values);
            }
        }
        &Shape::Circle { cx, cy, r } => {
            kinds.push_str("ellipse");
            let (x, y) = map.apply((cx as f64, cy as f64));
            let r = r as f64;
            values.extend([x, y, map.a * r, map.b * r, map.c * r, map.d * r]);
        }
        &Shape::Ellipse { cx, cy, rx, ry } => {
            kinds.push_str("ellipse");
            let (x, y) = map.apply((cx as f64, cy as f64));
            let (rx, ry) = (rx as f64, ry as f64);
            values.extend([x, y, map.a * rx, map.b * rx, map.c * ry, map.d * ry]);
        }
        &Shape::Rect { x, y, w, h } => {
            kinds.push_str("rect");
            for (px, py) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                let (px, py) = map.apply((px as f64, py as f64));
                values.extend([px, py]);
            }
        }
    }
    (kinds, values)
}

fn assert_same_shape(a: &Shape, a_map: &Affine, b: &Shape, b_map: &Affine, at: &str) {
    let (a_kinds, a_values) = drawn(a, a_map);
    let (b_kinds, b_values) = drawn(b, b_map);
    assert_eq!(a_kinds, b_kinds, "{at}: shape structure");
    for (i, (x, y)) in a_values.iter().zip(&b_values).enumerate() {
        assert!(
            (x - y).abs() <= EPS,
            "{at}: drawn value {i} is {x}, shipped {y}"
        );
    }
}

/// Asserts that `rebuilt` draws exactly what `shipped` draws: the same
/// paint, stroke, opacity, label and role, and the same geometry, clip and
/// masks once each primitive's own transform is applied.
fn assert_same_drawing(rebuilt: &Primitive, shipped: &Primitive, at: &str) {
    let at = &format!("{at} ({})", shipped.label);
    assert_eq!(rebuilt.label, shipped.label, "{at}: label");
    assert_eq!(rebuilt.paint, shipped.paint, "{at}: paint");
    assert_eq!(rebuilt.stroke, shipped.stroke, "{at}: stroke");
    assert_eq!(rebuilt.opacity, shipped.opacity, "{at}: opacity");
    assert_eq!(rebuilt.role, shipped.role, "{at}: role");
    let (a_map, b_map) = (Affine::of(rebuilt), Affine::of(shipped));
    assert_same_shape(&rebuilt.shape, &a_map, &shipped.shape, &b_map, at);
    match (&rebuilt.clip, &shipped.clip) {
        (None, None) => {}
        (Some(a), Some(b)) => assert_same_shape(a, &a_map, b, &b_map, &format!("{at} clip")),
        _ => panic!("{at}: one is clipped and the other is not"),
    }
    assert_eq!(
        rebuilt.effects.len(),
        shipped.effects.len(),
        "{at}: effects"
    );
    for (a, b) in rebuilt.effects.iter().zip(&shipped.effects) {
        match (a, b) {
            (Effect::Masked { mask: a }, Effect::Masked { mask: b }) => {
                assert_eq!(a.len(), b.len(), "{at}: mask length");
                for (i, (a, b)) in a.iter().zip(b).enumerate() {
                    assert_same_drawing(a, b, &format!("{at} mask {i}"));
                }
            }
            (a, b) => assert_eq!(a, b, "{at}: effect"),
        }
    }
}

/// Asserts that `rebuilt` draws, in order, what `shipped` draws from
/// `*next` on, and moves `*next` past it.
fn assert_section(rebuilt: &[Primitive], shipped: &[Primitive], next: &mut usize, at: &str) {
    assert!(
        *next + rebuilt.len() <= shipped.len(),
        "{at}: the shipped tree ends early"
    );
    for (i, primitive) in rebuilt.iter().enumerate() {
        assert_same_drawing(primitive, &shipped[*next + i], &format!("{at} [{i}]"));
    }
    *next += rebuilt.len();
}

/// Each mood's shipped tree is the layout posed for that mood: the parts
/// behind the body, the body, the front surface layer, the parts over and
/// in front of it, and the face layer, each with the shipped posture and
/// part turns applied about the shifted pivots, and nothing more but the
/// ground shadow first and the mood's adjuncts last.
#[test]
fn the_layout_posed_for_each_mood_redraws_the_shipped_tree() {
    each_case(|case| {
        let layout = case.layout();
        for mood in MOODS {
            let at = &format!("{} {mood:?}", case.name);
            let tree = case.tree(mood);
            let shipped = &tree.primitives;
            assert_eq!(shipped[0].label, "wp-shadow", "{at}");
            let mut next = 1;
            for order in [DrawOrder::Back, DrawOrder::Behind] {
                for (name, primitives) in parts_in(&layout, order, mood) {
                    assert_section(&primitives, shipped, &mut next, &format!("{at} {name}"));
                }
            }
            let pose = posture_ops(&layout, mood);
            let body = posed(vec![body_primitive(&layout)], &pose);
            assert_section(&body, shipped, &mut next, &format!("{at} body"));
            let surface = posed(layout.front_surface(mood).primitives, &pose);
            assert_section(&surface, shipped, &mut next, &format!("{at} surface"));
            for order in [DrawOrder::Over, DrawOrder::Front] {
                for (name, primitives) in parts_in(&layout, order, mood) {
                    assert_section(&primitives, shipped, &mut next, &format!("{at} {name}"));
                }
            }
            let face = layout.face_layer(mood, 0, false).expect("the resting face");
            let face = posed(face.primitives, &pose);
            assert_section(&face, shipped, &mut next, &format!("{at} face"));
            for adjunct in &shipped[next..] {
                assert!(
                    labelled(adjunct, &ADJUNCTS),
                    "{at}: {} left over",
                    adjunct.label
                );
            }
        }
    });
}

/// Every layer drawing of every mood, blink state and talking opening.
fn all_layers(layout: &Layout) -> Vec<(String, RenderTree)> {
    let mut layers = Vec::new();
    for mood in MOODS {
        for opening in 0..=layout.talking_steps() {
            for blinking in [false, true] {
                layers.push((
                    format!("{mood:?} face {opening} {blinking}"),
                    layout.face_layer(mood, opening, blinking).expect("a face"),
                ));
            }
        }
        for eye in 0..layout.stalk_eyes().len() {
            for blinking in [false, true] {
                layers.push((
                    format!("{mood:?} stalk eye {eye} {blinking}"),
                    layout.stalk_eye_layer(eye, mood, blinking).expect("an eye"),
                ));
            }
        }
        layers.push((format!("{mood:?} front"), layout.front_surface(mood)));
    }
    layers.push(("hide".to_owned(), layout.hide_pattern()));
    layers
}

/// The mood adjuncts drawn beside the creature are in no layer, though the
/// shipped trees draw them.
#[test]
fn mood_adjuncts_are_in_no_layer() {
    let drawn = AtomicUsize::new(0);
    each_case(|case| {
        let layout = case.layout();
        for (name, layer) in all_layers(&layout) {
            for primitive in &layer.primitives {
                assert!(
                    !labelled(primitive, &ADJUNCTS),
                    "{} {name}: {}",
                    case.name,
                    primitive.label
                );
            }
        }
        for mood in MOODS {
            let adjuncts = case
                .tree(mood)
                .primitives
                .iter()
                .filter(|p| labelled(p, &ADJUNCTS))
                .count();
            drawn.fetch_add(adjuncts, Ordering::Relaxed);
        }
    });
    assert!(drawn.into_inner() > 0, "the shipped trees draw adjuncts");
}

/// What the face paints on the skin is drawn in the front surface layers
/// alone, and the happy blush glows: drawn larger than the neutral one.
#[test]
fn skin_paint_is_only_in_the_front_surface_and_the_happy_blush_glows() {
    let glowing = AtomicUsize::new(0);
    each_case(|case| {
        let layout = case.layout();
        for (name, layer) in all_layers(&layout) {
            if name.ends_with("front") {
                continue;
            }
            for primitive in &layer.primitives {
                assert!(
                    !labelled(primitive, &SKIN),
                    "{} {name}: {}",
                    case.name,
                    primitive.label
                );
            }
        }
        let blush = |mood: Mood| -> Vec<Primitive> {
            layout
                .front_surface(mood)
                .primitives
                .into_iter()
                .filter(|p| p.label == "wp-blush")
                .collect()
        };
        let (neutral, happy) = (blush(Mood::Neutral), blush(Mood::Happy));
        assert_eq!(neutral.len(), happy.len(), "{}", case.name);
        for (n, h) in neutral.iter().zip(&happy) {
            if let (Shape::Ellipse { rx, ry, .. }, Shape::Ellipse { rx: hx, ry: hy, .. }) =
                (&n.shape, &h.shape)
            {
                assert!(hx > rx && hy > ry, "{}: the happy blush glows", case.name);
                glowing.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
    assert!(glowing.into_inner() > 0, "no case has a blush that glows");
}

/// A blink shuts every open eye and changes nothing but the eyes and their
/// lids, on the face and on every stalk.
#[test]
fn blinking_changes_only_the_eyes() {
    each_case(|case| {
        let layout = case.layout();
        for mood in MOODS {
            let mut pairs = Vec::new();
            for opening in 0..=layout.talking_steps() {
                pairs.push((
                    format!("face {opening}"),
                    layout.face_layer(mood, opening, false).expect("a face"),
                    layout.face_layer(mood, opening, true).expect("a face"),
                ));
            }
            for eye in 0..layout.stalk_eyes().len() {
                pairs.push((
                    format!("stalk eye {eye}"),
                    layout.stalk_eye_layer(eye, mood, false).expect("an eye"),
                    layout.stalk_eye_layer(eye, mood, true).expect("an eye"),
                ));
            }
            for (name, open, shut) in pairs {
                let at = format!("{} {mood:?} {name}", case.name);
                let rest = |tree: &RenderTree| -> Vec<Primitive> {
                    tree.primitives
                        .iter()
                        .filter(|p| !labelled(p, &EYE))
                        .cloned()
                        .collect()
                };
                assert_eq!(rest(&open), rest(&shut), "{at}");
                // Nothing of an open eye is left: no white, iris, pupil or
                // shine, and no crease or lash.
                for primitive in &shut.primitives {
                    assert!(
                        !labelled(
                            primitive,
                            &[
                                "wp-sclera",
                                "wp-iris",
                                "wp-pupil",
                                "wp-shine",
                                "wp-crease",
                                "wp-lash",
                                "wp-squint"
                            ]
                        ),
                        "{at}: {} in a blink",
                        primitive.label
                    );
                }
            }
        }
    });
}

/// Talking changes only the mouth. Its openings grow no less open from
/// step to step, the last differs from the mouth the mood draws wherever
/// the face draws a mouth, and a face with no mouth has no openings.
#[test]
fn talking_opens_only_the_mouth_step_by_step() {
    each_case(|case| {
        let layout = case.layout();
        let steps = layout.talking_steps();
        assert!(steps == 0 || steps == 3, "{}", case.name);
        for mood in MOODS {
            let at = format!("{} {mood:?}", case.name);
            assert!(layout.face_layer(mood, steps + 1, false).is_none(), "{at}");
            let mouth = |opening: u8| -> (Vec<Primitive>, Vec<Primitive>) {
                layout
                    .face_layer(mood, opening, false)
                    .expect("a face")
                    .primitives
                    .into_iter()
                    .partition(|p| labelled(p, &MOUTH))
            };
            let (resting, others) = mouth(0);
            if steps == 0 {
                assert!(resting.is_empty(), "{at}: a mouth with no openings");
                continue;
            }
            assert!(!resting.is_empty(), "{at}: no mouth");
            let mut lowest = f64::NEG_INFINITY;
            for opening in 1..=steps {
                let (talking, rest) = mouth(opening);
                assert_eq!(rest, others, "{at} {opening}: only the mouth talks");
                let bottom = union(talking.iter().filter_map(ink_bounds))
                    .expect("a talking mouth")
                    .bottom;
                assert!(
                    bottom >= lowest,
                    "{at} {opening}: the mouth closes, {bottom} above {lowest}"
                );
                lowest = bottom;
                if opening == steps {
                    assert_ne!(talking, resting, "{at}: the full step is the drawn mouth");
                }
            }
        }
    });
}

/// Whether `outer` holds `inner`.
fn holds(outer: Bounds, inner: Bounds) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

/// The face canvas is the smallest whole-unit square that holds the face
/// box, the face box holds every face drawing of every mood, opening and
/// blink, and version 1 and version 2 in today's colours share both.
#[test]
fn the_face_canvas_holds_every_face_drawing() {
    each_case(|case| {
        let layout = case.layout();
        let Some(face_box) = layout.face_box() else {
            panic!("{}: no face box", case.name)
        };
        let canvas = layout.face_canvas().expect("a face canvas");
        let square = canvas.bounds();
        assert!(holds(square, face_box), "{}", case.name);
        let wide = face_box.right.ceil() - face_box.left.floor();
        let tall = face_box.bottom.ceil() - face_box.top.floor();
        assert_eq!(f64::from(canvas.extent), wide.max(tall), "{}", case.name);
        for mood in MOODS {
            for opening in 0..=layout.talking_steps() {
                for blinking in [false, true] {
                    let face = layout.face_layer(mood, opening, blinking).expect("a face");
                    for primitive in &face.primitives {
                        let ink = ink_bounds(primitive).expect("ink");
                        assert!(
                            holds(face_box, ink),
                            "{} {mood:?} {opening} {blinking}: {} outside the face box",
                            case.name,
                            primitive.label
                        );
                    }
                }
            }
        }
        if case.version == Version::V2 && case.genome[SCHEME_BYTE] & 1 == 0 {
            let v1 = Layout::from_genome(&case.genome, Version::V1);
            assert_eq!(v1.face_box(), layout.face_box(), "{}", case.name);
            assert_eq!(v1.face_canvas(), layout.face_canvas(), "{}", case.name);
        }
    });
}

/// The hide pattern alone is the front surface's pattern without the fade
/// round the face.
#[test]
fn the_hide_pattern_is_the_front_pattern_unfaded() {
    each_case(|case| {
        let layout = case.layout();
        let front: Vec<Primitive> = layout
            .front_surface(Mood::Neutral)
            .primitives
            .into_iter()
            .filter(|p| !p.effects.is_empty())
            .map(|mut p| {
                p.effects.clear();
                p
            })
            .collect();
        assert_eq!(layout.hide_pattern().primitives, front, "{}", case.name);
    });
}

/// A spot check of the layout's anatomy against the notes the decode keeps:
/// the body plan, the masses a plan counts, and every crest, tail, limb,
/// eye stalk and arm part, which the notes must name. (A note can name a
/// crest or a limb that was welded whole into the outline and has no part
/// of its own.)
#[test]
fn the_anatomy_matches_the_decode_notes() {
    for case in cases().iter().filter(|c| c.version == Version::V1) {
        let layout = case.layout();
        let creature = decode(&case.genome);
        let notes = &creature.anatomy;
        let at = &case.name;
        assert_eq!(layout.plan(), creature.plan, "{at}");
        let count = |kind: MassKind| layout.masses().iter().filter(|m| m.kind == kind).count();
        assert_eq!(layout.masses()[0].kind, MassKind::Head, "{at}");
        assert_eq!(count(MassKind::Head), 1, "{at}");
        for note in notes {
            let leading =
                |suffix: &str| -> Option<usize> { note.strip_suffix(suffix)?.parse().ok() };
            if let Some(n) = leading(" tentacles") {
                assert_eq!(count(MassKind::Tentacle), n, "{at}: {note}");
            }
            if let Some(n) = leading(" segments").or_else(|| leading(" segments with knobs")) {
                assert_eq!(count(MassKind::Segment), n, "{at}: {note}");
            }
        }
        let named = |wanted: &dyn Fn(&str) -> bool| notes.iter().any(|note| wanted(note));
        for part in layout.parts() {
            let (name, kind) = (part.name.as_str(), part.kind);
            let found = if name == "crest" {
                part.side == Side::Centre && named(&|note| note == format!("{kind} crest"))
            } else if name == "tail" {
                named(&|note| note.ends_with(" tail"))
            } else if name.starts_with("limb-") {
                named(&|note| {
                    note.split(", ")
                        .any(|item| item == kind || item.ends_with(&format!(" of {kind}")))
                })
            } else if name.starts_with("eyestalk-") {
                creature.eye_plan == "stalks"
            } else if name == "arm-r" || name == "arm-l" {
                named(&|note| note.ends_with("arms"))
            } else {
                true
            };
            assert!(found, "{at}: {name} ({kind}) is not in {notes:?}");
            assert!(
                LIMB_KINDS.contains(&kind) || !name.starts_with("limb-"),
                "{at}"
            );
        }
        // Mirrored pairs share a pair index and lie on opposite sides.
        for part in layout.parts() {
            let twins: Vec<&AnatomyPart> = layout
                .parts()
                .iter()
                .filter(|p| p.pair == part.pair)
                .collect();
            assert!(twins.len() <= 2, "{at}: {}", part.name);
            if twins.len() == 2 {
                assert_ne!(twins[0].side, twins[1].side, "{at}: {}", part.name);
            }
        }
    }
}

/// The corpus and the fixtures hold a creature shifted sideways whose
/// waiting tilt is not zero, one with both a hide pattern and a belly, one
/// with eyes on stalks, and one with eyes on stalks shifted sideways.
#[test]
fn the_cases_cover_the_fixtures() {
    let layouts: Vec<Layout> = cases().iter().map(Case::layout).collect();
    assert!(layouts
        .iter()
        .any(|l| l.shift() != 0.0 && l.posture(Mood::Waiting).tilt != 0.0));
    assert!(layouts.iter().any(|l| {
        let front = l.front_surface(Mood::Neutral);
        !l.hide_pattern().primitives.is_empty()
            && front
                .primitives
                .iter()
                .any(|p| p.label.starts_with("wp-belly"))
    }));
    assert!(layouts.iter().any(|l| !l.stalk_eyes().is_empty()));
    assert!(layouts
        .iter()
        .any(|l| !l.stalk_eyes().is_empty() && l.shift() != 0.0));
}

#[test]
fn a_layout_can_be_shared_between_threads() {
    fn shared<T: Send + Sync + Clone>() {}
    shared::<Layout>();
}

/// Version 4's layout of probe genome `seed`, as lopsided as `strength`
/// says, and the creature it describes as the drawing draws it.
fn version_4(seed: u64, strength: u8) -> (Layout, Built) {
    let mut genome = avatar_svg::wild::probe_genome(seed);
    genome[LOPSIDED] = strength;
    genome[LOPSIDED + 1] = strength;
    let layout = Layout::from_genome(&genome, Version::V4);
    (layout, crate::built(&genome, Version::V4))
}

/// The points of a drawn part and of its layout part, one for one.
fn point_pairs(drawn: &Part, part: &AnatomyPart) -> Vec<([f64; 2], (f64, f64))> {
    // A line with no stroke is in no layout.
    let layers = drawn.layers.iter().filter(|l| match l.shape {
        PartShape::Curve { .. } => l.line.is_some(),
        _ => true,
    });
    let mut out = vec![(drawn.root, part.root)];
    for (layer, shape) in layers.zip(&part.shapes) {
        match (&layer.shape, &shape.geometry) {
            (PartShape::Poly(a), Geometry::Polygon(b))
            | (PartShape::Curve { pts: a, .. }, Geometry::Line(b))
            | (PartShape::Tube { pts: a, .. }, Geometry::Tube { path: b, .. }) => {
                assert_eq!(a.len(), b.len());
                out.extend(a.iter().copied().zip(b.iter().copied()));
            }
            (PartShape::Set(a), Geometry::Polygons(b)) => {
                let (a, b) = (a.iter().flatten(), b.iter().flatten());
                out.extend(a.copied().zip(b.copied()));
            }
            (PartShape::Disc { x, y, .. }, Geometry::Disc { centre, .. })
            | (PartShape::Glow { x, y, .. }, Geometry::Glow { centre, .. }) => {
                out.push(([*x, *y], *centre));
            }
            (a, b) => panic!("{a:?} is laid out as {b:?}"),
        }
    }
    out
}

/// The bend takes every point of a lopsided creature's even outline and
/// parts to where the drawing has it.
#[test]
fn the_bend_takes_the_even_creature_to_its_drawing() {
    let mut whole = 0;
    for seed in 0..60 {
        let (layout, drawn) = version_4(seed, 255);
        let bend = layout.bend().expect("a lopsided creature is bent");
        let near = |at: (f64, f64), to: [f64; 2], what: &str| {
            let (dx, dy) = (at.0 - layout.shift() - to[0], at.1 - to[1]);
            // The even points are written to a tenth, and the bend can
            // stretch what that leaves out a little.
            let off = (dx * dx + dy * dy).sqrt();
            assert!(off < 0.2, "seed {seed}, {what}: {off} away");
        };
        let ends = drawn.body_segs.iter().map(|s| s.end());
        let steps = layout.outline().steps.iter().map(|s| match *s {
            OutlineStep::Line(p) | OutlineStep::Cubic(_, _, p) => p,
        });
        near(
            bend.at(layout.outline().start),
            drawn.body_start,
            "the start",
        );
        for (p, to) in steps.zip(ends) {
            near(bend.at(p), to, "the outline");
        }
        assert_eq!(layout.parts().len(), drawn.parts.len());
        for (i, (part, of)) in layout.parts().iter().zip(&drawn.parts).enumerate() {
            for (to, p) in point_pairs(of, part) {
                near(bend.part_at(i, p), to, &part.name);
            }
            whole += usize::from(matches!(bend.part(i), PartBend::Whole { .. }));
        }
        for eye in layout.stalk_eyes() {
            let to = [eye.drawn.0 - layout.shift(), eye.drawn.1];
            near(bend.part_at(eye.part, eye.centre), to, "a stalk eye");
        }
        let ground = (layout.axis_x() + 30.0, layout.ground_y());
        assert_eq!(bend.at(ground).1, ground.1, "seed {seed}: the ground");
        let p = (layout.axis_x() - 20.0, layout.ground_y() - 90.0);
        let there = bend.at(bend.back(p));
        assert!((there.0 - p.0).abs() < 1e-6 && (there.1 - p.1).abs() < 1e-6);
    }
    assert!(whole > 60, "{whole} parts are moved as a whole");
}

/// The creature a lopsided one was bent from is its own mirror image, and
/// one that isn't lopsided has no bend.
#[test]
fn a_version_4_layout_describes_an_even_creature() {
    for seed in 0..60 {
        for strength in [0, 255] {
            let (layout, _) = version_4(seed, strength);
            assert_eq!(layout.bend().is_some(), strength > 0, "seed {seed}");
            let points = layout.outline().polygon(1);
            let mirror = |p: (f64, f64)| (2.0 * layout.axis_x() - p.0, p.1);
            for p in &points {
                let m = mirror(*p);
                let near = |q: &(f64, f64)| (q.0 - m.0).abs() < 1e-6 && (q.1 - m.1).abs() < 1e-6;
                assert!(
                    points.iter().any(near),
                    "seed {seed}: {p:?} has no mirror image"
                );
            }
            let parts = layout.parts();
            for pair in parts.windows(2).filter(|p| p[0].pair == p[1].pair) {
                let m = mirror(pair[1].root);
                assert!((pair[0].root.0 - m.0).abs() < 1e-6, "seed {seed}");
                assert_eq!(pair[0].shapes.len(), pair[1].shapes.len(), "seed {seed}");
            }
        }
    }
}

/// The outline of a polygon that is said to run as a limb does goes down one
/// side of it and back up the other: the line from each point to the one
/// across from it lies square to the limb's middle line, about, and its
/// middle line is longer than a ball's would be.
#[test]
fn a_limbs_outline_runs_down_one_side_and_up_the_other() {
    let mut limbs = 0;
    for seed in 0..200 {
        let (layout, _) = version_4(seed, 0);
        for part in layout.parts() {
            for shape in &part.shapes {
                let rings: Vec<&Vec<(f64, f64)>> = match &shape.geometry {
                    Geometry::Polygon(ring) => vec![ring],
                    Geometry::Polygons(rings) => rings.iter().collect(),
                    _ => Vec::new(),
                };
                assert_eq!(rings.len(), shape.runs.len());
                for (ring, run) in rings.iter().zip(&shape.runs) {
                    if !matches!(run, Run::Limb { .. }) {
                        continue;
                    }
                    limbs += 1;
                    let n = ring.len();
                    let across: Vec<_> = (0..n / 2)
                        .map(|i| {
                            let (a, b) = (ring[i], ring[n - 1 - i]);
                            let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
                            (middle, (b.0 - a.0, b.1 - a.1))
                        })
                        .collect();
                    // How far the lines across lean along the limb, each
                    // counted by how far the limb goes on from there.
                    let (mut lean, mut length) = (0.0, 0.0);
                    for w in across.windows(2) {
                        let (d, c) = ((w[1].0 .0 - w[0].0 .0, w[1].0 .1 - w[0].0 .1), w[0].1);
                        let long = |v: (f64, f64)| (v.0 * v.0 + v.1 * v.1).sqrt();
                        let (l, m) = (long(d), long(c));
                        if m > 1.0 {
                            lean += ((d.0 * c.0 + d.1 * c.1) / m).abs();
                            length += l;
                        }
                    }
                    let at = format!("seed {seed}, {} {}", part.name, shape.piece);
                    assert!(lean <= 0.45 * length, "{at}: {lean} of {length}");
                }
            }
        }
    }
    assert!(limbs > 1000, "{limbs} limbs");
}
