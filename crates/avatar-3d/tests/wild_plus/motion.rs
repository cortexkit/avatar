//! Wild++ creatures in motion: pinned poses, each mood's posture with the
//! idle off, hands, contact and the floor in every sampled frame, face sets
//! that change only under a blink in every face slot, and each reaction's
//! peak.

use avatar_3d::model::{BuildOptions, Model, TextureContent, NO_FACE};
use avatar_3d::motion::math::{m_apply, DEG, M4, V3};
use avatar_3d::motion::{Actor, Channel, Mode, Pose, Reaction, TrackPath, FLOOR_GIVE};
use avatar_3d::wild_plus::{self, extension, HandKind, Role, OUTLINE_POINTS, SCALE};
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::math::sin;
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_wild_plus::layout::Geometry;
use avatar_wild_plus::{Layout, Version};

use crate::pinned::{self, committed, POSE_PINS};
use crate::scripts::{pose_pins, scripts, Script};
use crate::support::{cases, models};

/// The eyes show shut from this blink on, as a renderer draws them.
const SHUT: f64 = 0.5;

/// How near a part keeps to its host, in model units: one canvas unit, as
/// the rest contact test takes it.
const EPSILON: f64 = SCALE;

/// Each bone's skin matrix in `pose`: its pose matrix times its inverse
/// rest matrix, a translation to its joint.
fn skins(model: &Model, pose: &Pose) -> Vec<M4> {
    pose.bones
        .iter()
        .zip(&model.bones)
        .map(|(m, b)| {
            let mut s = *m;
            let j = b.joint;
            for r in 0..3 {
                s[12 + r] -= m[r] * j[0] + m[4 + r] * j[1] + m[8 + r] * j[2];
            }
            s
        })
        .collect()
}

fn length(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Column `k` of a matrix's linear part.
fn column(m: &M4, k: usize) -> V3 {
    [m[4 * k], m[4 * k + 1], m[4 * k + 2]]
}

/// The inverse of an affine matrix whose linear part is invertible.
fn inverse(m: &M4) -> M4 {
    let a = |r: usize, c: usize| m[4 * c + r];
    let det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1))
        - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0))
        + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
    let cof = |r: usize, c: usize| {
        let (r0, r1) = ((r + 1) % 3, (r + 2) % 3);
        let (c0, c1) = ((c + 1) % 3, (c + 2) % 3);
        a(r0, c0) * a(r1, c1) - a(r0, c1) * a(r1, c0)
    };
    let mut inv = [0.0; 16];
    for r in 0..3 {
        for c in 0..3 {
            inv[4 * c + r] = cof(c, r) / det;
        }
    }
    for r in 0..3 {
        inv[12 + r] = -(0..3).map(|c| inv[4 * c + r] * m[12 + c]).sum::<f64>();
    }
    inv[15] = 1.0;
    inv
}

fn mul(a: &M4, b: &M4) -> M4 {
    let mut out = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            out[4 * c + r] = (0..4).map(|k| a[4 * k + r] * b[4 * c + k]).sum();
        }
    }
    out
}

/// A bone's local transform in `pose`.
fn local(model: &Model, pose: &Pose, bone: usize) -> M4 {
    match model.bones[bone].parent {
        Some(p) => mul(&inverse(&pose.bones[p]), &pose.bones[bone]),
        None => pose.bones[bone],
    }
}

/// The posed position of vertex `v` of part `part`.
fn posed(model: &Model, skins: &[M4], part: usize, v: usize) -> V3 {
    let p = &model.parts[part];
    p.skin.pose(v, p.mesh.positions[v], skins)
}

/// The lowest posed vertex of the parts `parts` of `model`.
fn lowest(model: &Model, skins: &[M4], parts: impl Iterator<Item = usize>) -> f64 {
    parts
        .flat_map(|i| (0..model.parts[i].mesh.positions.len()).map(move |v| (i, v)))
        .map(|(i, v)| posed(model, skins, i, v)[1])
        .fold(f64::INFINITY, f64::min)
}

