//! Pixel critters in motion: pinned poses, each mood's posture with the
//! idle off, the hop on entering a mood, hands, contact and the floor in
//! every sampled frame, face sets that change only under a blink, and
//! each reaction's peak.

use avatar_3d::model::{BuildOptions, Model, Skin, TextureContent, NO_FACE};
use avatar_3d::motion::math::{m_apply, DEG, M4, V3};
use avatar_3d::motion::{Actor, Channel, Mode, Pose, TrackPath, FLOOR_GIVE, MOOD_BLEND};
use avatar_3d::pixel_critters::{self, extension, HandKind, Shape, VOXEL};
use avatar_pixel_critters::{Car, PartKind, Side};
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::math::atan2;
use avatar_svg::wild::probe_genome;

use crate::pinned::{self, committed, POSE_PINS};
use crate::scripts::{pose_pins, scripts, Script, MOOD_CHANGE_AT};
use crate::support::{cases, lopsided, models, shapes, step};

/// The eyes show shut from this blink on, as a renderer draws them.
const SHUT: f64 = 0.5;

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

/// The centre of voxel `v` at rest, in model space.
fn centre(model: &Model, v: [i32; 3]) -> V3 {
    let ext = extension(model);
    [
        VOXEL * (f64::from(v[0]) + 0.5 - ext.axis),
        VOXEL * (f64::from(ext.bottom) - f64::from(v[1]) - 0.5),
        VOXEL * (f64::from(v[2]) + 0.5),
    ]
}

/// The lowest posed vertex of `model` in `pose`.
fn lowest(model: &Model, pose: &Pose) -> f64 {
    let skins = skins(model, pose);
    model
        .parts
        .iter()
        .flat_map(|p| {
            let skins = &skins;
            (0..p.mesh.positions.len()).map(move |v| p.skin.pose(v, p.mesh.positions[v], skins)[1])
        })
        .fold(f64::INFINITY, f64::min)
}

fn length(v: V3) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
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
    let mut inv = [0.0; 16];
    let cof = |r: usize, c: usize| {
        let (r0, r1) = ((r + 1) % 3, (r + 2) % 3);
        let (c0, c1) = ((c + 1) % 3, (c + 2) % 3);
        a(r0, c0) * a(r1, c1) - a(r0, c1) * a(r1, c0)
    };
    for r in 0..3 {
        for c in 0..3 {
            // The inverse's entry (r, c) is the cofactor of (c, r).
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

/// A bone's local transform in `pose`: its parent's matrix inverted times
/// its own.
fn local(model: &Model, pose: &Pose, bone: usize) -> M4 {
    match model.bones[bone].parent {
        Some(p) => mul(&inverse(&pose.bones[p]), &pose.bones[bone]),
        None => pose.bones[bone],
    }
}

/// The angle in degrees of the rotation in a matrix whose linear part is
/// a rotation times a scale along its own axes.
fn turn(m: &M4) -> f64 {
    let c: Vec<V3> = (0..3)
        .map(|k| {
            let v = column(m, k);
            let l = length(v);
            v.map(|a| a / l)
        })
        .collect();
    let cos = (c[0][0] + c[1][1] + c[2][2] - 1.0) / 2.0;
    let axis = [c[1][2] - c[2][1], c[2][0] - c[0][2], c[0][1] - c[1][0]];
    atan2(length(axis) / 2.0, cos) / DEG
}

/// The pose of `model` held in `mood`, with the idle off.
fn held(model: &Model, mood: Mood) -> Pose {
    Actor::new(model, mood).without_idle().evaluate(0.0)
}

/// The rows from the floor to the top of the lobe a critter stands on, and
/// that lobe's widest row, in cells.
fn trunk(shape: &Shape, bottom: i32) -> (f64, f64) {
    let parts = shape.grid.parts();
    let stand = parts.iter().position(|p| p.host.is_none()).expect("a lobe");
    let cells: Vec<(i32, i32)> = (0..576)
        .filter(|&c| parts[stand].mask[c])
        .map(|c| (c as i32 % 24, c as i32 / 24))
        .collect();
    let top = cells.iter().map(|c| c.1).min().unwrap();
    let widest = (0..24)
        .filter_map(|row| {
            let xs: Vec<i32> = cells.iter().filter(|c| c.1 == row).map(|c| c.0).collect();
            Some(xs.iter().max()? - xs.iter().min()? + 1)
        })
        .max()
        .unwrap();
    (f64::from(bottom - top), f64::from(widest))
}

/// Every Pixel critters corpus row at version 1, and every one at versions 3
/// and 4 in the Blocked mood, has the pose digests committed in
/// `vectors/pixel-critters-3d/poses.tsv`.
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
            "rerun the pixel_critters_pins example with --write if the change is intended"
        );
    }
}

