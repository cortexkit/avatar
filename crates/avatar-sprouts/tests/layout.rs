//! The layout against the 2D drawing it describes, over the committed
//! corpus: every genome of `vectors/sprouts/corpus.tsv` at the version its
//! row names, in every mood.
//!
//! The 2D tree is the reference throughout. Its primitives are matched to
//! what the layout gives by their labels and their points on the canvas, so
//! a part the layout lost, reflected or placed twice fails even when the
//! counts agree.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_sprouts::layout::{
    Layout, MoodPose, OrganShape, Point, RootPiece, Shoot, Spline, Tube, Version,
};
use avatar_sprouts::{render_tree, render_tree_v2, GENOME_LEN};
use avatar_svg::{Effect, Mood, Primitive, RenderTree, Segment, Shape, Transform, TransformOp};

const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

/// How far a point the layout gives may lie from where the 2D draws it, in
/// canvas units.
const TOLERANCE: f64 = 0.5;

/// Tree coordinates per canvas unit.
const UNIT: f64 = 100.0;

fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = vectors().join("wild").join(format!("{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(hex.len(), 2 * GENOME_LEN, "{id} genome length");
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
            .unwrap_or_else(|e| panic!("{id} genome hex: {e}"));
    }
    genome
}

/// One corpus row: a genome and the version it is drawn at.
struct Row {
    id: String,
    version: Version,
    genome: Box<[u8; GENOME_LEN]>,
}

impl Row {
    fn name(&self) -> String {
        let version = match self.version {
            Version::V1 => 1,
            Version::V2 => 2,
            Version::V3 => 3,
            Version::V4 => 4,
        };
        format!("{} v{version}", self.id)
    }

    fn tree(&self, mood: Mood) -> RenderTree {
        match self.version {
            Version::V1 => render_tree(&self.genome, mood),
            Version::V2 => render_tree_v2(&self.genome, mood),
            Version::V3 => avatar_sprouts::render_tree_v3(&self.genome, mood),
            Version::V4 => avatar_sprouts::render_tree_v4(&self.genome, mood),
        }
    }

    fn layout(&self) -> Layout {
        Layout::from_genome(&self.genome, self.version)
    }
}

fn corpus() -> Vec<Row> {
    let path = vectors().join("sprouts").join("corpus.tsv");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let rows: Vec<Row> = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [id, _moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            let version = match version {
                "1" => Version::V1,
                "2" => Version::V2,
                "3" => Version::V3,
                "4" => Version::V4,
                other => panic!("corpus version {other}"),
            };
            Row {
                id: id.to_owned(),
                version,
                genome: read_genome(id),
            }
        })
        .collect();
    assert_eq!(
        rows.len(),
        60,
        "twelve rows at each of versions 1, 3 and 4, and 24 at version 2"
    );
    rows
}

/// Runs `check` on each corpus row, each on a thread of its own, and panics
/// if any check panicked.
fn each_row(check: impl Fn(&Row) + Sync) {
    let rows = corpus();
    let check = &check;
    std::thread::scope(|scope| {
        for row in &rows {
            scope.spawn(move || check(row));
        }
    });
}

/// The labels the 2D's face group can begin with: a cheek, an eye, a lid,
/// a brow or a mouth. Every primitive from the first of them on is the face.
const FACE_STARTS: [&str; 11] = [
    "sp-cheek",
    "sp-freckle",
    "sp-sclera",
    "sp-iris",
    "sp-pupil",
    "sp-lid",
    "sp-brow",
    "sp-mouth",
    "sp-teeth",
    "sp-tooth",
    "sp-tongue",
];

/// A 2D tree's primitives sorted by what draws them.
struct Split {
    /// The skin's marks: each is clipped to the body.
    skin: Vec<Primitive>,
    /// What the 2D draws over the body before the face: flowers and fruit
    /// welded in front, and a rosette's crease.
    front: Vec<Primitive>,
    cheeks: Vec<Primitive>,
    /// The face group without the cheeks and without the marks beside the
    /// head.
    face: Vec<Primitive>,
    /// The marks beside the head: the working sweat and the sleepy Zz.
    beside: Vec<Primitive>,
}

fn starts_face(p: &Primitive) -> bool {
    FACE_STARTS.iter().any(|label| p.label.starts_with(label))
}

fn split(tree: &RenderTree, mood: Mood) -> Split {
    let prims = &tree.primitives;
    // The masses (body, stems, roots) end with the last fill of a mass.
    let mut i = prims
        .iter()
        .rposition(|p| p.label.ends_with(" sp-fill"))
        .map_or(0, |i| i + 1);
    let mut skin = Vec::new();
    while i < prims.len() && prims[i].clip.is_some() {
        skin.push(prims[i].clone());
        i += 1;
    }
    let face_start = (i..prims.len())
        .find(|&k| starts_face(&prims[k]))
        .unwrap_or(prims.len());
    let front = prims[i..face_start].to_vec();
    let (mut cheeks, mut face, mut beside) = (Vec::new(), Vec::new(), Vec::new());
    for p in &prims[face_start..] {
        if p.label == "sp-cheek" || p.label == "sp-freckle" {
            cheeks.push(p.clone());
        } else if p.label.starts_with("sp-mark") && mood != Mood::Sad {
            beside.push(p.clone());
        } else {
            face.push(p.clone());
        }
    }
    Split {
        skin,
        front,
        cheeks,
        face,
        beside,
    }
}

