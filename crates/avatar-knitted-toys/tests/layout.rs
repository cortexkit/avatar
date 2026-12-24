//! Checks that `avatar_knitted_toys::layout::Layout` describes the drawn
//! toy: its face layers, posed as each mood poses the toy, are the face ink
//! the shipped trees draw at every detail size; blinking and talking change
//! only the eyes and the mouth, as the layout promises; the face owners'
//! layers split the face layer between them inside their ink boxes; and
//! every piece and part sits, faces and hangs where the drawing draws it.
//!
//! The cases are the committed corpus genomes at the versions the corpus
//! draws them, and probe genomes at version 1 chosen so that every eye
//! mount, snout, plan and kind of part is drawn at least once (each
//! fixture's purpose is checked by `the_probes_cover_every_kind`). The same
//! probes are drawn at version 4, which grows every part from the genome, as
//! lopsided as their genomes make them and, a second time, as lopsided as a
//! toy can be.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use avatar_knitted_toys::layout::{
    ArmKind, Bounds, Construction, CrownKind, EarKind, EyeMount, FaceOwner, Form, Host, Layout,
    LegKind, Material, PartKind, PatchKind, PieceRole, Placement, Plan, Side, SnoutKind, TailKind,
    Version, MOOD_MARKS,
};
use avatar_knitted_toys::{render_tree, render_tree_v2, render_tree_v3, render_tree_v4};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::wild::math::{cos, sin};
use avatar_svg::{
    Bam16, Mood, Primitive, RenderTree, Segment, Shape, StrokeJoin, TransformOp, Q32,
};

const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

/// The detail sizes the 2D drawing changes what it draws at: below 40 an
/// eye keeps a least size, below 56 it draws plain yarn, below 100 rows as
/// grooves, and every stitch from 100.
const DETAILS: [u32; 4] = [39, 55, 99, 256];

/// The probe genomes kept beside the corpus. Probes 0 to 30 between them
/// carry stalk and bump eyes (on one piece and stacked), every snout, four
/// arms, wings, tentacle arms and legs, toe beans, antlers, plates,
/// antennae, a sprout, frills, ram's horns, gills, tentacle ears behind a
/// stacked head, joint buttons, a heart, one eye and three; probe 37 has a
/// pompom tail, probe 46 a crest of spines, probe 67 a unicorn horn and
/// probe 212 a tuft.
fn probes() -> Vec<u64> {
    (0..=30).chain([37, 46, 67, 212]).collect()
}

/// The classes the face layer holds: the eyes and their lids, the brows,
/// the nose, the mouth, the cheeks, a pig snout's nostrils and the sad
/// tear.
const FACE: &[&str] = &[
    "eye-white",
    "socket",
    "iris",
    "gloss",
    "pupil",
    "eye-dome",
    "eye-stitched",
    "eye-closed",
    "lashes",
    "lid felt",
    "lid-line",
    "lid lower-lid felt",
    "eye-shut",
    "brow brow-r",
    "brow brow-l",
    "nose-felt",
    "nose-stitched",
    "nose-safety",
    "philtrum",
    "mouth-line",
    "fang",
    "tooth",
    "tongue",
    "mouth-open felt",
    "tongue felt",
    "teeth",
    "teeth-line",
    "blush",
    "blush-stitch",
    "nostril",
    "tear",
];

/// The eyes' classes.
const EYE: &[&str] = &[
    "eye-white",
    "socket",
    "iris",
    "gloss",
    "pupil",
    "eye-dome",
    "eye-stitched",
    "eye-closed",
    "lashes",
    "lid felt",
    "lid-line",
    "lid lower-lid felt",
    "eye-shut",
];

/// What only an open eye draws.
const OPEN_EYE: &[&str] = &[
    "socket",
    "iris",
    "gloss",
    "pupil",
    "eye-dome",
    "eye-stitched",
    "lid felt",
    "lid-line",
    "lid lower-lid felt",
];

/// The mouth's classes.
const MOUTH: &[&str] = &[
    "philtrum",
    "mouth-line",
    "fang",
    "tooth",
    "tongue",
    "mouth-open felt",
    "tongue felt",
    "teeth",
    "teeth-line",
];

/// Labels drawn over another shape, which belong to that shape: a felt
/// shape's running stitch, a highlight, satin stitches.
const OVER: &[&str] = &["running-stitch", "shine", "satin"];

/// The mood marks drawn beside the head, which no face layer carries.
const BESIDE: &[&str] = &["sweat-drop", "sparkle", "french-knot", "anger-mark", "zz"];

/// The byte whose bit 0 picks version 2's colours.
const SCHEME_BYTE: usize = 16_002;

/// The bytes that say how lopsided version 4 makes a toy: the most with both
/// at 255.
const LOPSIDED_BYTES: [usize; 2] = [2304, 2305];

/// One toy drawn at one version.
struct Case {
    name: String,
    genome: Box<[u8; 16_384]>,
    version: Version,
}

impl Case {
    fn tree(&self, mood: Mood, detail: u32) -> RenderTree {
        match self.version {
            Version::V1 => render_tree(&self.genome, mood, Some(detail)),
            Version::V2 => render_tree_v2(&self.genome, mood, Some(detail)),
            Version::V3 => render_tree_v3(&self.genome, mood, Some(detail)),
            Version::V4 => render_tree_v4(&self.genome, mood, Some(detail)),
        }
    }

    fn layout(&self) -> Layout {
        Layout::from_genome(&self.genome, self.version)
    }
}

fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn genome(project_id: &str) -> Box<[u8; 16_384]> {
    let path = vectors().join("wild").join(format!("{project_id}.hex"));
    let hex = fs::read_to_string(&path).expect("read the corpus genome");
    let hex = hex.trim();
    assert_eq!(hex.len(), 32_768, "{} is not 16,384 bytes", path.display());
    let mut out = Box::new([0_u8; 16_384]);
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome hex");
    }
    out
}