/// With the idle off, each mood holds its effective pose: stretch and widen
/// scale the trunk about the ground point by their cells over its height
/// and width (capped as Wild's squash is) and a head on it keeps its size;
/// tilt rolls the head (on one lobe the body) so its top moves
/// `tilt · side` cells sideways; a look down tips the face down; carried
/// arms, wings, tails and ears turn the way their carriage raises or
/// lowers them, unless the floor rule turned a lowered one back up, which
/// leaves it just clear of the floor; and the lowest vertex is on the
/// floor.
#[test]
fn each_mood_holds_its_effective_pose() {
    let (mut turned, mut tilted, mut lifted) = (0, 0, 0);
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let creature = pixel_critters::creature(&case.genome, case.version);
        let side = f64::from(creature.genes.temper.side.signum());
        let (body, head) = (model.bone("body").unwrap(), model.bone("head").unwrap());
        let glance = if ext.one_lobe { body } else { head };
        assert_eq!(model.bones[body].joint, [0.0; 3], "{}", case.label);
        assert_eq!(model.motion.idle.glance_bone, glance, "{}", case.label);
        let (h, w) = trunk(shape, ext.bottom);
        let top_lobe = ext
            .anatomy
            .iter()
            .position(|p| p.kind == PartKind::Head)
            .unwrap_or_else(|| ext.anatomy.iter().position(|p| p.bone == body).unwrap());
        let top_row = (0..576)
            .filter(|&c| shape.grid.parts()[top_lobe].mask[c])
            .map(|c| c as i32 / 24)
            .min()
            .unwrap();
        let reach = VOXEL * f64::from(ext.bottom - top_row) - model.bones[glance].joint[1];
        for mood in MOODS {
            let label = format!("{} {mood:?}", case.label);
            let pose = held(model, mood);
            let p = shape.grid.pose(mood);
            let cap = |s: f64| s.clamp(0.85, 1.15);
            let sx = cap(1.0 + 2.0 * f64::from(p.widen) / w);
            let sy = cap(1.0 + f64::from(p.stretch) / h);
            let b = &pose.bones[body];
            for (k, want) in [sx, sy, sx].into_iter().enumerate() {
                let got = length(column(b, k));
                assert!(
                    (got - want).abs() < 1e-9,
                    "{label}: trunk scale {k} {got} not {want}"
                );
            }
            assert_eq!(
                [b[12], b[14]],
                [0.0, 0.0],
                "{label}: about the ground point"
            );
            if !ext.one_lobe {
                // The head takes the trunk's inverse scale; unturned, it
                // keeps its size exactly.
                let l = local(model, &pose, head);
                let turned = p.tilt != 0 || p.look.is_some();
                for (k, inverse) in [sx, sy, sx].into_iter().enumerate() {
                    let got = length(column(&l, k));
                    assert!(
                        (got - 1.0 / inverse).abs() < 1e-9,
                        "{label}: head scale {k} {got}"
                    );
                    let world = length(column(&pose.bones[head], k));
                    assert!(
                        turned || (world - 1.0).abs() < 1e-9,
                        "{label}: the head keeps its size, not {world}"
                    );
                }
            }
            let l = local(model, &pose, glance);
            if p.tilt != 0 {
                let x = column(&l, 0);
                let sin = x[1] / length(x);
                let moved = -sin * reach;
                let want = f64::from(p.tilt) * side * VOXEL;
                assert!(
                    (moved - want).abs() < 1e-9,
                    "{label}: the head's top moves {moved}, not {want}"
                );
                tilted += 1;
            }
            if let Some((_, down)) = p.look.filter(|l| l.1 > 0) {
                let z = column(&l, 2);
                assert!(
                    z[1] < 0.0,
                    "{label}: looking down {down} tips the face down"
                );
            }
            for part in ext.anatomy.iter().filter(|a| a.moving && !a.detached) {
                let car = match part.kind {
                    PartKind::Arm => p.arms,
                    PartKind::Wing => p.wings,
                    PartKind::Tail => p.tail,
                    PartKind::Ear => p.ears,
                    _ => continue,
                };
                // Carriages that clearly raise or lower the part in the
                // drawing's plane.
                let raises = match car {
                    Car::Up => 1.0,
                    Car::Droop | Car::Fold | Car::Down => -1.0,
                    Car::Half | Car::Out if part.kind == PartKind::Arm => 1.0,
                    _ => continue,
                };
                let bone = part.bone;
                let parent = model.bones[bone].parent.unwrap();
                let joint = model.bones[bone].joint;
                let rest = [0, 1, 2].map(|k| part.tip[k] - joint[k]);
                // The part's turn alone: its local transform's linear part.
                let l = local(model, &pose, bone);
                let carried =
                    [0, 1, 2].map(|r| (0..3).map(|c| l[4 * c + r] * rest[c]).sum::<f64>());
                let _ = parent;
                let cross = rest[0] * carried[1] - rest[1] * carried[0];
                let sign = raise_sign(part.kind, part.side, rest);
                if cross * sign * raises < 0.0 {
                    // Only the floor rule turns a lowered part back up,
                    // which leaves it just clear of the floor.
                    let skins = skins(model, &pose);
                    let low = part
                        .parts
                        .iter()
                        .flat_map(|&i| {
                            let p = &model.parts[i];
                            let skins = &skins;
                            (0..p.mesh.positions.len())
                                .map(move |v| p.skin.pose(v, p.mesh.positions[v], skins)[1])
                        })
                        .fold(f64::INFINITY, f64::min);
                    assert!(
                        raises < 0.0 && low < 0.01,
                        "{label}: {} turns against its carriage {car:?}",
                        part.name
                    );
                    lifted += 1;
                    continue;
                }
                if cross != 0.0 {
                    turned += 1;
                }
            }
            let low = lowest(model, &pose);
            assert!(low.abs() < 1e-9, "{label}: the lowest vertex at {low}");
        }
    }
    println!("carried parts turned: {turned}; turned back up by the floor rule: {lifted}; tilted heads: {tilted}");
    assert!(turned > 0 && tilted > 0);
}

