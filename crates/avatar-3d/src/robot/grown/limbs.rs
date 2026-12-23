//! Grown arms and hands.
//!
//! Each part of an arm is one round limb that swells and thins as its line
//! does, and the metal round it (the bolt at its joint, its bands, the ball
//! at the wrist) is one mesh more, so an arm of any build takes at most two
//! meshes a bone. The hand hangs on the wrist's bone, and every finger that
//! closes on the grip's, which narrows the hand across its middle: fingers
//! on either side of it, a thumb among them, close toward each other.

use avatar_small_robots::layout::{ArmLayout, Frame, GrownArm, GrownHand, GrownLayout, Stem};

use super::shapes::{self, bolt, boss, lathed, plate, profile, stem, Mouth};
use crate::mesh::{LimbEnd, Mesh};
use crate::robot::build::{Builder, NewPart, SkinSpec};
use crate::robot::fittings::tan_deg;
use crate::robot::limbs::ARM_INK;
use crate::robot::solids::{ball, dot, merge, mid, sub, transform, Affine, V3};

const SIDES: [&str; 2] = ["L", "R"];
/// How much thicker a finger is to each side than its line, in robot units:
/// less than an arm's allowance for its 2D ink, so that a hand stays fine.
const FINGER_INK: f64 = 0.8;

/// Where an arm's drawing lies: every point leans toward the viewer the
/// further below the shoulder it is, by the arm-tilt trait.
struct Place {
    /// Takes the arm's drawing (x, y down, z) to robot space, leaning.
    leaning: Affine,
    oy: f64,
}

impl Place {
    fn new(b: &Builder, arm: &ArmLayout) -> Self {
        let z0 = b.depth.shoulder_z * 2.0 * b.body_half_depth();
        let lean = tan_deg(b.depth.arm_tilt);
        let oy = b.oy(Frame::UpperBody);
        Self {
            leaning: Affine {
                m: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, lean, 1.0]],
                t: [0.0, -oy, z0 - arm.rest.shoulder[1] * lean],
            },
            oy,
        }
    }

    fn at(&self, [x, y]: [f64; 2]) -> V3 {
        self.leaning.apply([x, y, 0.0])
    }

    /// A drawing kept upright, its z = 0 at the depth of `p`.
    fn upright(&self, p: [f64; 2]) -> Affine {
        Affine {
            m: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
            t: [0.0, -self.oy, self.at(p)[2]],
        }
    }
}

/// Both arms.
pub fn arms(b: &mut Builder, g: &GrownLayout) {
    for (side, x) in SIDES.into_iter().enumerate() {
        let (Some(arm), Some(grown)) = (b.layout.arms[side], g.arms[side].as_ref()) else {
            continue;
        };
        let place = Place::new(b, &arm);
        let r = arm.rest;
        let body = b.find("body");
        let upper = b.bone(format!("upperarm.{x}"), Some(body), place.at(r.shoulder));
        let fore = b.bone(format!("forearm.{x}"), Some(upper), place.at(r.elbow));
        let wrist = b.bone(format!("wrist.{x}"), Some(fore), place.at(r.wrist));
        let grip = b.bone(format!("grip.{x}"), Some(wrist), place.at(r.wrist));
        let metal = b.mats.metal();
        // An arm of the same metal as its joints is one mesh with them.
        let shell = if arm.material.base == b.layout.palette.metal.base {
            metal
        } else {
            b.mats.named("arm", arm.material.base)
        };
        arm_parts(
            b,
            &arm,
            grown,
            x,
            [upper, fore, wrist],
            [shell, metal],
            &place,
        );
        hand(b, &arm, &grown.hand, x, [wrist, grip], &place);
    }
}

/// The bands round one part of an arm.
fn bands(list: &[Stem], place: &Place) -> Vec<Mesh> {
    list.iter()
        .map(|s| {
            let (a, c) = (place.at(s.points[0]), place.at(s.points[1]));
            let d = sub(c, a);
            // The drawing's short rod has round ends; a band is a ring as
            // wide as a little of them.
            let half = 0.5 * dot(d, d).sqrt() + 0.35 * s.half_widths[0];
            let radius = s.half_widths[0] + ARM_INK;
            boss(mid(a, c), d, radius, half, 0.9, 16)
        })
        .collect()
}