/// The 2D drawing's height above the ground cut `cut`, in canvas units:
/// the welded outline's and every part shape's, bent as a lopsided creature
/// is drawn.
fn drawn_height(layout: &Layout, cut: f64) -> f64 {
    let mut top: f64 = layout
        .outline()
        .polygon(OUTLINE_POINTS)
        .iter()
        .map(|&p| layout.bend().map_or(p, |b| b.at(p)).1)
        .fold(f64::INFINITY, f64::min);
    for (i, part) in layout.parts().iter().enumerate() {
        for shape in &part.shapes {
            // The box round what is drawn at each point of a path.
            let box_round = |p: &(f64, f64), w: f64| [(p.0 - w, p.1 - w), (p.0 + w, p.1 + w)];
            let points: Vec<(f64, f64)> = match &shape.geometry {
                Geometry::Polygon(points) | Geometry::Line(points) => points.clone(),
                Geometry::Polygons(rings) => rings.concat(),
                Geometry::Tube { path, half_widths } => path
                    .iter()
                    .zip(half_widths)
                    .flat_map(|(p, w)| box_round(p, *w))
                    .collect(),
                Geometry::Disc { centre, radius } => box_round(centre, *radius).to_vec(),
                _ => Vec::new(),
            };
            let bent = |p: (f64, f64)| layout.bend().map_or(p, |b| b.part_at(i, p));
            top = points.into_iter().map(|p| bent(p).1).fold(top, f64::min);
        }
    }
    cut - top
}

/// The pose of `model` held in `mood`, with the idle off.
fn held(model: &Model, mood: Mood) -> Pose {
    Actor::new(model, mood).without_idle().evaluate(0.0)
}

/// Every Wild++ corpus row at version 1, and every one at versions 3 and 4 in
/// the Blocked mood, has the pose digests committed in
/// `vectors/wild-plus-3d/poses.tsv`.
#[test]
fn the_poses_match_the_pins() {
    let built: Vec<(&str, &Model)> = cases()
        .iter()
        .zip(models())
        .filter(|(c, _)| pinned::posed(&c.label) || pinned::blocked_posed(&c.label))
        .map(|(c, m)| (c.label.as_str(), m))
        .collect();
    let posed: Vec<String> = pinned::cases()
        .into_iter()
        .map(|c| c.0)
        .filter(|l| pinned::posed(l) || pinned::blocked_posed(l))
        .collect();
    let labels: Vec<String> = built.iter().map(|(l, _)| l.to_string()).collect();
    assert_eq!(labels, posed, "the tests and the pins pose the same rows");
    let lines = pose_pins(&built, pinned::posed, pinned::blocked_posed);
    let want = committed(POSE_PINS);
    assert_eq!(lines.len(), want.len(), "the pose inventory differs");
    for (got, want) in lines.iter().zip(&want) {
        assert_eq!(
            got, want,
            "rerun the wild_plus_pins example with --write if the change is intended"
        );
    }
}