/// `p` with its transform, and its masks' transforms, replaced by `ops`.
fn placed_by(p: &Primitive, ops: &[TransformOp]) -> Primitive {
    let mut p = p.clone();
    p.transform = Some(Transform { ops: ops.to_vec() });
    for effect in &mut p.effects {
        if let Effect::Masked { mask } = effect {
            for m in mask.iter_mut() {
                m.transform = Some(Transform { ops: ops.to_vec() });
            }
        }
    }
    p
}

fn ops_of(p: &Primitive) -> Vec<TransformOp> {
    p.transform.as_ref().map_or(Vec::new(), |t| t.ops.clone())
}

/// The operations the 2D places the body with at rest: those of the
/// neutral tree's last primitive, which is part of the face.
fn rest_ops(row: &Row) -> Vec<TransformOp> {
    let tree = row.tree(Mood::Neutral);
    ops_of(tree.primitives.last().expect("a tree draws a face"))
}

/// A point of a primitive's own coordinates, placed on the canvas.
fn mapper(p: &Primitive) -> impl Fn(i64, i64) -> Point {
    let affine = p
        .transform
        .clone()
        .unwrap_or(Transform { ops: Vec::new() })
        .affine();
    let q = |v: i64| v as f64 / (1_u64 << 32) as f64;
    let (a, b, c, d) = (q(affine.a.0), q(affine.b.0), q(affine.c.0), q(affine.d.0));
    let (tx, ty) = (affine.tx as f64, affine.ty as f64);
    move |x: i64, y: i64| {
        let (x, y) = (x as f64, y as f64);
        ((a * x + c * y + tx) / UNIT, (b * x + d * y + ty) / UNIT)
    }
}

/// The points a primitive's path passes through (its segments' ends), or a
/// circle's centre, on the canvas.
fn on_curve(p: &Primitive) -> Vec<Point> {
    let map = mapper(p);
    let mut out = Vec::new();
    let mut push = |segments: &[Segment]| {
        for s in segments {
            match *s {
                Segment::MoveTo { x, y }
                | Segment::LineTo { x, y }
                | Segment::CubicTo { x, y, .. } => out.push(map(x, y)),
            }
        }
    };
    match &p.shape {
        Shape::Path { segments, .. } => push(segments),
        Shape::CompoundPath { subpaths, .. } => {
            for sub in subpaths {
                push(&sub.segments);
            }
        }
        &Shape::Circle { cx, cy, .. } | &Shape::Ellipse { cx, cy, .. } => out.push(map(cx, cy)),
        Shape::Rect { .. } => {}
    }
    out
}

fn distance(a: Point, b: Point) -> f64 {
    ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt()
}

fn near(points: &[Point], q: Point) -> bool {
    points.iter().any(|&p| distance(p, q) <= TOLERANCE)
}

/// The index of the first primitive of `tree` with a label `label` accepts
/// whose path passes within the tolerance of every one of `landmarks`.
fn find_path(
    tree: &RenderTree,
    label: impl Fn(&str) -> bool,
    landmarks: &[Point],
) -> Option<usize> {
    tree.primitives.iter().position(|p| {
        label(&p.label) && {
            let points = on_curve(p);
            landmarks.iter().all(|&q| near(&points, q))
        }
    })
}

/// The index of the first circle of `tree` with a label `label` accepts
/// whose centre and rightmost point lie within the tolerance of where the
/// mood's placement puts the rest disc's.
fn find_circle(
    tree: &RenderTree,
    label: impl Fn(&str) -> bool,
    centre: Point,
    radius: f64,
    place: impl Fn(Point) -> Point,
) -> Option<usize> {
    let (c, edge) = (place(centre), place((centre.0 + radius, centre.1)));
    tree.primitives.iter().position(|p| {
        label(&p.label)
            && match p.shape {
                Shape::Circle { cx, cy, r } => {
                    let map = mapper(p);
                    distance(map(cx, cy), c) <= TOLERANCE
                        && distance(map(cx + r, cy), edge) <= TOLERANCE
                }
                _ => false,
            }
    })
}

/// The spline's control points.
fn spline_points(s: &Spline) -> Vec<Point> {
    s.points.iter().map(|p| p.point).collect()
}

/// Where the 2D's outline of a limb along `tube` passes, at rest: the two
/// corners where it starts, square across its first stretch, then either
/// the point of its rounded tip (a gently bent limb, drawn as one outline)
/// or the four extremes of the disc at its tip (a sharply bent one, drawn
/// as a quadrilateral for each stretch and a disc at each joint).
fn limb_landmarks(tube: &Tube) -> ([Point; 2], Point, [Point; 4]) {
    let (p, q) = (tube.points[0], tube.points[1]);
    let length = distance(p, q).max(1e-9);
    let t = ((q.0 - p.0) / length, (q.1 - p.1) / length);
    let h = tube.widths[0] / 2.0;
    let start = [
        (p.0 + t.1 * h, p.1 - t.0 * h),
        (p.0 - t.1 * h, p.1 + t.0 * h),
    ];
    let n = tube.points.len();
    let (a, b) = (tube.points[n - 2], tube.points[n - 1]);
    let length = distance(a, b).max(1e-9);
    let h = tube.widths[n - 1] / 2.0;
    let cap = (
        b.0 + (b.0 - a.0) / length * h,
        b.1 + (b.1 - a.1) / length * h,
    );
    let disc = [
        (b.0 + h, b.1),
        (b.0, b.1 + h),
        (b.0 - h, b.1),
        (b.0, b.1 - h),
    ];
    (start, cap, disc)
}