/// An arm's own parts: its shell and its metal, a mesh of each a bone.
fn arm_parts(
    b: &mut Builder,
    arm: &ArmLayout,
    g: &GrownArm,
    x: &str,
    [upper, fore, wrist]: [usize; 3],
    [shell, metal]: [usize; 2],
    place: &Place,
) {
    let r = arm.rest;
    let at = |p| place.at(p);
    // The half-depth of a joint: a little more than the thicker limb's.
    let thickest = |s: &Stem| s.half_widths.iter().copied().fold(0.0, f64::max) + ARM_INK;
    let joint = |s: &avatar_small_robots::layout::Bolt, half: f64| {
        transform(bolt(s, 0.5 * ARM_INK, half), &place.upright(s.centre))
    };
    let mut top = vec![joint(&g.shoulder, thickest(&g.upper) + 0.8)];
    top.extend(bands(&g.bands[0], place));
    let mut low = bands(&g.bands[1], place);
    if let Some(elbow) = &g.elbow {
        let lower = g.lower.as_ref().map_or(0.0, thickest);
        if g.sliding {
            // The collar a telescope slides out of turns about the arm.
            let d = sub(at(r.wrist), at(r.shoulder));
            top.push(boss(
                at(elbow.centre),
                d,
                elbow.radius + ARM_INK,
                2.4,
                1.0,
                16,
            ));
        } else {
            low.push(joint(elbow, thickest(&g.upper).max(lower) + 0.8));
        }
    }
    let wrist_ball = g
        .wrist
        .map(|w| ball(at(w.centre), w.radius + 0.5 * ARM_INK));
    let put = |b: &mut Builder, role: &'static str, material: usize, bone: usize, mesh: Mesh| {
        b.add(NewPart {
            name: format!("arm.{x}.{role}"),
            entry: ("arms", arm.kind),
            role,
            class: arm.class,
            frame: Frame::UpperBody,
            placement: r.shoulder,
            material,
            mesh,
            skin: SkinSpec::Rigid(bone),
        });
    };
    if arm.kind == "hose" {
        let points: Vec<V3> = g.upper.points.iter().map(|p| at(*p)).collect();
        let mesh = shapes::ribbed(&g.upper, ARM_INK, g.ribs, at);
        let skin = along(&mesh, &points, [upper, fore, wrist]);
        b.add(NewPart {
            name: format!("arm.{x}.hose-arm"),
            entry: ("arms", arm.kind),
            role: "hose-arm",
            class: arm.class,
            frame: Frame::UpperBody,
            placement: r.shoulder,
            material: shell,
            mesh,
            skin,
        });
        put(b, "shoulder", metal, upper, merge(top));
        return;
    }
    let whole = stem(&g.upper, ARM_INK, at);
    let Some(lower) = &g.lower else {
        // A stub is one part from the shoulder to the wrist.
        top.extend(wrist_ball);
        put(b, "stub-arm", shell, upper, whole);
        put(b, "shoulder", metal, upper, merge(top));
        return;
    };
    let forearm = stem(lower, ARM_INK, at);
    low.extend(wrist_ball);
    if shell == metal {
        top.push(whole);
        put(b, "arm-upper", metal, upper, merge(top));
    } else {
        put(b, "arm-upper", shell, upper, whole);
        put(b, "shoulder", metal, upper, merge(top));
    }
    if shell == metal || g.sliding {
        low.push(forearm);
        put(b, "arm-lower", metal, fore, merge(low));
    } else {
        put(b, "arm-lower", shell, fore, forearm);
        put(b, "elbow", metal, fore, merge(low));
    }
}

/// Weights for a hose along `points`: each vertex blends the three bones by
/// its place along the line, the first bone at the start, the second at the
/// middle and the third at the end.
fn along(mesh: &Mesh, points: &[V3], bones: [usize; 3]) -> SkinSpec {
    let n = points.len() - 1;
    let mut joints = Vec::with_capacity(mesh.positions.len());
    let mut weights = Vec::with_capacity(mesh.positions.len());
    for p in &mesh.positions {
        // The nearest place on the line, from 0 to 1.
        let (mut best, mut t) = (f64::INFINITY, 0.0);
        for (i, w) in points.windows(2).enumerate() {
            let d = sub(w[1], w[0]);
            let q = sub(*p, w[0]);
            let k = (dot(q, d) / dot(d, d)).clamp(0.0, 1.0);
            let e = sub(q, d.map(|v| v * k));
            if dot(e, e) < best {
                best = dot(e, e);
                t = (i as f64 + k) / n as f64;
            }
        }
        let (j, w) = if t <= 0.5 {
            ([bones[0], bones[1]], 2.0 * t)
        } else {
            ([bones[1], bones[2]], 2.0 * t - 1.0)
        };
        joints.push([j[0] as u32, j[1] as u32, 0, 0]);
        weights.push([1.0 - w, w, 0.0, 0.0]);
    }
    SkinSpec::Skinned(joints, weights)
}