/// With the idle off, each mood holds the 2D posture: the trunk scales on
/// `body` by `sx = 1 + (squash₀ − 1)·temper.squash` across and in depth and
/// `sy = (1 + (squash₁ − 1)·temper.squash)·(1 + lift·temper.squash / H)` up
/// (H the 2D drawing's height in canvas units), each capped as Wild's
/// squash is, and rolls by `tilt·temper.tilt·temper.side` degrees clockwise
/// on the page, about the ground point; the root stays put; the lowest
/// vertex stays on the floor; and each part with bones turns at its root
/// by its mood turn, unless the floor rule lifted it, which then leaves its
/// lowest point at the floor.
#[test]
fn each_mood_holds_the_2d_posture() {
    let (mut turned, mut lifted, mut rolled) = (0, 0, 0);
    for (case, model) in cases().iter().zip(models()) {
        let ext = extension(model);
        let layout = Layout::from_genome(&case.genome, case.version);
        let temper = layout.temper();
        let height = drawn_height(&layout, ext.cut);
        let (root, body) = (model.bone("root").unwrap(), model.bone("body").unwrap());
        assert_eq!(model.bones[body].joint, [0.0; 3], "{}", case.label);
        for mood in MOODS {
            let label = format!("{} {mood:?}", case.label);
            let p = layout.posture(mood);
            let cap = |s: f64| s.clamp(0.85, 1.15);
            let sx = cap(1.0 + (p.squash.0 - 1.0) * temper.squash);
            let sy = cap((1.0 + (p.squash.1 - 1.0) * temper.squash)
                * (1.0 + p.lift * temper.squash / height));
            let roll = p.tilt * temper.tilt * temper.side;
            let pose = held(model, mood);
            let b = &pose.bones[body];
            for (k, want) in [sx, sy, sx].into_iter().enumerate() {
                let got = length(column(b, k));
                assert!(
                    (got - want).abs() < 1e-9,
                    "{label}: trunk scale {k} is {got}, not {want}"
                );
            }
            let x = column(b, 0);
            let got = x[1] / length(x);
            let want = sin(-roll * DEG);
            assert!(
                (got - want).abs() < 1e-9,
                "{label}: the trunk rolls by {got}, not {want}"
            );
            if roll != 0.0 {
                rolled += 1;
            }
            assert_eq!(
                [b[12], b[13], b[14]],
                [0.0; 3],
                "{label}: about the ground point"
            );
            let r = &pose.bones[root];
            assert_eq!(
                [r[12], r[13], r[14]],
                [0.0; 3],
                "{label}: the root stays put"
            );
            let skins = skins(model, &pose);
            let low = lowest(model, &skins, 0..model.parts.len());
            assert!(
                (-FLOOR_GIVE..=1e-9).contains(&low),
                "{label}: the lowest vertex at {low}"
            );
            for chain in ext.chains.iter().filter(|c| !c.bones.is_empty()) {
                let want = -layout.parts()[chain.layout].turn(mood) * DEG;
                let l = local(model, &pose, chain.bones[0]);
                let x = column(&l, 0);
                let got = x[1] / length(x);
                if (got - sin(want)).abs() < 1e-9 && x[2].abs() < 1e-9 {
                    if want != 0.0 {
                        turned += 1;
                    }
                    continue;
                }
                let low = lowest(model, &skins, chain.parts.iter().copied());
                assert!(
                    low < 0.01,
                    "{label}: chain at {:?} turns by {got}, not {}",
                    chain.bones,
                    sin(want)
                );
                lifted += 1;
            }
        }
    }
    println!("chains turned by their mood: {turned}; lifted by the floor rule: {lifted}; trunks rolled: {rolled}");
    assert!(turned > 0 && rolled > 0);
}

/// The hand a creature's priority picks on the viewer's right: a side limb
/// there, else an ear, antenna, eye stalk or sprout there, else a part on
/// the axis; as an index into its chains.
fn chosen_hand(model: &Model) -> Option<usize> {
    let ext = extension(model);
    [HandKind::Side, HandKind::Chain, HandKind::Centre]
        .iter()
        .find_map(|&kind| {
            ext.chains
                .iter()
                .position(|c| c.hand == Some(kind) && (kind == HandKind::Centre || !c.left))
        })
}

/// The class of a creature's hand on the viewer's right.
fn hand_class(model: &Model) -> &'static str {
    match chosen_hand(model).and_then(|i| extension(model).chains[i].hand) {
        Some(HandKind::Side) => "side",
        Some(HandKind::Chain) => "chain",
        Some(HandKind::Centre) => "centre",
        _ => "none",
    }
}