/// The sign of a turn about +z that raises a part: out and up on its own
/// side for an arm or a wing, toward straight up for anything else.
fn raise_sign(kind: PartKind, side: Side, rest: V3) -> f64 {
    let side = match side {
        Side::Left => -1.0,
        Side::Right => 1.0,
        Side::Single => 0.0,
    };
    if matches!(kind, PartKind::Arm | PartKind::Wing) && side != 0.0 {
        return side;
    }
    if rest[0] != 0.0 {
        rest[0].signum()
    } else if side != 0.0 {
        side
    } else {
        1.0
    }
}

/// Entering a mood whose pose hops lifts the critter's root off the floor
/// and lands it back: once the hop is over its lowest vertex is on the floor,
/// and a pose asked for directly equals the one a sweep reaches, the
/// sweeping actor forgetting what it no longer needs at each frame.
#[test]
fn a_mood_that_hops_lands_on_the_floor() {
    let mut hops = 0;
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        for mood in MOODS {
            let label = format!("{} {mood:?}", case.label);
            let entry = &model.motion.mood(mood).entry;
            assert_eq!(entry.is_some(), shape.grid.pose(mood).hop != 0, "{label}");
            let Some(entry) = entry else { continue };
            hops += 1;
            let from = if mood == Mood::Neutral {
                Mood::Sad
            } else {
                Mood::Neutral
            };
            let actor = || {
                let mut a = Actor::new(model, from).without_idle();
                a.set_mood(MOOD_CHANGE_AT, mood);
                a
            };
            let direct = actor();
            let apex = MOOD_CHANGE_AT + entry.peak.unwrap();
            let top = direct.evaluate(apex);
            assert!(
                top.bones[0][13] > 0.5 * VOXEL && lowest(model, &top) >= -FLOOR_GIVE,
                "{label}: lifted off the floor at the hop's apex"
            );
            let landed = MOOD_CHANGE_AT + entry.duration.max(MOOD_BLEND);
            let mut sweep = actor();
            let mut t = 0.0;
            while t <= landed + 0.5 {
                let a = direct.evaluate(t);
                let b = sweep.evaluate(t);
                sweep.forget_before(t);
                assert_eq!(a, b, "{label} at {t}");
                if t >= landed {
                    let low = lowest(model, &a);
                    assert!(low.abs() < 1e-9, "{label}: landed at {low} at {t}");
                }
                t += 1.0 / 60.0;
            }
        }
    }
    println!("moods that hop: {hops}");
    assert!(hops > 0);
}