/// The index of the first primitive with a label `label` accepts that draws
/// the limb along the rest `tube` where the mood's placement puts it.
fn find_limb(
    tree: &RenderTree,
    label: impl Fn(&str) -> bool,
    tube: &Tube,
    place: impl Fn(Point) -> Point,
) -> Option<usize> {
    let (start, cap, disc) = limb_landmarks(tube);
    let (start, cap) = (start.map(&place), place(cap));
    let disc = disc.map(&place);
    tree.primitives.iter().position(|p| {
        label(&p.label) && {
            let points = on_curve(p);
            start.iter().all(|&q| near(&points, q))
                && (near(&points, cap) || disc.iter().all(|&q| near(&points, q)))
        }
    })
}

/// Every primitive of `tree` with a label `label` accepts.
fn count(tree: &RenderTree, label: impl Fn(&str) -> bool) -> usize {
    tree.primitives.iter().filter(|p| label(&p.label)).count()
}

/// The ops the 2D places the body with in `mood`: those of its face.
fn mood_ops(row: &Row, mood: Mood) -> Vec<TransformOp> {
    let tree = row.tree(mood);
    ops_of(tree.primitives.last().expect("a tree draws a face"))
}

/// At opening 0 with the eyes open, the face layer is the 2D's face group
/// without the cheeks and the marks beside the head; the front marks are
/// the 2D's cheeks, after a rosette's crease, which is compared in the
/// neutral mood only; the skin marks are the 2D's skin. Each is placed at
/// rest. Together they hold every face, cheek, front-mark and skin
/// primitive the 2D draws but the marks beside the head, each once.
#[test]
fn the_three_drawings_partition_the_2d_face_cheeks_front_marks_and_skin() {
    each_row(|row| {
        let name = row.name();
        let layout = row.layout();
        let rest = rest_ops(row);
        let at_rest = |ps: &[Primitive]| -> Vec<Primitive> {
            ps.iter().map(|p| placed_by(p, &rest)).collect()
        };
        let skin = layout.skin_marks().primitives;
        for mood in MOODS {
            let tree = row.tree(mood);
            let s = split(&tree, mood);
            let face = layout.face_layer(mood, 0, false).expect("opening 0");
            assert_eq!(face.primitives, at_rest(&s.face), "{name} {mood:?}: face");
            assert!(!face.primitives.is_empty(), "{name} {mood:?}: no face");
            assert_eq!(skin, at_rest(&s.skin), "{name} {mood:?}: skin");
            let front = layout.front_marks(mood).primitives;
            assert!(front.len() >= s.cheeks.len(), "{name} {mood:?}: cheeks");
            let (crease, cheeks) = front.split_at(front.len() - s.cheeks.len());
            assert_eq!(cheeks, &at_rest(&s.cheeks)[..], "{name} {mood:?}: cheeks");
            let drawn: Vec<Primitive> = s
                .front
                .iter()
                .filter(|p| p.label == "sp-lobe-crease")
                .cloned()
                .collect();
            assert!(
                crease.iter().all(|p| p.label == "sp-lobe-crease"),
                "{name} {mood:?}: the front marks hold only the crease and the cheeks"
            );
            assert_eq!(crease.len(), drawn.len(), "{name} {mood:?}: creases");
            if mood == Mood::Neutral {
                assert_eq!(crease, &at_rest(&drawn)[..], "{name}: crease");
            }
            // Everything else drawn over the body is a flower or a fruit.
            for p in &s.front {
                assert!(
                    p.label == "sp-lobe-crease"
                        || [
                            "sp-petal",
                            "sp-sepal",
                            "sp-flower-centre",
                            "sp-fruit",
                            "sp-shine"
                        ]
                        .iter()
                        .any(|l| p.label.starts_with(l)),
                    "{name} {mood:?}: {} drawn over the body",
                    p.label
                );
            }
            // The marks beside the head: the sweat while working, the
            // letters of sleep.
            let beside: Vec<&str> = s.beside.iter().map(|p| p.label.as_str()).collect();
            match mood {
                Mood::Working => assert_eq!(beside, ["sp-mark"], "{name}: sweat"),
                Mood::Sleepy => assert_eq!(
                    beside,
                    ["sp-mark-halo", "sp-mark", "sp-mark-halo", "sp-mark"],
                    "{name}: sleep"
                ),
                _ => assert!(beside.is_empty(), "{name} {mood:?}: {beside:?}"),
            }
            if mood == Mood::Sad {
                assert_eq!(
                    count(&face, |l| l == "sp-mark"),
                    1,
                    "{name}: the tear is on the face"
                );
            }
        }
    });
}

/// A mood draws the rest drawing moved by the layout's pose: squashed and
/// tipped about the pivot, shifted and raised. The 2D writes its turn in
/// steps of 1/65,536 of a full turn, which moves a point a hundredth of a
/// unit at most on this canvas, hence the allowance.
#[test]
fn each_mood_places_the_rest_drawing_where_the_2d_draws_it() {
    each_row(|row| {
        let name = row.name();
        let layout = row.layout();
        let rest = Primitive {
            transform: Some(Transform { ops: rest_ops(row) }),
            ..row.tree(Mood::Neutral).primitives[0].clone()
        };
        let at_rest = mapper(&rest);
        for mood in MOODS {
            let placed = Primitive {
                transform: Some(Transform {
                    ops: mood_ops(row, mood),
                }),
                ..rest.clone()
            };
            let drawn = mapper(&placed);
            let pose = layout.pose(mood);
            for (x, y) in [(0, 0), (2_000, -3_000), (-4_500, -9_000), (3_000, 1_000)] {
                let want = drawn(x, y);
                let got = pose.place(at_rest(x, y));
                assert!(
                    distance(want, got) <= 0.05,
                    "{name} {mood:?}: ({x}, {y}) drawn at {want:?}, placed at {got:?}"
                );
            }
        }
    });
}