/// Prints the first probe seed whose camera-side hand is of each class.
#[test]
#[ignore = "run once to find the hand fixtures"]
fn find_hand_fixtures() {
    let mut found: Vec<&str> = Vec::new();
    for seed in 0..3000 {
        let Ok(model) =
            wild_plus::build_with(&probe_genome(seed), Version::V1, BuildOptions::untextured())
        else {
            continue;
        };
        let class = hand_class(&model);
        if !found.contains(&class) {
            found.push(class);
            println!("{class}\t{seed}");
        }
        if found.len() == 4 {
            break;
        }
    }
}

/// Probe genomes, at version 1, whose camera-side hand is of each class,
/// found by `find_hand_fixtures`: a side limb, an ear-like chain on that
/// side, and none. No probe genome from 0 to 2999 has a part on the axis
/// that may serve as a hand (the only part a Wild++ drawing builds on the
/// axis is its crest), so that rung of the priority is checked on the
/// choice itself ([`a_part_on_the_axis_serves_either_side`]).
const HAND_FIXTURES: [(&str, u64); 3] = [("side", 0), ("chain", 4), ("none", 2)];

/// The priority's last rung, on the choice every inflated type shares: a
/// part on the axis serves either side, but only where no side limb or
/// ear-like chain is on that side.
#[test]
fn a_part_on_the_axis_serves_either_side() {
    use avatar_3d::inflated::{choose_hand, HandCandidate, HandSide};
    use avatar_svg::wild::layout::Side;
    let candidate = |kind, side, index| HandCandidate {
        kind,
        side,
        bone: index,
        tip: [0.0; 3],
        index,
    };
    let hands = &wild_plus::HANDS;
    let centre = [candidate(HandKind::Centre, HandSide::Centre, 0)];
    assert_eq!(choose_hand(hands, &centre, Side::Left), Some(0));
    assert_eq!(choose_hand(hands, &centre, Side::Right), Some(0));
    let with_chain = [
        candidate(HandKind::Centre, HandSide::Centre, 0),
        candidate(HandKind::Chain, HandSide::Left, 1),
    ];
    assert_eq!(choose_hand(hands, &with_chain, Side::Left), Some(1));
    assert_eq!(choose_hand(hands, &with_chain, Side::Right), Some(0));
    let with_side = [
        candidate(HandKind::Chain, HandSide::Right, 0),
        candidate(HandKind::Side, HandSide::Right, 1),
        candidate(HandKind::Centre, HandSide::Centre, 2),
    ];
    assert_eq!(choose_hand(hands, &with_side, Side::Right), Some(1));
    assert_eq!(choose_hand(hands, &with_side, Side::Left), Some(2));
    assert_eq!(choose_hand::<HandKind>(hands, &[], Side::Right), None);
}

fn fixture(seed: u64, options: BuildOptions) -> Model {
    wild_plus::build_with(&probe_genome(seed), Version::V1, options).expect("a fixture builds")
}

/// Each fixture's camera-side hand is the part the priority picks: the
/// `hand.R` anchor rides its last bone and hello lifts its root; with none,
/// neither.
#[test]
fn each_fixture_gestures_with_the_hand_its_priority_picks() {
    for (class, seed) in HAND_FIXTURES {
        let model = fixture(seed, BuildOptions::untextured());
        assert_eq!(hand_class(&model), class, "probe/{seed}");
        let hello = model.motion.reaction(Reaction::Hello);
        let anchor = model.anchor("hand.R");
        let Some(i) = chosen_hand(&model) else {
            assert!(anchor.is_none(), "probe/{seed}: no hand, no anchor");
            continue;
        };
        let bones = &extension(&model).chains[i].bones;
        assert_eq!(anchor.and_then(|a| a.bone), Some(bones[2]), "probe/{seed}");
        assert!(
            hello.tracks.iter().any(|t| t.bone == bones[0]
                && t.path == TrackPath::Rotation
                && t.mode == Mode::Set),
            "probe/{seed}: hello lifts the {class} hand"
        );
    }
}