/// Every genome and version the corpus draws, then every probe at version 1
/// and twice at version 4.
fn cases() -> Vec<Case> {
    let text = fs::read_to_string(vectors().join("knitted-toys/corpus.tsv")).expect("corpus.tsv");
    let mut seen = BTreeSet::new();
    let mut cases = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let fields: Vec<&str> = line.split('\t').collect();
        let (id, version) = (fields[0], fields[2]);
        if !seen.insert((id.to_owned(), version.to_owned())) {
            continue;
        }
        cases.push(Case {
            name: format!("{id} v{version}"),
            genome: genome(id),
            version: match version {
                "1" => Version::V1,
                "2" => Version::V2,
                "3" => Version::V3,
                "4" => Version::V4,
                other => panic!("corpus.tsv version {other}"),
            },
        });
    }
    for seed in probes() {
        let genome = Box::new(avatar_svg::wild::probe_genome(seed));
        let mut lopsided = genome.clone();
        for at in LOPSIDED_BYTES {
            lopsided[at] = 255;
        }
        for (what, genome, version) in [
            ("v1", genome.clone(), Version::V1),
            ("v4", genome, Version::V4),
            ("v4 lopsided", lopsided, Version::V4),
        ] {
            cases.push(Case {
                name: format!("probe-{seed} {what}"),
                genome,
                version,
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

/// Each primitive's class: its label, or for a stitch, a highlight or satin
/// drawn over a shape, the class of that shape.
fn classes(primitives: &[Primitive]) -> Vec<String> {
    let mut last = String::new();
    primitives
        .iter()
        .map(|p| {
            if !OVER.contains(&p.label.as_str()) {
                last = p.label.clone();
            }
            last.clone()
        })
        .collect()
}

/// The primitives of `tree` whose class is one of `of`, in order.
fn of_classes(primitives: &[Primitive], of: &[&str]) -> Vec<Primitive> {
    primitives
        .iter()
        .zip(classes(primitives))
        .filter(|(_, class)| of.contains(&class.as_str()))
        .map(|(p, _)| p.clone())
        .collect()
}

/// A toy coordinate in tree units, written to a tenth of a toy unit, from
/// a canvas length `v` the layout gives.
fn tree_len(v: f64, scale: f64) -> i64 {
    ((v / scale * 10.0).round() as i64) * 10
}

/// A turn of `degrees` as the drawing writes it.
fn bam(degrees: f64) -> Bam16 {
    let tenths = (degrees * 10.0).round() as i64;
    let num = tenths * 65_536;
    let rounded = if num >= 0 {
        (num + 1_800) / 3_600
    } else {
        -((-num + 1_800) / 3_600)
    };
    Bam16(rounded.rem_euclid(65_536) as u16)
}

fn q32(x: f64) -> Q32 {
    Q32((x * Q32::ONE.0 as f64).round() as i64)
}

/// The transform a mood gives what hangs on joint `joint`, in toy units
/// after the fit, rebuilt from the layout's joints and poses.
fn joint_ops(layout: &Layout, joint: usize, mood: Mood) -> Vec<TransformOp> {
    let fit = layout.fit();
    let mut chain = Vec::new();
    let mut at = Some(joint);
    while let Some(j) = at {
        chain.push(j);
        at = layout.joints()[j].parent;
    }
    chain.reverse();
    let mut ops = Vec::new();
    for j in chain {
        let joint = &layout.joints()[j];
        let pose = joint.pose(mood);
        let px = tree_len(joint.pivot.0 - fit.offset.0, fit.scale);
        let py = tree_len(joint.pivot.1 - fit.offset.1, fit.scale);
        if pose.shift != (0.0, 0.0) {
            ops.push(TransformOp::Translate {
                tx: tree_len(pose.shift.0, fit.scale),
                ty: tree_len(pose.shift.1, fit.scale),
            });
        }
        if pose.turn != 0.0 {
            ops.push(TransformOp::Rotate {
                angle: bam(pose.turn),
                cx: px,
                cy: py,
            });
        }
        if pose.scale != (1.0, 1.0) {
            ops.push(TransformOp::Translate { tx: px, ty: py });
            ops.push(TransformOp::Scale {
                sx: q32(pose.scale.0),
                sy: q32(pose.scale.1),
            });
            ops.push(TransformOp::Translate { tx: -px, ty: -py });
        }
    }
    ops
}

/// The joint a face owner's features hang on.
fn owner_joint(layout: &Layout, owner: FaceOwner) -> usize {
    match owner {
        FaceOwner::Head | FaceOwner::Snout => layout.pieces()[layout.face_piece()].joint,
        FaceOwner::Eye(Side::Right) => layout.joint_named("stalkR").expect("a right stalk"),
        FaceOwner::Eye(_) => layout.joint_named("stalkL").expect("a left stalk"),
    }
}

/// `p`, drawn at rest in the frame, posed by `ops` inside the fit.
fn posed(p: &Primitive, ops: &[TransformOp]) -> Primitive {
    let mut out = p.clone();
    let transform = out.transform.as_mut().expect("a face primitive is placed");
    let rest = transform.ops.split_off(2);
    transform.ops.extend_from_slice(ops);
    transform.ops.extend(rest);
    out
}

/// The full face layer with each primitive's owner, found by walking the
/// owners' layers alongside it. Panics unless the owners' layers split the
/// face layer between them, each in the face layer's order.
fn owned(
    layout: &Layout,
    mood: Mood,
    detail: u32,
    opening: u8,
    blinking: bool,
    at: &str,
) -> Vec<(FaceOwner, Primitive)> {
    let full = layout
        .face_layer(mood, detail, opening, blinking)
        .expect("a face layer")
        .primitives;
    let layers: Vec<(FaceOwner, Vec<Primitive>)> = layout
        .face_owners()
        .iter()
        .map(|&o| {
            let layer = layout
                .owner_layer(o, mood, detail, opening, blinking)
                .expect("an owner's layer");
            (o, layer.primitives)
        })
        .collect();
    let mut next = vec![0; layers.len()];
    let out = full
        .into_iter()
        .map(|p| {
            let k = (0..layers.len())
                .find(|&k| layers[k].1.get(next[k]) == Some(&p))
                .unwrap_or_else(|| panic!("{at}: {} is in no owner's layer", p.label));
            next[k] += 1;
            (layers[k].0, p)
        })
        .collect();
    for (k, (owner, layer)) in layers.iter().enumerate() {
        assert_eq!(
            next[k],
            layer.len(),
            "{at}: {owner:?} carries what the face layer lacks"
        );
    }
    out
}

/// Where a chain of transform operations takes a tree point, in canvas
/// units.
fn map_point(ops: &[TransformOp], x: f64, y: f64) -> (f64, f64) {
    let (mut x, mut y) = (x, y);
    for op in ops.iter().rev() {
        (x, y) = match *op {
            TransformOp::Translate { tx, ty } => (x + tx as f64, y + ty as f64),
            TransformOp::Scale { sx, sy } => (
                x * sx.0 as f64 / Q32::ONE.0 as f64,
                y * sy.0 as f64 / Q32::ONE.0 as f64,
            ),
            TransformOp::Rotate { angle, cx, cy } => {
                let a = f64::from(angle.0) / 65_536.0 * std::f64::consts::TAU;
                let (dx, dy) = (x - cx as f64, y - cy as f64);
                (
                    cx as f64 + dx * cos(a) - dy * sin(a),
                    cy as f64 + dx * sin(a) + dy * cos(a),
                )
            }
        };
    }
    (x / 100.0, y / 100.0)
}

fn ops_of(p: &Primitive) -> &[TransformOp] {
    p.transform.as_ref().map_or(&[], |t| &t.ops)
}

/// The runs of points a primitive's path draws, in canvas units.
fn runs(p: &Primitive) -> Vec<Vec<(f64, f64)>> {
    let ops = ops_of(p);
    let points = |segments: &[Segment]| {
        segments
            .iter()
            .map(|s| match *s {
                Segment::MoveTo { x, y } | Segment::LineTo { x, y } => {
                    map_point(ops, x as f64, y as f64)
                }
                Segment::CubicTo { x, y, .. } => map_point(ops, x as f64, y as f64),
            })
            .collect::<Vec<_>>()
    };
    match &p.shape {
        Shape::Path { segments, .. } => vec![points(segments)],
        Shape::CompoundPath { subpaths, .. } => {
            subpaths.iter().map(|s| points(&s.segments)).collect()
        }
        _ => Vec::new(),
    }
}

/// A circle's centre and radius in canvas units, for a primitive whose
/// transform scales evenly.
fn circle(p: &Primitive) -> Option<((f64, f64), f64)> {
    let Shape::Circle { cx, cy, r } = p.shape else {
        return None;
    };
    let ops = ops_of(p);
    let c = map_point(ops, cx as f64, cy as f64);
    let e = map_point(ops, (cx + r) as f64, cy as f64);
    Some((
        c,
        ((e.0 - c.0) * (e.0 - c.0) + (e.1 - c.1) * (e.1 - c.1)).sqrt(),
    ))
}

/// The box a primitive puts ink in, in canvas units: its points' extremes
/// grown by its stroke's reach, half its width or four times that for a
/// miter join, for a transform that scales evenly.
fn bounds(p: &Primitive) -> Bounds {
    let ops = ops_of(p);
    let o = map_point(ops, 0.0, 0.0);
    let e = map_point(ops, 100.0, 0.0);
    let stretch = ((e.0 - o.0) * (e.0 - o.0) + (e.1 - o.1) * (e.1 - o.1)).sqrt() / 100.0;
    let mut points: Vec<(f64, f64)> = runs(p).concat();
    let mut radii = |cx: i64, cy: i64, rx: i64, ry: i64| {
        let c = map_point(ops, cx as f64, cy as f64);
        let (hx, hy) = (rx as f64 * stretch, ry as f64 * stretch);
        points.push((c.0 - hx, c.1 - hy));
        points.push((c.0 + hx, c.1 + hy));
    };
    match p.shape {
        Shape::Circle { cx, cy, r } => radii(cx, cy, r, r),
        Shape::Ellipse { cx, cy, rx, ry } => radii(cx, cy, rx, ry),
        _ => {}
    }
    let reach = p.stroke.as_ref().map_or(0.0, |s| {
        let half = s.width as f64 / 2.0 * stretch;
        if s.join == StrokeJoin::Miter {
            half * 4.0
        } else {
            half
        }
    });
    let fold = |pick: fn(&(f64, f64)) -> f64, start: f64, f: fn(f64, f64) -> f64| {
        points.iter().map(pick).fold(start, f)
    };
    Bounds {
        left: fold(|q| q.0, f64::INFINITY, f64::min) - reach,
        top: fold(|q| q.1, f64::INFINITY, f64::min) - reach,
        right: fold(|q| q.0, f64::NEG_INFINITY, f64::max) + reach,
        bottom: fold(|q| q.1, f64::NEG_INFINITY, f64::max) + reach,
    }
}

fn union(boxes: impl IntoIterator<Item = Bounds>) -> Option<Bounds> {
    boxes.into_iter().reduce(|a, b| Bounds {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
}

/// Whether `outer` holds `inner`, to rounding.
fn holds(outer: Bounds, inner: Bounds) -> bool {
    let e = 1e-6;
    outer.left <= inner.left + e
        && outer.top <= inner.top + e
        && outer.right >= inner.right - e
        && outer.bottom >= inner.bottom - e
}

/// At opening 0 with eyes open, each face layer, posed as the mood poses
/// each owner, is exactly the face ink the shipped tree draws, at every
/// detail size and in every mood.
#[test]
fn the_face_layer_posed_is_the_drawn_face_ink() {
    each_case(|case| {
        let layout = case.layout();
        for detail in DETAILS {
            for mood in MOODS {
                let at = format!("{} {mood:?} at {detail}", case.name);
                let drawn = of_classes(&case.tree(mood, detail).primitives, FACE);
                assert!(!drawn.is_empty(), "{at}: no face ink drawn");
                let rebuilt: Vec<Primitive> = owned(&layout, mood, detail, 0, false, &at)
                    .iter()
                    .map(|(owner, p)| {
                        posed(p, &joint_ops(&layout, owner_joint(&layout, *owner), mood))
                    })
                    .collect();
                assert_eq!(rebuilt.len(), drawn.len(), "{at}: face ink count");
                for (i, (r, d)) in rebuilt.iter().zip(&drawn).enumerate() {
                    assert_eq!(r, d, "{at}: face primitive {i} ({})", d.label);
                }
            }
        }
    });
}

/// Every mood mark is either in the face layer or in no layer, as
/// `MOOD_MARKS` lists it, and each is drawn by some case. Versions 3 and 4
/// draw Blocked as waiting rather than anger, so their Blocked toy draws no
/// anger mark, in its tree or in any layer.
#[test]
fn mood_marks_are_in_the_face_layer_only_where_listed() {
    let drawn = std::sync::Mutex::new(BTreeSet::new());
    each_case(|case| {
        let layout = case.layout();
        for mark in MOOD_MARKS {
            let at = format!("{} {:?} {}", case.name, mark.mood, mark.class);
            let tree = case.tree(mark.mood, 256);
            let in_tree = tree.primitives.iter().any(|p| p.label == mark.class);
            let waits = matches!(case.version, Version::V3 | Version::V4);
            let drawn_here = !(waits && mark.mood == Mood::Blocked);
            assert_eq!(in_tree, drawn_here, "{at}: the mood draws its mark");
            if in_tree {
                drawn.lock().expect("lock").insert(mark.class);
            }
            for opening in 0..=layout.talking_steps() {
                for blinking in [false, true] {
                    let face = layout
                        .face_layer(mark.mood, 256, opening, blinking)
                        .expect("a face layer");
                    let in_face = face.primitives.iter().any(|p| p.label == mark.class);
                    assert_eq!(in_face, mark.in_face_layer && drawn_here, "{at}");
                }
            }
        }
        for mood in MOODS {
            let face = layout.face_layer(mood, 39, 0, false).expect("a face layer");
            for p in &face.primitives {
                assert!(
                    !BESIDE.contains(&p.label.as_str()),
                    "{} {mood:?}",
                    case.name
                );
            }
        }
    });
    let drawn = drawn.into_inner().expect("lock");
    assert_eq!(drawn.len(), MOOD_MARKS.len(), "{drawn:?}");
}

/// The owners' layers split every face layer between them, each owner's
/// ink lies in its ink box, and the face box is the union of the ink
/// boxes and holds every face layer.
#[test]
fn owner_layers_split_the_face_layer_inside_their_ink_boxes() {
    each_case(|case| {
        let layout = case.layout();
        let owners = layout.face_owners();
        assert_eq!(owners[0], FaceOwner::Head, "{}", case.name);
        assert_eq!(
            owners.contains(&FaceOwner::Snout),
            layout
                .parts()
                .iter()
                .any(|p| matches!(p.kind, PartKind::Snout(_))),
            "{}",
            case.name
        );
        assert_eq!(
            owners.contains(&FaceOwner::Eye(Side::Right)),
            layout.eye_mount() != EyeMount::Face,
            "{}",
            case.name
        );
        for absent in [FaceOwner::Snout, FaceOwner::Eye(Side::Left)] {
            if !owners.contains(&absent) {
                assert!(layout
                    .owner_layer(absent, Mood::Neutral, 256, 0, false)
                    .is_none());
            }
        }
        for detail in [39, 256] {
            let boxes: Vec<(FaceOwner, Option<Bounds>)> = owners
                .iter()
                .map(|&o| (o, layout.ink_box(o, detail)))
                .collect();
            let face_box = layout.face_box(detail).expect("a face box");
            assert_eq!(
                union(boxes.iter().filter_map(|b| b.1)),
                Some(face_box),
                "{} at {detail}",
                case.name
            );
            for mood in MOODS {
                for opening in 0..=layout.talking_steps() {
                    for blinking in [false, true] {
                        let at = format!("{} {mood:?} {opening} {blinking} at {detail}", case.name);
                        for (owner, p) in owned(&layout, mood, detail, opening, blinking, &at) {
                            let ink = bounds(&p);
                            let own = boxes
                                .iter()
                                .find(|b| b.0 == owner)
                                .and_then(|b| b.1)
                                .expect("an owner with ink has an ink box");
                            assert!(holds(own, ink), "{at}: {owner:?} {} {ink:?}", p.label);
                            assert!(holds(face_box, ink), "{at}: {}", p.label);
                        }
                    }
                }
            }
        }
        // The features each owner carries.
        let face = owned(&layout, Mood::Neutral, 256, 0, false, &case.name);
        for (owner, p) in &face {
            match owner {
                FaceOwner::Eye(_) => assert!(
                    EYE.contains(&p.label.as_str()) || OVER.contains(&p.label.as_str()),
                    "{}: {}",
                    case.name,
                    p.label
                ),
                FaceOwner::Snout => assert!(
                    !EYE.contains(&p.label.as_str())
                        && !p.label.starts_with("brow")
                        && p.label != "blush",
                    "{}: {}",
                    case.name,
                    p.label
                ),
                FaceOwner::Head => {}
            }
        }
    });
}

/// The shape a shut eye's line and an open eye's widest shape span across,
/// and their middle.
fn span(p: &Primitive) -> (f64, f64, f64) {
    if let Some((c, r)) = circle(p) {
        return (c.0 - r, c.0 + r, c.1);
    }
    if let Shape::Ellipse { .. } = p.shape {
        let b = bounds(&Primitive {
            stroke: None,
            ..p.clone()
        });
        return (b.left, b.right, (b.top + b.bottom) / 2.0);
    }
    let points = runs(p).concat();
    let left = points.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
    let right = points.iter().map(|q| q.0).fold(f64::NEG_INFINITY, f64::max);
    let top = points.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
    let bottom = points.iter().map(|q| q.1).fold(f64::NEG_INFINITY, f64::max);
    (left, right, (top + bottom) / 2.0)
}

/// A blink changes only the eyes: each eye the mood draws open becomes one
/// flat line of thread through its centre, as wide as the eye is drawn,
/// and eyes the mood draws shut stay as drawn.
#[test]
fn blinking_shuts_only_the_open_eyes() {
    let shut_eyes = AtomicUsize::new(0);
    let kept_closed = AtomicUsize::new(0);
    each_case(|case| {
        let layout = case.layout();
        for detail in DETAILS {
            for mood in MOODS {
                let at = format!("{} {mood:?} at {detail}", case.name);
                let open = layout
                    .face_layer(mood, detail, 0, false)
                    .expect("a face")
                    .primitives;
                let shut = layout
                    .face_layer(mood, detail, 0, true)
                    .expect("a face")
                    .primitives;
                let not_eye = |ps: &[Primitive]| -> Vec<Primitive> {
                    ps.iter()
                        .zip(classes(ps))
                        .filter(|(_, c)| !EYE.contains(&c.as_str()))
                        .map(|(p, _)| p.clone())
                        .collect()
                };
                assert_eq!(
                    not_eye(&open),
                    not_eye(&shut),
                    "{at}: a blink changes only the eyes"
                );
                let closed = open.iter().filter(|p| p.label == "eye-closed").count();
                if closed > 0 {
                    assert_eq!(
                        closed,
                        layout.eyes().len(),
                        "{at}: the mood shuts every eye"
                    );
                    assert_eq!(open, shut, "{at}: shut eyes stay as drawn");
                    kept_closed.fetch_add(closed, Ordering::Relaxed);
                    continue;
                }
                let shut_classes = classes(&shut);
                for (p, c) in shut.iter().zip(&shut_classes) {
                    assert!(
                        !OPEN_EYE.contains(&c.as_str()) && c != "eye-white",
                        "{at}: {} in a blink",
                        p.label
                    );
                }
                let lines: Vec<&Primitive> =
                    shut.iter().filter(|p| p.label == "eye-shut").collect();
                assert_eq!(lines.len(), layout.eyes().len(), "{at}: one line an eye");
                // Each open eye's widest shape: its felt white, its socket or
                // its satin stitching.
                let open_classes = classes(&open);
                let bodies: Vec<(f64, f64, f64)> = open
                    .iter()
                    .zip(&open_classes)
                    .filter(|(p, c)| {
                        matches!(c.as_str(), "eye-white" | "socket" | "eye-stitched")
                            && p.label == **c
                    })
                    .map(|(p, _)| span(p))
                    .collect();
                for line in lines {
                    let points = runs(line).concat();
                    assert_eq!(points.len(), 2, "{at}: a shut eye is one line");
                    assert_eq!(points[0].1, points[1].1, "{at}: a shut eye is flat");
                    let (left, right, y) = span(line);
                    let middle = (left + right) / 2.0;
                    let width = right - left;
                    let body = bodies
                        .iter()
                        .filter(|b| {
                            ((b.0 + b.1) / 2.0 - middle).abs() < 0.2 && (b.2 - y).abs() < 0.2
                        })
                        .map(|b| b.1 - b.0)
                        .fold(f64::NEG_INFINITY, f64::max);
                    assert!(
                        (body - width).abs() <= width * 0.02 + 0.15,
                        "{at}: a line {width} wide across an eye {body} wide"
                    );
                    assert!(
                        layout.eyes().iter().any(|e| (e.centre.1 - y).abs() < 0.2),
                        "{at}: the line runs through an eye's centre"
                    );
                    shut_eyes.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    });
    assert!(shut_eyes.into_inner() > 0);
    assert!(kept_closed.into_inner() > 0);
}

/// The mouth primitives of a face drawing, the philtrum aside.
fn mouth(primitives: &[Primitive]) -> Vec<Primitive> {
    of_classes(primitives, MOUTH)
        .into_iter()
        .filter(|p| p.label != "philtrum")
        .collect()
}

/// How much of the canvas `primitives` cover, in pixels of a 256-pixel
/// image weighted by alpha.
fn covered(primitives: Vec<Primitive>) -> u64 {
    let tree = RenderTree {
        canvas: 200,
        background: None,
        pixel_grid: None,
        primitives,
    };
    let image = rasterize_tree(&tree, 256, &ImageOptions::default()).expect("a raster");
    image.pixels.chunks(4).map(|px| u64::from(px[3])).sum()
}

/// Talking changes only the mouth. Every toy talks, in three openings,
/// each at least as wide as the one before, reaching lower, and covering
/// strictly more of the face, the first more than the mood's own mouth.
#[test]
fn talking_opens_only_the_mouth_step_by_step() {
    each_case(|case| {
        let layout = case.layout();
        assert!(layout.talks(), "{}", case.name);
        assert_eq!(layout.talking_steps(), 3, "{}", case.name);
        for detail in [39, 256] {
            for mood in MOODS {
                let at = format!("{} {mood:?} at {detail}", case.name);
                assert!(layout.face_layer(mood, detail, 4, false).is_none(), "{at}");
                let face = |opening| {
                    layout
                        .face_layer(mood, detail, opening, false)
                        .expect("a face")
                        .primitives
                };
                let rest = face(0);
                let others = |ps: &[Primitive]| -> Vec<Primitive> {
                    ps.iter()
                        .zip(classes(ps))
                        .filter(|(p, c)| !MOUTH.contains(&c.as_str()) || p.label == "philtrum")
                        .map(|(p, _)| p.clone())
                        .collect()
                };
                let mut before = union(mouth(&rest).iter().map(bounds)).expect("a mouth");
                let mut area = if detail == 256 {
                    covered(mouth(&rest))
                } else {
                    0
                };
                for opening in 1..=layout.talking_steps() {
                    let open = face(opening);
                    assert_eq!(
                        others(&open),
                        others(&rest),
                        "{at} {opening}: only the mouth talks"
                    );
                    let b = union(mouth(&open).iter().map(bounds)).expect("a talking mouth");
                    assert!(b.bottom > before.bottom, "{at} {opening}: no deeper");
                    assert!(
                        b.right - b.left >= before.right - before.left - 1e-9,
                        "{at} {opening}: narrower"
                    );
                    if detail == 256 {
                        let now = covered(mouth(&open));
                        assert!(
                            now > area,
                            "{at} {opening}: covers {now}, no more than {area}"
                        );
                        area = now;
                    }
                    before = b;
                }
            }
        }
    });
}

/// The class the drawing labels a piece with.
fn piece_class(role: PieceRole) -> &'static str {
    match role {
        PieceRole::Body => "body piece",
        PieceRole::Head => "head piece",
    }
}

/// Whether two runs of points are the same within half a canvas unit,
/// point by point.
fn same_run(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| (p.0 - q.0).abs() <= 0.5 && (p.1 - q.1).abs() <= 0.5)
}

/// Whether primitive `p` draws the shape `form` and `outline` describe, to
/// half a canvas unit.
fn draws(p: &Primitive, form: &Form, outline: &[(f64, f64)]) -> bool {
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() <= 0.5 && (a.1 - b.1).abs() <= 0.5;
    match form {
        Form::Pompom { centre, radius } | Form::Disc { centre, radius } if circle(p).is_some() => {
            circle(p).is_some_and(|(c, r)| near(c, *centre) && (r - radius).abs() <= 0.5)
        }
        Form::Strand { spine, .. } => {
            let runs = runs(p);
            runs.len() == 1 && same_run(&runs[0], spine)
        }
        Form::Loops { loops, .. } => {
            let runs = runs(p);
            runs.len() == loops.len() && runs.iter().zip(loops).all(|(r, l)| same_run(r, l))
        }
        _ => {
            let runs = runs(p);
            runs.len() == 1 && same_run(&runs[0], outline)
        }
    }
}

/// Whether point `q` lies inside the closed polygon `poly`.
fn inside(q: (f64, f64), poly: &[(f64, f64)]) -> bool {
    let mut odd = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.1 > q.1) != (b.1 > q.1) && q.0 < a.0 + (q.1 - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            odd = !odd;
        }
    }
    odd
}

/// The middle between the outermost edges of the closed polygon `poly` at
/// height `y`.
fn middle_at(poly: &[(f64, f64)], y: f64) -> Option<f64> {
    let crossings = (0..poly.len()).filter_map(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        ((a.1 > y) != (b.1 > y)).then_some(a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0))
    });
    let (lo, hi) = crossings.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
        (lo.min(x), hi.max(x))
    });
    (lo <= hi).then_some((lo + hi) / 2.0)
}

/// How far apart two closed polygons are: 0 where one reaches into the
/// other.
fn gap(a: &[(f64, f64)], b: &[(f64, f64)]) -> f64 {
    if a.iter().any(|&q| inside(q, b)) || b.iter().any(|&q| inside(q, a)) {
        return 0.0;
    }
    let to_segment = |q: (f64, f64), s: (f64, f64), e: (f64, f64)| {
        let (ex, ey) = (e.0 - s.0, e.1 - s.1);
        let den = (ex * ex + ey * ey).max(1e-12);
        let t = (((q.0 - s.0) * ex + (q.1 - s.1) * ey) / den).clamp(0.0, 1.0);
        let (dx, dy) = (q.0 - s.0 - ex * t, q.1 - s.1 - ey * t);
        (dx * dx + dy * dy).sqrt()
    };
    let one_way = |a: &[(f64, f64)], b: &[(f64, f64)]| {
        a.iter()
            .flat_map(|&q| (0..b.len()).map(move |i| (q, i)))
            .map(|(q, i)| to_segment(q, b[i], b[(i + 1) % b.len()]))
            .fold(f64::INFINITY, f64::min)
    };
    one_way(a, b).min(one_way(b, a))
}

/// The point a part's side is judged by: where a knitted tube or a strand
/// is sewn on, a round's centre, the middle of where a tuft's loops start,
/// or the middle of a felt shape's box.
fn anchor(form: &Form, material: Material, outline: &[(f64, f64)]) -> (f64, f64) {
    match form {
        Form::Tube { spine, .. } if !matches!(material, Material::Felt { .. }) => spine[0],
        Form::Strand { spine, .. } => spine[0],
        Form::Round { centre, .. } | Form::Pompom { centre, .. } | Form::Disc { centre, .. } => {
            *centre
        }
        Form::Loops { loops, .. } => {
            let middle = &loops[loops.len() / 2];
            let (a, b) = (middle[0], middle[middle.len() - 1]);
            ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
        }
        _ => {
            let left = outline.iter().map(|q| q.0).fold(f64::INFINITY, f64::min);
            let right = outline
                .iter()
                .map(|q| q.0)
                .fold(f64::NEG_INFINITY, f64::max);
            let top = outline.iter().map(|q| q.1).fold(f64::INFINITY, f64::min);
            let bottom = outline
                .iter()
                .map(|q| q.1)
                .fold(f64::NEG_INFINITY, f64::max);
            ((left + right) / 2.0, (top + bottom) / 2.0)
        }
    }
}

/// A piece or a part as the landmark check reads it: its name, its class,
/// its form, its outline and its joint.
type Thing = (String, &'static str, Form, Vec<(f64, f64)>, usize);

/// Every piece and part is drawn where the layout puts it, to half a
/// canvas unit, and nothing the drawing draws as a part is missing from the
/// layout. Each lies on its side of the axis (of a lopsided toy, of the line
/// the bend makes of the axis), touches what it is sewn to,
/// is drawn over or behind it as the layout says, and in every mood is
/// moved exactly as its joint's chain of poses moves it.
#[test]
fn pieces_and_parts_are_drawn_where_the_layout_puts_them() {
    each_case(|case| {
        let layout = case.layout();
        let detail = 55;
        let neutral = case.tree(Mood::Neutral, detail).primitives;
        // Everything the layout describes.
        let mut things: Vec<Thing> = layout
            .pieces()
            .iter()
            .enumerate()
            .map(|(k, pc)| {
                (
                    piece_class(pc.role).to_owned(),
                    piece_class(pc.role),
                    Form::Cut,
                    layout.drawn_outline(k),
                    pc.joint,
                )
            })
            .collect();
        for p in layout.parts() {
            things.push((
                p.name.clone(),
                p.class,
                p.form.clone(),
                p.outline.clone(),
                p.joint,
            ));
        }
        let classes: BTreeSet<&str> = things.iter().map(|t| t.1).collect();
        // Where each is first drawn.
        let mut first = Vec::new();
        for (name, class, form, outline, _) in &things {
            let at = neutral
                .iter()
                .position(|p| p.label == *class && draws(p, form, outline))
                .unwrap_or_else(|| {
                    panic!(
                        "{}: {name} is not drawn where the layout puts it",
                        case.name
                    )
                });
            first.push(at);
        }
        for p in &neutral {
            if classes.contains(p.label.as_str()) {
                assert!(
                    things
                        .iter()
                        .any(|t| t.1 == p.label && draws(p, &t.2, &t.3)),
                    "{}: a {} the layout lacks",
                    case.name,
                    p.label
                );
            }
        }
        let pieces = layout.pieces().len();
        let drawn: Vec<Vec<(f64, f64)>> = (0..pieces).map(|k| layout.drawn_outline(k)).collect();
        let axis_x = layout.pieces()[0].axis_x;
        for (i, part) in layout.parts().iter().enumerate() {
            let at = format!("{} {}", case.name, part.name);
            let (x, y) = anchor(&part.form, part.material, &part.outline);
            let mut on = part.host;
            while let Host::Part(k) = on {
                on = layout.parts()[k].host;
            }
            let axis = match (layout.bend(), on) {
                (None, _) | (_, Host::Part(_)) => axis_x,
                // What sits on the front in the middle of a lopsided toy sits
                // halfway between its two edges, not where the bend takes the
                // axis.
                (Some(_), Host::Piece(k))
                    if matches!(
                        part.kind,
                        PartKind::Snout(_) | PartKind::Patch(PatchKind::Belly)
                    ) =>
                {
                    middle_at(&drawn[k], y).unwrap_or(axis_x)
                }
                (Some(bend), Host::Piece(k)) => bend.at(k, (axis_x, y)).0,
            };
            // Version 4 cuts its felt a little uneven and turns what stands
            // on a leaning crown, so the middle of a part may lie a little to
            // one side of where it is sewn on.
            let off = if case.version == Version::V4 {
                6.0
            } else {
                0.5
            };
            // A sprout's leaves are a pair about the tip of its stalk, which
            // may lean and curl: each grows to its side of the stalk's
            // direction there.
            if let (PartKind::Crown(CrownKind::SproutLeaf), Host::Part(k)) = (part.kind, part.host)
            {
                let Form::Strand { spine, .. } = &layout.parts()[k].form else {
                    panic!("{at}: a sprout leaf on a stalk");
                };
                let (tip, before) = (spine[spine.len() - 1], spine[spine.len() - 2]);
                let (dx, dy) = (tip.0 - before.0, tip.1 - before.1);
                // Positive where the leaf lies clockwise of the stalk's way
                // on the page: to its right.
                let cross = dx * (y - tip.1) - dy * (x - tip.0);
                let side = if cross > 0.0 { Side::Right } else { Side::Left };
                assert_eq!(side, part.side, "{at}: on the wrong side of its stalk");
            } else {
                match part.side {
                    Side::Right => assert!(x > axis + 0.5, "{at}: not right of the axis"),
                    Side::Left => assert!(x < axis - 0.5, "{at}: not left of the axis"),
                    Side::Centre => {
                        assert!((x - axis).abs() <= off, "{at}: {x} off the axis {axis}");
                    }
                }
            }
            let (host_outline, host_at) = match part.host {
                Host::Piece(k) => (&drawn[k], first[k]),
                Host::Part(k) => (&layout.parts()[k].outline, first[pieces + k]),
            };
            assert!(
                gap(&part.outline, host_outline) <= 0.5,
                "{at}: not touching its host"
            );
            match part.placement {
                Placement::Over => assert!(first[pieces + i] > host_at, "{at}: not over its host"),
                Placement::Behind => {
                    assert!(first[pieces + i] < host_at, "{at}: not behind its host")
                }
            }
        }
        // Each mood moves everything by its joint's chain.
        let fit_ops = ops_of(&neutral[first[0]])[..2].to_vec();
        assert_eq!(
            fit_ops[0],
            TransformOp::Translate {
                tx: (layout.fit().offset.0 * 100.0).round() as i64,
                ty: (layout.fit().offset.1 * 100.0).round() as i64,
            },
            "{}",
            case.name
        );
        for mood in MOODS {
            let tree = case.tree(mood, detail).primitives;
            for ((name, class, _, _, joint), &at) in things.iter().zip(&first) {
                let shape = &neutral[at].shape;
                let drawn = tree
                    .iter()
                    .find(|p| p.label == *class && p.shape == *shape)
                    .unwrap_or_else(|| panic!("{} {mood:?}: {name} is not drawn", case.name));
                let mut want = fit_ops.clone();
                want.extend(joint_ops(&layout, *joint, mood));
                assert_eq!(
                    ops_of(drawn),
                    want.as_slice(),
                    "{} {mood:?}: {name}",
                    case.name
                );
            }
        }
    });
}

/// The posture by name is the joints' poses, and the fit holds the pieces.
#[test]
fn the_posture_names_the_joints_poses() {
    each_case(|case| {
        let layout = case.layout();
        let turn = |name: &str, mood| {
            layout
                .joint_named(name)
                .map_or(0.0, |j| layout.joints()[j].pose(mood).turn)
        };
        for mood in MOODS {
            let p = layout.posture(mood);
            assert_eq!(p.arm, turn("armR", mood), "{}", case.name);
            assert_eq!(p.lower_arm, turn("arm2R", mood), "{}", case.name);
            assert_eq!(p.ear, turn("earR", mood), "{}", case.name);
            assert_eq!(
                p.stalks,
                (turn("stalkR", mood), turn("stalkL", mood)),
                "{}",
                case.name
            );
            assert_eq!(p.tail, turn("tail", mood), "{}", case.name);
            assert_eq!(p.lean, turn("root", mood), "{}", case.name);
            let root = layout.joints()[0].pose(mood);
            assert_eq!(layout.joints()[0].name, "root");
            assert_eq!(p.scale, root.scale, "{}", case.name);
            assert_eq!(p.hop, -root.shift.1, "{}", case.name);
            if layout.plan() == Plan::OnePiece {
                assert_eq!((p.head_turn, p.head_drop), (0.0, 0.0), "{}", case.name);
            }
        }
        let fit = layout.fit();
        // Version 4 moves the size gene by up to half its step either way.
        let half_step = if case.version == Version::V4 {
            0.17 / 14.0
        } else {
            0.0
        };
        assert!(
            fit.size_share > 0.83 - half_step - 1e-9 && fit.size_share < 1.0 + half_step + 1e-9,
            "{}: {}",
            case.name,
            fit.size_share
        );
        assert!(fit.toy_height() > 0.0);
        assert!((fit.detail_px(fit.toy_height()) - 200.0).abs() < 1e-9);
        for k in 0..layout.pieces().len() {
            for (x, y) in layout.drawn_outline(k) {
                let b = fit.pose_box;
                assert!(
                    x >= b.left - 0.5
                        && x <= b.right + 0.5
                        && y >= b.top - 0.5
                        && y <= b.bottom + 0.5
                );
            }
        }
    });
}

/// The plan, the pieces and their profiles.
#[test]
fn the_pieces_follow_the_plan() {
    each_case(|case| {
        let layout = case.layout();
        let pieces = layout.pieces();
        let stacked = layout.plan() == Plan::Stacked;
        assert_eq!(pieces.len(), if stacked { 2 } else { 1 }, "{}", case.name);
        assert_eq!(pieces[0].role, PieceRole::Body);
        assert_eq!(layout.face_piece(), pieces.len() - 1);
        assert!(
            pieces[0].flat_from.is_some(),
            "{}: the body sits",
            case.name
        );
        if stacked {
            assert_eq!(pieces[1].role, PieceRole::Head);
            assert_eq!(pieces[1].rests_on, Some(0));
            assert!(pieces[1].flat_from.is_none());
            assert_eq!(layout.joints()[pieces[1].joint].name, "head");
        }
        for pc in pieces {
            assert_eq!(pc.profile.len(), pc.outline.len() / 2 + 1, "{}", case.name);
            // Halfway along each step of the right side, the outline's
            // half-width is at least that step's own.
            for pair in pc.profile.windows(2) {
                let ((y0, h0), (y1, h1)) = (pair[0], pair[1]);
                if y0 != y1 {
                    let y = (y0 + y1) / 2.0;
                    assert!(
                        pc.half_width_at(y) >= (h0 + h1) / 2.0 - 1e-6,
                        "{} at {y}",
                        case.name
                    );
                }
                assert!(h0 <= pc.half_width + 0.5, "{}", case.name);
            }
            assert!(pc.top < pc.bottom);
            assert_eq!(pc.knit.construction, Construction::FromCrown);
        }
        assert!(layout.ground_y() >= pieces[0].bottom - 0.5, "{}", case.name);
    });
}

/// Every knitted part carries its rows: a piece or a tube keeps all its
/// front columns on its wide rows and halves and quarters them toward a
/// crown or a tip; a flat round grows by six stitches a round; the bands
/// are the rows in another yarn; and the gauge is the yarn weight's.
#[test]
fn knitted_parts_carry_their_rows_and_yarn() {
    let banded = AtomicUsize::new(0);
    each_case(|case| {
        let layout = case.layout();
        let gauge = layout.gauge();
        assert!(
            (gauge.row_height - 6.6 * gauge.yarn_weight).abs() < 6.6 * gauge.yarn_weight * 1e-3,
            "{}",
            case.name
        );
        assert!((gauge.stitch_width - gauge.row_height * 1.15).abs() < 1e-9);
        let knits = layout
            .pieces()
            .iter()
            .map(|pc| (Some(&pc.knit), Material::Knit(pc.knit.yarn)))
            .chain(layout.parts().iter().map(|p| (p.knit.as_ref(), p.material)));
        for (knit, material) in knits {
            let Material::Knit(yarn) = material else {
                assert!(knit.is_none(), "{}", case.name);
                continue;
            };
            let knit = knit.expect("a knitted part has rows");
            assert_eq!(knit.yarn, yarn);
            assert!(knit.rows.len() >= 3, "{}", case.name);
            assert_eq!(knit.rows[0].stitches, 0);
            match knit.construction {
                Construction::FromMiddle => {
                    assert_eq!(knit.front_columns, None);
                    for (r, row) in knit.rows.iter().enumerate() {
                        assert_eq!(row.stitches as usize, 6 * r, "{}", case.name);
                    }
                }
                _ => {
                    let cols = knit.front_columns.expect("columns");
                    assert!(cols >= 2 && cols % 2 == 0, "{}: {cols}", case.name);
                    let allowed = [cols, cols / 2, cols / 4].map(|n| n.max(2));
                    for row in &knit.rows[1..] {
                        assert!(
                            allowed.contains(&row.stitches),
                            "{}: {} of {cols}",
                            case.name,
                            row.stitches
                        );
                    }
                    assert!(
                        knit.rows.iter().any(|r| r.stitches == cols.max(2)),
                        "{}",
                        case.name
                    );
                }
            }
            for band in knit.bands() {
                banded.fetch_add(1, Ordering::Relaxed);
                for row in &knit.rows[band.first_row..=band.last_row] {
                    assert_eq!(row.yarn, band.yarn);
                    assert_ne!(row.yarn, knit.yarn);
                }
            }
            let in_bands: usize = knit
                .bands()
                .iter()
                .map(|b| b.last_row - b.first_row + 1)
                .sum();
            assert_eq!(
                in_bands,
                knit.rows.iter().filter(|r| r.yarn != knit.yarn).count()
            );
        }
    });
    assert!(
        banded.into_inner() > 0,
        "no part has stripes or a colour change"
    );
}

/// Version 2 with bit 0 of byte 16,002 clear lays out exactly the version
/// 1 toy; with it set, the same toy in other colours.
#[test]
fn version_2_lays_out_the_version_1_toy() {
    for case in cases().iter().filter(|c| c.version == Version::V1) {
        let mut genome = case.genome.clone();
        genome[SCHEME_BYTE] &= !1;
        let v1 = Layout::from_genome(&genome, Version::V1);
        let v2 = Layout::from_genome(&genome, Version::V2);
        assert_eq!(v1.pieces(), v2.pieces(), "{}", case.name);
        assert_eq!(v1.parts(), v2.parts(), "{}", case.name);
        assert_eq!(v1.joints(), v2.joints(), "{}", case.name);
        assert_eq!(v1.eyes(), v2.eyes(), "{}", case.name);
        assert_eq!(v1.fit(), v2.fit(), "{}", case.name);
        assert_eq!(
            v1.face_layer(Mood::Happy, 256, 2, true),
            v2.face_layer(Mood::Happy, 256, 2, true),
            "{}",
            case.name
        );
        genome[SCHEME_BYTE] |= 1;
        let tog = Layout::from_genome(&genome, Version::V2);
        assert_eq!(tog.parts().len(), v1.parts().len(), "{}", case.name);
        for (a, b) in tog.parts().iter().zip(v1.parts()) {
            assert_eq!(
                (a.kind, a.side, a.host),
                (b.kind, b.side, b.host),
                "{}",
                case.name
            );
        }
    }
}

/// Only a lopsided toy has a bend. Its pieces are laid out even, each its own
/// mirror image, and the bend moves them but leaves the base where it is.
#[test]
fn the_pieces_of_a_lopsided_toy_are_even_before_the_bend() {
    let mut bent = 0;
    each_case(|case| {
        let layout = case.layout();
        for pc in layout.pieces() {
            let n = pc.outline.len();
            for (i, &(x, y)) in pc.outline.iter().enumerate() {
                let (mx, my) = pc.outline[(n - i) % n];
                assert!(
                    (x + mx - 2.0 * pc.axis_x).abs() < 1e-9 && y == my,
                    "{}",
                    case.name
                );
            }
        }
        let Some(bend) = layout.bend() else {
            return;
        };
        assert_eq!(case.version, Version::V4, "{}", case.name);
        let body = &layout.pieces()[0];
        for dx in [-10.0, 0.0, 10.0] {
            let foot = bend.at(0, (body.axis_x + dx, body.bottom));
            // The drawing rounds the base it lays out to a tenth of a unit.
            assert!(
                (foot.1 - body.bottom).abs() < 0.05,
                "{}: the base moves to {foot:?}",
                case.name
            );
        }
    });
    for case in cases() {
        let layout = case.layout();
        let far = |k: usize| {
            let even = &layout.pieces()[k].outline;
            let drawn = layout.drawn_outline(k);
            even.iter()
                .zip(&drawn)
                .map(|(p, q)| (p.0 - q.0).abs().max((p.1 - q.1).abs()))
                .fold(0.0, f64::max)
        };
        let most = (0..layout.pieces().len()).map(far).fold(0.0, f64::max);
        assert_eq!(most > 0.0, layout.bend().is_some(), "{}", case.name);
        bent += usize::from(most > 5.0);
    }
    assert!(bent >= probes().len() / 2, "{bent} toys clearly lopsided");
}

/// The probes keep drawing what they are kept for.
#[test]
fn the_probes_cover_every_kind() {
    let layouts: Vec<Layout> = probes()
        .into_iter()
        .map(|seed| Layout::from_genome(&avatar_svg::wild::probe_genome(seed), Version::V1))
        .collect();
    let any = |f: &dyn Fn(&Layout) -> bool| layouts.iter().any(f);
    let has = |k: PartKind| any(&|l: &Layout| l.parts().iter().any(|p| p.kind == k));
    for mount in [EyeMount::Stalks, EyeMount::Bumps] {
        assert!(
            any(&|l: &Layout| l.eye_mount() == mount && l.plan() == Plan::Stacked),
            "{mount:?}"
        );
        assert!(
            any(&|l: &Layout| l.eye_mount() == mount && l.plan() == Plan::OnePiece),
            "{mount:?}"
        );
    }
    for snout in [
        SnoutKind::Muzzle,
        SnoutKind::Pig,
        SnoutKind::Beak,
        SnoutKind::Bill,
    ] {
        assert!(has(PartKind::Snout(snout)), "{snout:?}");
    }
    for kind in [
        PartKind::Arm(ArmKind::Four { lower: true }),
        PartKind::Arm(ArmKind::Wing),
        PartKind::Arm(ArmKind::Tentacle),
        PartKind::Leg(LegKind::Tentacle),
        PartKind::Leg(LegKind::Foot),
        PartKind::ToeBean,
        PartKind::Crown(CrownKind::AntlerTine),
        PartKind::Crown(CrownKind::Plate),
        PartKind::Crown(CrownKind::Spine),
        PartKind::Crown(CrownKind::AntennaBall),
        PartKind::Crown(CrownKind::Tuft),
        PartKind::Crown(CrownKind::SproutLeaf),
        PartKind::Crown(CrownKind::Unicorn),
        PartKind::Ear(EarKind::Frill),
        PartKind::Ear(EarKind::Ram),
        PartKind::Ear(EarKind::Gills),
        PartKind::Tail(TailKind::Pompom),
        PartKind::Patch(PatchKind::JointButton),
        PartKind::Patch(PatchKind::Heart),
        PartKind::EyeBall,
        PartKind::EyeBump,
    ] {
        assert!(has(kind), "{kind:?}");
    }
    assert!(any(&|l: &Layout| l.plan() == Plan::Stacked
        && l.parts().iter().any(|p| p.kind
            == PartKind::Ear(EarKind::Tentacles)
            && p.placement == Placement::Behind)));
    assert!(any(&|l: &Layout| l.eyes().len() == 1));
    assert!(any(&|l: &Layout| l.eyes().len() == 3));
}

#[test]
fn a_layout_can_be_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Layout>();
}