/// The labels of what draws an eye: its white, iris, pupil and shine, its
/// lids and their lines, and the line of a blink.
fn is_eye(p: &Primitive) -> bool {
    [
        "sp-sclera",
        "sp-iris",
        "sp-pupil",
        "sp-shine",
        "sp-lid",
        "sp-blink",
    ]
    .iter()
    .any(|l| p.label.starts_with(l))
}

/// A blink changes only the eyes the mood draws open, each becoming one
/// flat line through its centre as wide as the eye; eyes the mood draws
/// shut stay as drawn.
#[test]
fn a_blink_shuts_the_open_eyes_and_changes_nothing_else() {
    each_row(|row| {
        let name = row.name();
        let layout = row.layout();
        for mood in MOODS {
            let open = layout.face_layer(mood, 0, false).expect("opening 0");
            let shut = layout.face_layer(mood, 0, true).expect("opening 0");
            let rest_of = |t: &RenderTree| -> Vec<Primitive> {
                t.primitives
                    .iter()
                    .filter(|p| !is_eye(p))
                    .cloned()
                    .collect()
            };
            assert_eq!(rest_of(&open), rest_of(&shut), "{name} {mood:?}");
            let eyes = layout.eyes(mood);
            assert!(!eyes.is_empty(), "{name}: no eyes");
            if eyes.iter().all(|e| !e.open) {
                assert_eq!(open, shut, "{name} {mood:?}: shut eyes stay as drawn");
                continue;
            }
            assert!(
                eyes.iter().all(|e| e.open),
                "{name} {mood:?}: some eyes shut"
            );
            assert!(open.primitives.iter().any(is_eye), "{name} {mood:?}");
            let lines: Vec<&Primitive> = shut.primitives.iter().filter(|p| is_eye(p)).collect();
            assert_eq!(lines.len(), eyes.len(), "{name} {mood:?}: a line an eye");
            for (line, eye) in lines.iter().zip(&eyes) {
                assert_eq!(line.label, "sp-blink", "{name} {mood:?}");
                assert!(line.paint == avatar_svg::Paint::None, "{name} {mood:?}");
                let ends = on_curve(line);
                assert_eq!(ends.len(), 2, "{name} {mood:?}: one straight line");
                let (left, right) = (ends[0], ends[1]);
                for (end, x) in [
                    (left, eye.centre.0 - eye.half_width),
                    (right, eye.centre.0 + eye.half_width),
                ] {
                    assert!(
                        (end.1 - eye.centre.1).abs() <= 0.08 && (end.0 - x).abs() <= 0.08,
                        "{name} {mood:?}: blink line {end:?} for an eye at {:?}",
                        eye.centre
                    );
                }
            }
        }
    });
}

/// What draws the mouth: its line, its inside, its teeth and its tongue.
fn is_mouth(p: &Primitive) -> bool {
    ["sp-mouth", "sp-teeth", "sp-tooth", "sp-tongue"]
        .iter()
        .any(|l| p.label.starts_with(l))
}

/// How much ink the mouth puts on the canvas: the summed coverage of its
/// primitives alone, drawn at twice the canvas's size, in pixels.
fn mouth_ink(tree: &RenderTree) -> f64 {
    let mouth = RenderTree {
        primitives: tree
            .primitives
            .iter()
            .filter(|p| is_mouth(p))
            .cloned()
            .collect(),
        ..tree.clone()
    };
    let image = rasterize_tree(&mouth, 480, &ImageOptions::default()).expect("raster");
    image
        .pixels
        .chunks(4)
        .map(|px| f64::from(px[3]) / 255.0)
        .sum()
}

/// The corpus creatures whose mouth cannot open for talking, by row: a
/// pumpkin whose face fills its body down to the bottom, up to version 3,
/// and a grown sprout whose deep happy mouth leaves no room below it.
const MUTE: [&str; 5] = [
    "wild-port-0009 v4",
    "wild-port-0077 v1",
    "wild-port-0077 v2",
    "wild-port-0077 v3",
    "wild-port-0077-flip v2",
];

/// Each talking opening changes only the mouth, and inks more of the face
/// than the one before, from the mood's own mouth on; a creature whose
/// mouth cannot open draws no openings and is listed in [`MUTE`].
#[test]
fn each_talking_opening_opens_the_mouth_further() {
    let mute = std::sync::Mutex::new(Vec::new());
    each_row(|row| {
        let name = row.name();
        let layout = row.layout();
        let steps = layout.talking_steps();
        assert_eq!(steps, if layout.talks() { 3 } else { 0 }, "{name}");
        if !layout.talks() {
            mute.lock().expect("lock").push(name.clone());
        }
        for mood in MOODS {
            assert!(
                layout.face_layer(mood, steps + 1, false).is_none(),
                "{name}"
            );
            let rest = layout.face_layer(mood, 0, false).expect("opening 0");
            let others = |t: &RenderTree| -> Vec<Primitive> {
                t.primitives
                    .iter()
                    .filter(|p| !is_mouth(p))
                    .cloned()
                    .collect()
            };
            let mut ink = mouth_ink(&rest);
            assert!(ink > 0.0, "{name} {mood:?}: no mouth");
            for opening in 1..=steps {
                let talking = layout.face_layer(mood, opening, false).expect("opening");
                assert_eq!(others(&talking), others(&rest), "{name} {mood:?} {opening}");
                let more = mouth_ink(&talking);
                assert!(
                    more > ink,
                    "{name} {mood:?}: opening {opening} inks {more:.1} px, the one before {ink:.1}"
                );
                ink = more;
                // A blink while talking shuts the eyes and keeps the mouth.
                let both = layout.face_layer(mood, opening, true).expect("opening");
                let mouth_of = |t: &RenderTree| -> Vec<Primitive> {
                    t.primitives
                        .iter()
                        .filter(|p| is_mouth(p))
                        .cloned()
                        .collect()
                };
                assert_eq!(mouth_of(&both), mouth_of(&talking), "{name} {mood:?}");
            }
        }
    });
    let mut mute = mute.into_inner().expect("lock");
    mute.sort();
    assert_eq!(mute, MUTE, "the corpus creatures whose mouth cannot open");
}