/// The first probe genome with eyes on stalks.
fn stalk_eyed() -> u64 {
    (0..)
        .find(|&s| {
            !Layout::from_genome(&probe_genome(s), Version::V1)
                .stalk_eyes()
                .is_empty()
        })
        .expect("a probe with stalk eyes")
}

/// The genomes the frame-by-frame checks run over, at version 1: the hand
/// fixtures and the first stalk-eyed probe.
fn frame_genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let mut seeds: Vec<u64> = HAND_FIXTURES.iter().map(|f| f.1).collect();
    seeds.push(stalk_eyed());
    seeds.sort_unstable();
    seeds.dedup();
    seeds
        .into_iter()
        .map(|s| (format!("probe/{s}/V1"), Box::new(probe_genome(s))))
        .collect()
}

/// The scripts the frame-by-frame checks run: each reaction, each status
/// loop, both settles and the speech.
fn frame_scripts() -> Vec<Script> {
    scripts()
        .into_iter()
        .filter(|s| {
            matches!(
                s,
                Script::React(_) | Script::Loop(_) | Script::Settle(_) | Script::Speech
            )
        })
        .collect()
}

/// A vertex of a part and the point of its host's surface nearest it at
/// rest: the host part, triangle and barycentric weights, and the distance
/// between them.
struct Witness {
    part: usize,
    vertex: usize,
    host: usize,
    corners: [usize; 3],
    weights: V3,
    rest: f64,
}

/// The point of triangle `abc` nearest `p`, as barycentric weights, by
/// clamping the plane projection to the triangle's edges.
fn nearest_weights(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let dot = |u: V3, v: V3| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d00, d01, d11) = (dot(ab, ab), dot(ab, ac), dot(ac, ac));
    let (d20, d21) = (dot(ap, ab), dot(ap, ac));
    let den = d00 * d11 - d01 * d01;
    if den <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let v = (d11 * d20 - d01 * d21) / den;
    let w = (d00 * d21 - d01 * d20) / den;
    if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
        return [1.0 - v - w, v, w];
    }
    // Outside: the nearest point of the nearest edge.
    let mut best = ([1.0, 0.0, 0.0], f64::INFINITY);
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        let (q, r) = ([a, b, c][i], [a, b, c][j]);
        let e = sub(r, q);
        let t = (dot(sub(p, q), e) / dot(e, e).max(1e-30)).clamp(0.0, 1.0);
        let x = [q[0] + t * e[0], q[1] + t * e[1], q[2] + t * e[2]];
        let d = length(sub(p, x));
        if d < best.1 {
            let mut wts = [0.0; 3];
            wts[i] = 1.0 - t;
            wts[j] = t;
            best = (wts, d);
        }
    }
    best.0
}

/// Each part's witnesses: its vertices nearest the surfaces of what it may
/// grow from (the body, or a part built from the same layout part), at
/// most `keep` of them, the nearest first.
fn witnesses(model: &Model, keep: usize) -> Vec<(usize, Vec<Witness>)> {
    let ext = extension(model);
    let mut out = Vec::new();
    for part in 1..model.parts.len() {
        let hosts: Vec<usize> = (0..model.parts.len())
            .filter(|&h| h != part && (h == 0 || ext.part_of[h] == ext.part_of[part]))
            .collect();
        let mesh = &model.parts[part].mesh;
        let mut found: Vec<Witness> = Vec::new();
        for (v, &p) in mesh.positions.iter().enumerate() {
            let mut best: Option<Witness> = None;
            for &h in &hosts {
                let hm = &model.parts[h].mesh;
                for t in &hm.triangles {
                    let corners = t.map(|i| i as usize);
                    let at = corners.map(|i| hm.positions[i]);
                    let weights = nearest_weights(p, at);
                    let q = [0, 1, 2].map(|k| (0..3).map(|i| weights[i] * at[i][k]).sum::<f64>());
                    let d = length(sub(p, q));
                    if best.as_ref().is_none_or(|b| d < b.rest) {
                        best = Some(Witness {
                            part,
                            vertex: v,
                            host: h,
                            corners,
                            weights,
                            rest: d,
                        });
                    }
                }
            }
            if let Some(b) = best {
                found.push(b);
            }
        }
        found.sort_by(|a, b| a.rest.total_cmp(&b.rest));
        found.truncate(keep);
        out.push((part, found));
    }
    out
}