/// A critter of one lobe glances, tilts and makes its head gestures with
/// its body: `head` lies at the body's joint and binds nothing.
#[test]
fn a_critter_of_one_lobe_glances_with_its_body() {
    let mut seen = 0;
    for (case, model) in cases().iter().zip(models()) {
        let ext = extension(model);
        if !ext.one_lobe {
            continue;
        }
        seen += 1;
        let (body, head) = (model.bone("body").unwrap(), model.bone("head").unwrap());
        assert_eq!(model.motion.idle.glance_bone, body, "{}", case.label);
        assert_eq!(model.bones[head].joint, model.bones[body].joint);
        assert!(
            model
                .parts
                .iter()
                .all(|p| !matches!(p.skin, Skin::Rigid { bone } if bone == head)),
            "{}: the head binds nothing",
            case.label
        );
        let hello = model.motion.reaction(avatar_3d::motion::Reaction::Hello);
        assert!(
            hello.tracks.iter().all(|t| t.bone != head),
            "{}: no gesture turns the empty head",
            case.label
        );
    }
    println!("critters of one lobe: {seen}");
    assert!(seen > 0);
}

/// The hand a critter's priority picks on `side`: an arm on that side,
/// else a wing, else an ear, horn, antler or antenna, a part with no
/// mirror partner serving either side; as an index into its anatomy.
fn chosen_hand(model: &Model, side: Side) -> Option<usize> {
    let ext = extension(model);
    [HandKind::Arm, HandKind::Wing, HandKind::Top]
        .iter()
        .find_map(|&kind| {
            ext.anatomy
                .iter()
                .position(|p| p.hand == Some(kind) && (p.side == side || p.side == Side::Single))
        })
}

/// The class of a critter's hand on the viewer's right.
fn hand_class(model: &Model) -> &'static str {
    match chosen_hand(model, Side::Right).map(|i| &extension(model).anatomy[i]) {
        None => "none",
        Some(p) if p.side == Side::Single => "centre",
        Some(p) => match p.hand {
            Some(HandKind::Arm) => "arm",
            _ => "fallback",
        },
    }
}