/// The 2D's label for the stems of `shoot`.
fn stem_label(shoot: &Shoot) -> String {
    let side = match (shoot.paired, shoot.side) {
        (false, _) => "",
        (true, avatar_sprouts::layout::Side::Right) => "-r",
        (true, _) => "-l",
    };
    format!("sp-stem sp-shoot-{}{side} sp-fill", shoot.place)
}

/// Where the 2D draws two bands of the tree: the index of the body's
/// outline and of the last mass's fill.
struct Bands {
    body_line: usize,
    masses_end: usize,
}

fn bands(tree: &RenderTree) -> Bands {
    let at = |label: &str| {
        tree.primitives
            .iter()
            .position(|p| p.label == label)
            .unwrap_or_else(|| panic!("no {label}"))
    };
    Bands {
        body_line: at("sp-body sp-line"),
        masses_end: tree
            .primitives
            .iter()
            .rposition(|p| p.label.ends_with(" sp-fill"))
            .expect("masses"),
    }
}

/// Checks every organ of `shoot` against the 2D `tree`, which draws the
/// mood whose placement is `pose`, and counts how many primitives of each
/// label the shoot's organs draw. `grown` is whether the creature is one
/// whose organs have shapes and places of their own.
fn check_organs(
    tree: &RenderTree,
    shoot: &Shoot,
    pose: &MoodPose,
    grown: bool,
    what: &str,
    counts: &mut std::collections::BTreeMap<&'static str, usize>,
) {
    let place = |p: Point| pose.place(p);
    let placed = |pts: &[Point]| -> Vec<Point> { pts.iter().map(|&p| place(p)).collect() };
    let b = bands(tree);
    for (i, organ) in shoot.organs.iter().enumerate() {
        let what = format!("{what} organ {i} {:?}", organ.kind);
        if let Some(a) = organ.axis {
            let host = &shoot.axes[a].tube.points;
            if grown && organ.node > 0 {
                // A grown plant's organ may leave its stem a little before
                // the node.
                let (p, q) = (host[organ.node - 1], host[organ.node]);
                let detour = distance(p, organ.base) + distance(organ.base, q);
                assert!(
                    detour - distance(p, q) < 1e-6,
                    "{what}: grows on its host's stretch"
                );
            } else {
                assert_eq!(
                    organ.base, host[organ.node],
                    "{what}: grows on its host's node"
                );
            }
        }
        let path = |label: &str, pts: &[Point]| -> usize {
            find_path(tree, |l| l == label, &placed(pts))
                .unwrap_or_else(|| panic!("{what}: no {label} through {pts:?}"))
        };
        let disc = |label: &str, centre: Point, radius: f64| -> usize {
            find_circle(tree, |l| l == label, centre, radius, place)
                .unwrap_or_else(|| panic!("{what}: no {label} disc at {centre:?}"))
        };
        let mut drawn = Vec::new();
        let mut add = |label: &'static str, n: usize| *counts.entry(label).or_default() += n;
        match &organ.shape {
            OrganShape::Blade(blade) => {
                drawn.push(path("sp-blade", &spline_points(&blade.outline)));
                if let Some(stalk) = blade.stalk {
                    drawn.push(path("sp-leaf-stalk", &stalk));
                    add("sp-leaf-stalk", 1);
                }
                if let Some(pale) = blade.pale {
                    drawn.push(path("sp-blade-pale", &[pale.base, pale.tip()]));
                }
                add("sp-blade", 1);
            }
            OrganShape::Leaflets(leaf) => {
                for l in &leaf.leaflets {
                    drawn.push(path("sp-blade", &[l.lens.base, l.lens.tip()]));
                }
                drawn.push(path("sp-leaf-stalk", &leaf.stalk.points));
                add("sp-blade", 1);
                add("sp-leaf-stalk", 1);
            }
            OrganShape::Fan(fan) => {
                drawn.push(path("sp-blade", &spline_points(&fan.outline)));
                add("sp-blade", 1);
            }
            OrganShape::Needles(needles) => {
                for n in &needles.needles {
                    drawn.push(path("sp-needle", n));
                }
                add("sp-needle", 1);
            }
            OrganShape::Crozier(crozier) => {
                for run in &crozier.runs {
                    drawn.push(path("sp-blade", &run.points));
                }
                add("sp-blade", crozier.runs.len());
            }
            OrganShape::Flower(flower) => {
                if let Some(bud) = &flower.bud {
                    assert!(flower.openness < 0.2, "{what}: a bud is shut");
                    drawn.push(path("sp-petal", &[bud.bud.base, bud.bud.tip()]));
                    for sepal in &bud.sepals {
                        drawn.push(path("sp-sepal", &[sepal.base, sepal.tip()]));
                    }
                    add("sp-sepal", 2);
                } else {
                    assert!(flower.openness >= 0.2, "{what}: a bloom is open");
                }
                for head in &flower.heads {
                    for petal in &head.petals {
                        drawn.push(path("sp-petal", &[petal.base, petal.tip()]));
                    }
                    if let Some(d) = head.disc {
                        drawn.push(disc("sp-flower-centre", d.centre, d.radius));
                        add("sp-flower-centre", 1);
                    }
                }
                if let Some(bell) = &flower.bell {
                    drawn.push(path("sp-petal", &spline_points(bell)));
                }
                if let Some(rose) = &flower.rose {
                    drawn.push(match &flower.rim {
                        Some(rim) => path("sp-petal", &spline_points(rim)),
                        None => disc("sp-petal", rose.ball.centre, rose.ball.radius),
                    });
                    assert_eq!(flower.rim.is_some(), grown, "{what}: a rose's own rim");
                    drawn.push(path("sp-petal-line", &spline_points(&rose.swirl)));
                }
            }
            OrganShape::Fruit(fruit) => {
                let rims = if grown { fruit.berries.len() } else { 0 };
                assert_eq!(fruit.rims.len(), rims, "{what}: a rim for each berry");
                for (k, berry) in fruit.berries.iter().enumerate() {
                    drawn.push(match fruit.rims.get(k) {
                        Some(rim) => path("sp-fruit-skin", &spline_points(rim)),
                        None => disc("sp-fruit-skin", berry.ball.centre, berry.ball.radius),
                    });
                    drawn.push(path("sp-fruit-stalk", &berry.stalk));
                    add("sp-fruit-skin", 1);
                }
                if let Some(outline) = &fruit.outline {
                    drawn.push(path("sp-fruit-skin", &spline_points(outline)));
                    add("sp-fruit-skin", 1);
                }
            }
            OrganShape::Thorn(thorn) => {
                drawn.push(path("sp-thorn", &thorn.outline));
                add("sp-thorn", 1);
            }
            OrganShape::Tendril(line) => {
                drawn.push(path("sp-tendril", &line.points));
                add("sp-tendril", 1);
            }
            other => panic!("{what}: an organ shape the test does not know: {other:?}"),
        }
        // Each is drawn where its draw order says.
        for index in drawn {
            let ok = match organ.order {
                avatar_sprouts::layout::DrawOrder::BehindStems
                | avatar_sprouts::layout::DrawOrder::BehindBody => index < b.body_line,
                avatar_sprouts::layout::DrawOrder::OverBody => index > b.masses_end,
            };
            assert!(ok, "{what}: drawn at {index}, {:?}", organ.order);
        }
    }
}