/// The distance from witness `w`'s posed vertex to the nearest point of
/// the posed surface of the part it lay by.
fn surface_distance(model: &Model, skins: &[M4], w: &Witness) -> f64 {
    let p = posed(model, skins, w.part, w.vertex);
    let host = &model.parts[w.host].mesh;
    let at: Vec<V3> = (0..host.positions.len())
        .map(|i| posed(model, skins, w.host, i))
        .collect();
    host.triangles
        .iter()
        .map(|t| {
            let corners = t.map(|i| at[i as usize]);
            let weights = nearest_weights(p, corners);
            let q = [0, 1, 2].map(|k| (0..3).map(|i| weights[i] * corners[i][k]).sum::<f64>());
            length(sub(p, q))
        })
        .fold(f64::INFINITY, f64::min)
}

/// In every 30 Hz frame of every reaction, status loop, settle and speech
/// script, in every mood, every part keeps within [`EPSILON`] of its host:
/// of the vertices nearest its host at rest, one has moved no more than
/// that further from the host surface point it lay by, or from the host's
/// posed surface, than it lay at rest; and no vertex goes more than the
/// floor's give below the floor.
#[test]
fn parts_keep_to_their_hosts_and_the_floor_holds_in_every_frame() {
    let mut frames = 0;
    let mut widest: f64 = 0.0;
    for (label, genome) in frame_genomes() {
        let model = wild_plus::build_with(&genome, Version::V1, BuildOptions::untextured())
            .expect("a fixture builds");
        let witnesses = witnesses(&model, 24);
        for mood in MOODS {
            for script in frame_scripts() {
                let actor = script.actor(&model, mood);
                for t in script.frames_at(&model, 30.0) {
                    let pose = actor.evaluate(t);
                    frames += 1;
                    let skins = skins(&model, &pose);
                    for (part, list) in &witnesses {
                        let Some(mut gap) = list
                            .iter()
                            .map(|w| {
                                let p = posed(&model, &skins, w.part, w.vertex);
                                let at = w.corners.map(|i| posed(&model, &skins, w.host, i));
                                let q = [0, 1, 2]
                                    .map(|k| (0..3).map(|i| w.weights[i] * at[i][k]).sum::<f64>());
                                length(sub(p, q)) - w.rest
                            })
                            .reduce(f64::min)
                        else {
                            continue;
                        };
                        if gap > EPSILON {
                            // The part may have slid along its host rather
                            // than left it: measure each witness against the
                            // whole posed surface of the part it lay by.
                            gap = list
                                .iter()
                                .map(|w| surface_distance(&model, &skins, w) - w.rest)
                                .fold(f64::INFINITY, f64::min);
                        }
                        widest = widest.max(gap);
                        assert!(
                            gap <= EPSILON,
                            "{label} {mood:?} {} at {t}: {} parts {} canvas units from its host",
                            script.name(),
                            model.parts[*part].name,
                            gap / SCALE
                        );
                    }
                    let low = lowest(&model, &skins, 0..model.parts.len());
                    assert!(
                        low >= -FLOOR_GIVE,
                        "{label} {mood:?} {} at {t}: a vertex at {low}",
                        script.name()
                    );
                }
            }
        }
    }
    println!(
        "frames checked: {frames}; the widest a part moved from its host: {:.3} canvas units",
        widest / SCALE
    );
}