/// Prints the first probe seed whose camera-side hand is of each class.
#[test]
#[ignore = "run once to find the hand fixtures"]
fn find_hand_fixtures() {
    let mut found: Vec<&str> = Vec::new();
    for seed in 0..4000 {
        let model = pixel_critters::build_with(
            &probe_genome(seed),
            pixel_critters::Version::V1,
            BuildOptions::untextured(),
        );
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
/// found by `find_hand_fixtures`: an arm, a fallback (a wing or a part on
/// top), a part with no mirror partner, and none.
const HAND_FIXTURES: [(&str, u64); 4] =
    [("arm", 1), ("fallback", 0), ("centre", 150), ("none", 16)];

/// Each fixture's camera-side hand is the part the priority picks: the
/// `hand.R` anchor rides its bone and hello lifts it; with none, neither.
#[test]
fn each_fixture_gestures_with_the_hand_its_priority_picks() {
    for (class, seed) in HAND_FIXTURES {
        let model = pixel_critters::build_with(
            &probe_genome(seed),
            pixel_critters::Version::V1,
            BuildOptions::untextured(),
        );
        assert_eq!(hand_class(&model), class, "probe/{seed}");
        let hello = model.motion.reaction(avatar_3d::motion::Reaction::Hello);
        let anchor = model.anchor("hand.R");
        let Some(i) = chosen_hand(&model, Side::Right) else {
            assert!(anchor.is_none(), "probe/{seed}: no hand, no anchor");
            continue;
        };
        let bone = extension(&model).anatomy[i].bone;
        assert_eq!(
            anchor.and_then(|a| a.bone),
            Some(bone),
            "probe/{seed} {class}"
        );
        assert!(
            hello
                .tracks
                .iter()
                .any(|t| t.bone == bone && t.path == TrackPath::Rotation && t.mode == Mode::Set),
            "probe/{seed}: hello lifts the {class} hand"
        );
    }
}

/// One case the frame-by-frame checks run over.
struct FrameCase {
    label: String,
    genome: Box<[u8; avatar_pixel_critters::GENOME_LEN]>,
    version: pixel_critters::Version,
    model: Model,
    shape: Shape,
}

/// The cases the frame-by-frame checks run over: the hand fixtures and the
/// corpus rows at version 1, then the hand fixtures at version 4 at their
/// most lopsided, all untextured.
fn frame_cases() -> Vec<FrameCase> {
    let mut out = Vec::new();
    for (_, seed) in HAND_FIXTURES {
        let genome = Box::new(probe_genome(seed));
        let version = pixel_critters::Version::V1;
        out.push(FrameCase {
            label: format!("probe/{seed}/V1"),
            model: pixel_critters::build_with(&genome, version, BuildOptions::untextured()),
            shape: pixel_critters::shape(&genome, version),
            genome,
            version,
        });
    }
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        if pinned::posed(&case.label) {
            out.push(FrameCase {
                label: case.label.clone(),
                genome: case.genome.clone(),
                version: case.version,
                model: model.clone(),
                shape: shape.clone(),
            });
        }
    }
    for (_, seed) in HAND_FIXTURES {
        let genome = lopsided(&probe_genome(seed));
        let version = pixel_critters::Version::V4;
        out.push(FrameCase {
            label: format!("probe/{seed}/V4/lopsided"),
            model: pixel_critters::build_with(&genome, version, BuildOptions::untextured()),
            shape: pixel_critters::shape(&genome, version),
            genome,
            version,
        });
    }
    out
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

/// In every 60 Hz frame of every reaction, status loop, settle and speech
/// script, in every mood, every moving part that is not sprite-detached
/// keeps a pair of its voxel and a voxel of its host that share a face at
/// rest with their posed centres within 1.25 voxels; no vertex goes more
/// than the floor's give below the floor; and the largest turn of a part
/// with no joint cap is reported.
#[test]
fn moving_parts_keep_contact_and_the_floor_holds_in_every_frame() {
    let mut frames = 0;
    let mut capless_turn: f64 = 0.0;
    for FrameCase {
        label,
        model,
        shape,
        ..
    } in frame_cases()
    {
        let ext = extension(&model);
        // Each moving part's pairs, from the voxels.
        let mut pairs: Vec<(usize, usize, Vec<[V3; 2]>, bool)> = Vec::new();
        for (i, part) in ext.anatomy.iter().enumerate() {
            if !part.moving || part.detached {
                continue;
            }
            let host = shape.hosts[i].expect("a moving part has a host");
            let mut list = Vec::new();
            for &(v, p) in &shape.voxels {
                if p != i {
                    continue;
                }
                for d in [
                    [1, 0, 0],
                    [-1, 0, 0],
                    [0, 1, 0],
                    [0, -1, 0],
                    [0, 0, 1],
                    [0, 0, -1],
                ] {
                    let w = step(v, d);
                    if shape.at(w) == Some(host) {
                        list.push([centre(&model, v), centre(&model, w)]);
                    }
                }
            }
            let capped = !ext.caps_omitted.contains(&i);
            pairs.push((i, ext.anatomy[host].bone, list, capped));
        }
        for mood in MOODS {
            for script in frame_scripts() {
                let actor = script.actor(&model, mood);
                for t in script.frames(&model) {
                    let pose = actor.evaluate(t);
                    frames += 1;
                    let skins = skins(&model, &pose);
                    for (i, host_bone, list, capped) in &pairs {
                        let bone = ext.anatomy[*i].bone;
                        let near = list.iter().any(|[a, b]| {
                            let (p, q) =
                                (m_apply(&skins[bone], *a), m_apply(&skins[*host_bone], *b));
                            length([p[0] - q[0], p[1] - q[1], p[2] - q[2]]) <= 1.25 * VOXEL + 1e-12
                        });
                        assert!(
                            near,
                            "{label} {mood:?} {} at {t}: {} loses its host",
                            script.name(),
                            ext.anatomy[*i].name
                        );
                        if !capped {
                            capless_turn = capless_turn.max(turn(&local(&model, &pose, bone)));
                        }
                    }
                    let low = lowest(&model, &pose);
                    assert!(
                        low >= -FLOOR_GIVE,
                        "{label} {mood:?} {} at {t}: a vertex at {low}",
                        script.name()
                    );
                }
            }
        }
    }
    println!("frames checked: {frames}; largest turn of a part with no joint cap: {capless_turn:.1} degrees");
}

/// In every frame of every script, the face set shown changes only where
/// both frames show the eyes shut, and the face slot shows exactly one
/// texture: the face set's, as drawn or blinking.
#[test]
fn the_face_shows_one_set_and_changes_only_under_a_blink() {
    for case in frame_cases().into_iter().take(6) {
        let label = &case.label;
        let model = pixel_critters::build_with(
            &case.genome,
            case.version,
            BuildOptions::default().with_texture_px(64),
        );
        let mut slots: Vec<u32> = model
            .parts
            .iter()
            .map(|p| p.face_slot)
            .filter(|&s| s != NO_FACE)
            .collect();
        slots.sort_unstable();
        slots.dedup();
        if slots.is_empty() {
            continue;
        }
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
                            "{label} {mood:?} {} at {t}: slot {slot}",
                            script.name()
                        );
                    }
                    if let Some(before) = &last {
                        if before.face != pose.face {
                            assert!(
                                before.blink >= SHUT && pose.blink >= SHUT,
                                "{label} {mood:?} {}: the face changes at {t} with the eyes open",
                                script.name()
                            );
                        }
                    }
                    last = Some(pose);
                }
            }
        }
    }
}

/// Each reaction's channel is nonzero at its peak and nowhere larger; the
/// peaks are reported.
#[test]
fn each_reactions_channel_is_largest_at_its_peak() {
    for FrameCase { label, model, .. } in frame_cases().into_iter().take(4) {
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