/// Every part the layout gives (the body, its welded discs, curls and
/// lobes, each shoot's stems with their welded flag and each organ with its
/// host, the roots with their support spans, and each coat element's root
/// and tip) is where the 2D draws it in every mood, within half a canvas
/// unit, and the 2D draws no organ, root or coat element the layout lacks.
#[test]
fn every_part_is_where_the_2d_draws_it() {
    each_row(|row| {
        let name = row.name();
        let layout = row.layout();
        let body = layout.drawn_body();
        assert_eq!(
            body.lobes,
            layout.lobes(Mood::Neutral),
            "{name}: lobes at rest"
        );
        for mood in MOODS {
            let what = format!("{name} {mood:?}");
            let tree = row.tree(mood);
            let pose = layout.pose(mood);
            let place = |p: Point| pose.place(p);
            let placed = |pts: &[Point]| -> Vec<Point> { pts.iter().map(|&p| place(p)).collect() };
            let b = bands(&tree);
            // The body and what is welded to it.
            find_path(
                &tree,
                |l| l == "sp-body sp-fill",
                &placed(&spline_points(&body.outline)),
            )
            .unwrap_or_else(|| panic!("{what}: body outline"));
            for d in &body.discs {
                let (c, r) = (d.centre, d.radius);
                let extremes = [
                    (c.0 + r, c.1),
                    (c.0, c.1 + r),
                    (c.0 - r, c.1),
                    (c.0, c.1 - r),
                ];
                find_path(&tree, |l| l == "sp-body-lump sp-fill", &placed(&extremes))
                    .unwrap_or_else(|| panic!("{what}: welded disc at {c:?}"));
            }
            for curl in &body.curls {
                find_limb(&tree, |l| l == "sp-body-curl sp-fill", &curl.tube, place)
                    .unwrap_or_else(|| panic!("{what}: body curl"));
            }
            if let Some(lobes) = layout.lobes(mood) {
                for lobe in &lobes.lobes {
                    find_path(
                        &tree,
                        |l| l == "sp-lobe sp-fill",
                        &placed(&[lobe.base, lobe.tip()]),
                    )
                    .unwrap_or_else(|| panic!("{what}: lobe at {:?}", lobe.base));
                }
                for crease in &lobes.creases {
                    find_path(&tree, |l| l == "sp-lobe-crease", &placed(crease))
                        .unwrap_or_else(|| panic!("{what}: crease"));
                }
            }
            // The shoots.
            let mut counts = std::collections::BTreeMap::new();
            for (k, shoot) in layout.shoots(mood).iter().enumerate() {
                let what = format!("{what} shoot {k} {} {:?}", shoot.place, shoot.side);
                assert!(!shoot.axes.is_empty(), "{what}: no stem");
                let label = stem_label(shoot);
                for (a, axis) in shoot.axes.iter().enumerate() {
                    assert_eq!(axis.welded, shoot.welded && axis.parent.is_none(), "{what}");
                    let index = find_limb(&tree, |l| l == label, &axis.tube, place)
                        .unwrap_or_else(|| panic!("{what}: axis {a} as {label}"));
                    assert_eq!(
                        index > b.body_line,
                        axis.welded,
                        "{what}: axis {a} drawn at {index}, the body's outline at {}",
                        b.body_line
                    );
                }
                let grown = row.version == Version::V4;
                check_organs(&tree, shoot, &pose, grown, &what, &mut counts);
                for &h in &shoot.held {
                    let organ = &shoot.organs[h];
                    let own = shoot.axes.iter().position(|a| a.parent.is_none());
                    assert_eq!(organ.axis, own, "{what}: held organ {h}");
                    let tip = *shoot.axes[own.expect("own axis")]
                        .tube
                        .points
                        .last()
                        .expect("tip");
                    if grown {
                        // Worked out as a place along the last stretch.
                        let off = distance(organ.base, tip);
                        assert!(off < 1e-6, "{what}: held organ {h}: {off} off");
                    } else {
                        assert_eq!(organ.base, tip, "{what}: held organ {h}");
                    }
                }
            }
            for (label, n) in counts {
                assert_eq!(count(&tree, |l| l == label), n, "{what}: {label}");
            }
            // The roots, where the mood draws them.
            let roots = layout.roots(mood);
            let is_root = |l: &str| l.starts_with("sp-root ") && l.ends_with(" sp-fill");
            assert_eq!(count(&tree, is_root), roots.len(), "{what}: roots");
            for (k, root) in roots.iter().enumerate() {
                let what = format!("{what} root {k}");
                let same = |p: Point| p;
                let index = find_limb(&tree, is_root, &root.leg, same)
                    .unwrap_or_else(|| panic!("{what}: leg"));
                let (c, r) = (root.support.floor.centre, root.support.floor.radius);
                let extremes = [
                    (c.0 + r, c.1),
                    (c.0, c.1 + r),
                    (c.0 - r, c.1),
                    (c.0, c.1 - r),
                ];
                let points = on_curve(&tree.primitives[index]);
                for q in extremes {
                    assert!(near(&points, q), "{what}: floor disc at {c:?}");
                }
                assert_eq!(root.ankle, c, "{what}: the floor disc is at the ankle");
                for piece in &root.support.beyond {
                    match piece {
                        RootPiece::Tube(tube) => {
                            let (start, cap, disc) = limb_landmarks(tube);
                            assert!(
                                start.iter().all(|&q| near(&points, q))
                                    && (near(&points, cap)
                                        || disc.iter().all(|&q| near(&points, q))),
                                "{what}: support span past the floor disc"
                            );
                        }
                        RootPiece::Disc(d) => {
                            let (c, r) = (d.centre, d.radius);
                            for q in [
                                (c.0 + r, c.1),
                                (c.0, c.1 + r),
                                (c.0 - r, c.1),
                                (c.0, c.1 - r),
                            ] {
                                assert!(near(&points, q), "{what}: nub at {c:?}");
                            }
                        }
                    }
                }
                // The support span stands on the ground.
                assert!(
                    (c.1 + r - layout.ground_y()).abs() <= TOLERANCE,
                    "{what}: floor disc {c:?} r {r} off the ground"
                );
            }
            // The coat, each element's root and tip.
            match layout.coat(mood) {
                None => assert_eq!(count(&tree, |l| l.starts_with("sp-coat")), 0, "{what}"),
                Some(coat) => {
                    let label = format!("sp-coat sp-{}", coat.kind);
                    let index = tree
                        .primitives
                        .iter()
                        .position(|p| p.label == label)
                        .unwrap_or_else(|| panic!("{what}: no {label}"));
                    let p = &tree.primitives[index];
                    assert!(index < b.body_line, "{what}: the coat is behind the stems");
                    let points = on_curve(p);
                    let mut elements = 0;
                    for site in &coat.sites {
                        for e in &site.elements {
                            elements += 1;
                            let mut landmarks = vec![e.tip];
                            if e.half_width > 0.0 {
                                let t = (-e.direction.1, e.direction.0);
                                let w = e.half_width;
                                landmarks.push((e.root.0 - t.0 * w, e.root.1 - t.1 * w));
                                landmarks.push((e.root.0 + t.0 * w, e.root.1 + t.1 * w));
                                let along = (e.tip.0 - e.root.0, e.tip.1 - e.root.1);
                                let length = distance(e.root, e.tip);
                                assert!(
                                    (along.0 / length - e.direction.0).abs() < 1e-9
                                        && (along.1 / length - e.direction.1).abs() < 1e-9,
                                    "{what}: element direction"
                                );
                            } else {
                                landmarks.push(e.root);
                                let along = (e.tip.0 - site.point.0, e.tip.1 - site.point.1);
                                let length = distance(site.point, e.tip);
                                assert!(
                                    (along.0 / length - e.direction.0).abs() < 1e-9
                                        && (along.1 / length - e.direction.1).abs() < 1e-9,
                                    "{what}: element direction"
                                );
                            }
                            for q in landmarks {
                                assert!(near(&points, place(q)), "{what}: coat element at {q:?}");
                            }
                        }
                    }
                    let subpaths = match &p.shape {
                        Shape::CompoundPath { subpaths, .. } => subpaths.len(),
                        _ => 1,
                    };
                    assert_eq!(subpaths, elements, "{what}: coat elements");
                }
            }
        }
    });
}