/// How many textures of the face set of `mood`, as drawn or `blinking`,
/// face slot `slot` of `model` shows.
fn shown(model: &Model, slot: u32, mood: Mood, blinking: bool) -> usize {
    model
        .textures
        .iter()
        .filter(|t| model.parts[t.binding.part].face_slot == slot)
        .filter(|t| match t.binding.content {
            TextureContent::Face {
                mood: m,
                blinking: b,
            }
            | TextureContent::StalkEye {
                mood: m,
                blinking: b,
                ..
            } => m == mood && b == blinking,
            _ => false,
        })
        .count()
}

/// In every frame of every script, on a creature with stalk eyes, each
/// face slot (the face and both stalk eyes) shows exactly one texture, the
/// face set's as drawn or blinking, and the set changes only where both
/// frames show the eyes shut.
#[test]
fn every_face_slot_shows_one_set_and_changes_only_under_a_blink() {
    let seed = stalk_eyed();
    let model = fixture(seed, BuildOptions::default().with_texture_px(64));
    let mut slots: Vec<u32> = model
        .parts
        .iter()
        .map(|p| p.face_slot)
        .filter(|&s| s != NO_FACE)
        .collect();
    slots.sort_unstable();
    slots.dedup();
    assert!(slots.len() >= 2, "probe/{seed} shows its stalk eyes");
    for mood in MOODS {
        for script in scripts() {
            let actor = script.actor(&model, mood);
            let mut last: Option<Pose> = None;
            for t in script.frames(&model) {
                let pose = actor.evaluate(t);
                let blinking = pose.blink >= SHUT;
                for &slot in &slots {
                    assert_eq!(
                        shown(&model, slot, pose.face, blinking),
                        1,
                        "probe/{seed} {mood:?} {} at {t}: slot {slot}",
                        script.name()
                    );
                }
                if let Some(before) = &last {
                    if before.face != pose.face {
                        assert!(
                            before.blink >= SHUT && pose.blink >= SHUT,
                            "probe/{seed} {mood:?} {}: the face changes at {t} with the eyes open",
                            script.name()
                        );
                    }
                }
                last = Some(pose);
            }
        }
    }
}

/// Each reaction's channel is nonzero at its peak and nowhere larger; the
/// peaks are reported.
#[test]
fn each_reactions_channel_is_largest_at_its_peak() {
    for (label, genome) in frame_genomes() {
        let model = wild_plus::build_with(&genome, Version::V1, BuildOptions::untextured())
            .expect("a fixture builds");
        let mut report = Vec::new();
        for clip in &model.motion.reactions {
            let peak = clip.peak.expect("every reaction has a peak");
            let channel = clip.channel.expect("every reaction has a channel");
            assert!(matches!(channel, Channel::Track { .. } | Channel::Blink));
            let at_peak = clip.channel_at(peak).unwrap();
            assert!(at_peak != 0.0, "{label} {}: zero at its peak", clip.name);
            let mut t = 0.0;
            while t <= clip.duration {
                let v = clip.channel_at(t).unwrap();
                assert!(
                    v <= at_peak + 1e-12 * at_peak.abs().max(1.0),
                    "{label} {}: {v} at {t} exceeds the peak's {at_peak}",
                    clip.name
                );
                t += 1.0 / 240.0;
            }
            report.push(format!("{} {peak} s: {at_peak:.4}", clip.name));
        }
        println!("{label}: {}", report.join(", "));
    }
}

/// The parts with bones are the parts a mood turns, the tail and the
/// crest; the tail and every side limb, ear and the like sway in the idle.
#[test]
fn the_idle_sways_the_limbs_and_the_tail() {
    for (case, model) in cases().iter().zip(models()).take(40) {
        let ext = extension(model);
        for chain in ext.chains.iter().filter(|c| !c.bones.is_empty()) {
            let sways = model
                .motion
                .idle
                .extra
                .iter()
                .any(|x| chain.bones.contains(&x.bone));
            let should = chain.role == Role::Tail
                || matches!(chain.hand, Some(HandKind::Side | HandKind::Chain));
            assert_eq!(sways, should, "{} {:?}", case.label, chain.bones);
        }
        let _ = m_apply;
    }
}