/// A hand: what holds still on the wrist, and the fingers that close on the
/// grip.
fn hand(
    b: &mut Builder,
    arm: &ArmLayout,
    h: &GrownHand,
    x: &str,
    [wrist, grip]: [usize; 2],
    place: &Place,
) {
    let r = arm.rest;
    let hs = arm.hand_scale;
    let at = |p| place.at(p);
    let u = r.hand_dir;
    let toward = sub(at([r.wrist[0] + u[0], r.wrist[1] + u[1]]), at(r.wrist));
    let metal = b.mats.metal();
    let mut still = Vec::new();
    let mut closing = Vec::new();
    for f in &h.fingers {
        let list = if f.closes { &mut closing } else { &mut still };
        list.push(stem(&f.line, FINGER_INK, at));
        if let Some(knob) = f.knob {
            list.push(ball(at(knob.centre), knob.radius + 0.5 * FINGER_INK));
        }
    }
    // The fingers come out of a bar across the hand, unless a plate holds
    // them.
    if let ([a, c, ..], None) = (&h.fingers[..], &h.palm) {
        if a.closes {
            let thick = a.line.half_widths[0].max(c.line.half_widths[0]) + FINGER_INK;
            let bar = [at(a.line.points[0]), at(c.line.points[0])];
            still.push(shapes::limb(&bar, &[thick; 2], [LimbEnd::Round; 2]));
            let middle = mid(bar[0], bar[1]);
            still.push(shapes::limb(
                &[at(r.wrist), middle],
                &[1.1 * thick; 2],
                [LimbEnd::Round; 2],
            ));
        }
    }
    if let Some(handle) = &h.handle {
        still.push(stem(handle, FINGER_INK, at));
    }
    if let Some(ball_hand) = h.ball {
        still.push(ball(at(ball_hand.centre), ball_hand.radius + FINGER_INK));
    }
    let mut hand_metal = metal;
    if let Some(palm) = &h.palm {
        if let Some(cuff) = h.cuff {
            let depth = 7.6 * hs;
            still.push(transform(plate(palm, depth, 0.4 * depth), &place.leaning));
            still.push(transform(
                plate(&cuff_outline(cuff, r.wrist, u), depth + 1.6, 1.3),
                &place.leaning,
            ));
            if b.layout.palette.accent_kind == 3 {
                hand_metal = b.mats.rubber();
            }
        } else {
            let depth = 6.4 * hs;
            still.push(transform(plate(palm, depth, 1.1 * hs), &place.leaning));
        }
    }
    let put = |b: &mut Builder, role: &'static str, material, bone, parts: Vec<Mesh>| {
        if !parts.is_empty() {
            b.rigid(
                format!("hand.{x}.{role}"),
                ("hand", arm.hand),
                role,
                arm.class,
                Frame::UpperBody,
                r.wrist,
                material,
                bone,
                merge(parts),
            );
        }
    };
    put(b, "hand", hand_metal, wrist, still);
    put(b, "jaw", metal, grip, closing);
    if let Some((shoe, tips)) = &h.magnet {
        let red = b.mats.magnet();
        put(b, "hand", red, wrist, vec![stem(shoe, FINGER_INK, at)]);
        let bare = b.mats.magnet_tip();
        let caps = tips
            .iter()
            .map(|t| stem(t, FINGER_INK + 0.25, at))
            .collect();
        put(b, "hand-tip", bare, wrist, caps);
    }
    if let Some(cup) = &h.cup {
        let rubber = b.mats.rubber();
        let bowl = lathed(
            &profile(cup, 0.4, Mouth::Hollow(0.45)),
            at(cup.base),
            toward,
            shapes::TURNS,
        );
        put(b, "hand-cup", rubber, wrist, vec![bowl]);
    }
}

/// The outline of a mitt's cuff, a little wider than the mitt: from just
/// below the wrist to the seam `cuff`, for a hand pointing along `u`.
fn cuff_outline(cuff: [[f64; 2]; 2], wrist: [f64; 2], u: [f64; 2]) -> Vec<[f64; 2]> {
    let [a, c] = cuff;
    let m = [0.5 * (a[0] + c[0]), 0.5 * (a[1] + c[1])];
    let d = [0.5 * (c[0] - a[0]), 0.5 * (c[1] - a[1])];
    let half = (d[0] * d[0] + d[1] * d[1]).sqrt();
    let wide = d.map(|v| v * (half + 0.9) / half);
    let start = [wrist[0] + 0.5 * u[0], wrist[1] + 0.5 * u[1]];
    vec![
        [start[0] - 0.92 * wide[0], start[1] - 0.92 * wide[1]],
        [m[0] - wide[0], m[1] - wide[1]],
        [m[0] + wide[0], m[1] + wide[1]],
        [start[0] + 0.92 * wide[0], start[1] + 0.92 * wide[1]],
    ]
}