/// On a version 2 genome drawn in the TOG colours with a blush, the front
/// marks carry the see-through cheeks in the 2D's colour and opacity, Happy
/// included, and the three drawings put together draw what the 2D draws.
#[test]
fn translucent_tog_cheeks_keep_their_colour_and_opacity() {
    let rows: Vec<Row> = corpus()
        .into_iter()
        .filter(|row| row.version == Version::V2 && row.genome[16_002] & 1 == 1)
        .collect();
    let mut blushing = 0;
    for row in &rows {
        let name = row.name();
        let layout = row.layout();
        assert_eq!(layout.scheme(), avatar_svg::wild::Scheme::Tog, "{name}");
        let rest = rest_ops(row);
        let colours = layout.colours();
        let mut seen = false;
        for mood in [Mood::Neutral, Mood::Happy] {
            let front = layout.front_marks(mood);
            let cheeks: Vec<&Primitive> = front
                .primitives
                .iter()
                .filter(|p| p.label == "sp-cheek")
                .collect();
            if cheeks.is_empty() {
                continue;
            }
            seen = true;
            let k = if mood == Mood::Happy { 1.2 } else { 1.0 };
            let alpha = (colours.blush_opacity * k).min(1.0);
            let written = (alpha * 100.0 + 0.5).floor() / 100.0;
            assert!(alpha < 1.0, "{name} {mood:?}: the TOG blush is see-through");
            for p in &cheeks {
                assert_eq!(
                    p.paint,
                    avatar_svg::Paint::Solid {
                        color: colours.blush
                    },
                    "{name} {mood:?}"
                );
                let opacity = p.opacity.expect("a see-through cheek").0 as f64
                    / avatar_svg::Q32::ONE.0 as f64;
                assert!(
                    (opacity - written).abs() < 1e-6,
                    "{name} {mood:?}: {opacity}"
                );
            }
            // The drawings put together, against the 2D's own primitives.
            let s = split(&row.tree(mood), mood);
            let mut drawn: Vec<Primitive> = layout.skin_marks().primitives;
            drawn.extend(front.primitives.clone());
            drawn.extend(layout.face_layer(mood, 0, false).expect("face").primitives);
            let crease: Vec<Primitive> = front
                .primitives
                .iter()
                .filter(|p| p.label == "sp-lobe-crease")
                .cloned()
                .collect();
            let mut reference: Vec<Primitive> =
                s.skin.iter().map(|p| placed_by(p, &rest)).collect();
            reference.extend(crease);
            reference.extend(s.cheeks.iter().map(|p| placed_by(p, &rest)));
            reference.extend(s.face.iter().map(|p| placed_by(p, &rest)));
            let image = |primitives: Vec<Primitive>| {
                let tree = RenderTree {
                    canvas: 240,
                    background: None,
                    pixel_grid: None,
                    primitives,
                };
                rasterize_tree(&tree, 480, &ImageOptions::default()).expect("raster")
            };
            assert!(image(drawn) == image(reference), "{name} {mood:?}: pixels");
        }
        if seen {
            blushing += 1;
        }
    }
    assert!(blushing > 0, "the corpus has a TOG genome with a blush");
}

/// Random genomes of version 4: as they are, even, and as lopsided as a
/// genome can make a sprout.
fn grown_layouts(strength: Option<u8>) -> impl Iterator<Item = (u64, Layout)> {
    (0..60).map(move |seed| {
        let mut genome = Box::new(avatar_svg::wild::probe_genome(seed));
        if let Some(byte) = strength {
            // The two bytes that say how lopsided a sprout is.
            genome[2048] = byte;
            genome[2051] = byte;
        }
        (seed, Layout::from_genome(&genome, Version::V4))
    })
}

/// The body a lopsided creature is bent from is its own mirror image, and
/// the bend takes its outline onto the one the 2D draws. Its foot stays at
/// its height.
#[test]
fn the_bend_takes_the_even_body_to_the_drawn_one() {
    for (seed, layout) in grown_layouts(Some(255)) {
        let bend = layout.bend().expect("a lopsided sprout has a bend");
        let (even, drawn) = (layout.body(), layout.drawn_body());
        let axis = layout.axis_x();
        let mirrored = |p: Point| (2.0 * axis - p.0, p.1);
        let points = spline_points(&even.outline);
        for &p in &points {
            assert!(near(&points, mirrored(p)), "seed {seed}: {p:?} on one side");
        }
        let outline = spline_points(&drawn.outline);
        assert_eq!(points.len(), outline.len(), "seed {seed}");
        for (&p, &q) in points.iter().zip(&outline) {
            assert!(distance(bend.at(p), q) < 1e-9, "seed {seed}: {p:?}");
        }
        for d in &even.discs {
            let twin = mirrored(d.centre);
            assert!(
                even.discs
                    .iter()
                    .any(|e| distance(e.centre, twin) < 1e-6 && (e.radius - d.radius).abs() < 1e-6),
                "seed {seed}: a lump without its twin"
            );
        }
        assert_eq!(even.discs.len(), drawn.discs.len(), "seed {seed}");
        assert_eq!(even.curls.len(), drawn.curls.len(), "seed {seed}");
        let foot = (axis, even.bottom);
        assert!((bend.at(foot).1 - foot.1).abs() < 1e-9, "seed {seed}: foot");
    }
}

/// A sprout at strength 0 is not bent: the body is the one the 2D draws, and
/// its face stands on the axis.
#[test]
fn an_even_grown_sprout_has_no_bend() {
    for (seed, layout) in grown_layouts(Some(0)) {
        assert!(layout.bend().is_none(), "seed {seed}");
        assert_eq!(layout.body(), layout.drawn_body(), "seed {seed}");
        assert_eq!(layout.face_x(), layout.axis_x(), "seed {seed}");
    }
}
