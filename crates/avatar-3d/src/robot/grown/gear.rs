//! Grown running gear: legs and feet, wheels, tracks, treads and nozzles.

use std::f64::consts::PI;

use avatar_small_robots::layout::{
    Frame, GrownCarriage, GrownFoot, GrownGear, GrownLayout, GrownLeg, Stem, SupportLayout,
};
use avatar_svg::wild::math::{cos, sin};

use super::anchor::{room, strut};
use super::shapes::{
    self, ball, bolt, boss, brick, coil, lathed, plate, profile, ribbed, simplified, standing,
    stem_ending, steps, Mouth, SIDES, STRAY, THIN_SIDES,
};
use crate::mesh::{self, Axis, LimbEnd, Mesh};
use crate::robot::build::{Builder, NewPart, SkinSpec};
use crate::robot::gear::label;
use crate::robot::solids::{
    add, dot, from_drawing, merge, or_ball, scale, sub, transform, unit, Affine, V3,
};

/// How much thicker legs, axles and posts are to each side than their
/// lines, in robot units: some of the weight their 2D ink gives them.
const LEG_INK: f64 = 1.2;
/// How far lugs stand out of a tyre or a belt.
const LUG: f64 = 0.8;
/// The most lugs one tyre or belt has; more would only blur into a texture.
const MOST_LUGS: usize = 32;
/// How far a wheel's hub stands out of its tyre's face, its cap out of the
/// hub, and its spokes too.
const HUB: f64 = 1.2;
const CAP: f64 = 1.3;
const SPOKE: f64 = 1.1;

/// The most a wheel turned to face the front may be wide to each side, as a
/// share of its radius: wider, it is a barrel.
const WIDEST: f64 = 0.62;

const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];

/// The box of a 2D outline: left, top, right, bottom.
fn bounds(points: &[[f64; 2]]) -> [f64; 4] {
    points.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[x0, y0, x1, y1], p| [x0.min(p[0]), y0.min(p[1]), x1.max(p[0]), y1.max(p[1])],
    )
}

/// How far the top corners of a box-like outline are rounded, measured along
/// its top edge.
fn corner(points: &[[f64; 2]]) -> f64 {
    let [x0, y0, ..] = bounds(points);
    points
        .iter()
        .filter(|p| p[1] - y0 < 1e-6)
        .map(|p| p[0] - x0)
        .fold(f64::INFINITY, f64::min)
        .max(0.0)
}

/// The right half of an outline standing on the ground as (distance from its
/// middle, height) from its base up.
fn right_side(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let [x0, _, x1, _] = bounds(points);
    let x = 0.5 * (x0 + x1);
    let mut side: Vec<[f64; 2]> = points
        .iter()
        .filter(|p| p[0] - x > 1e-6)
        .map(|p| [p[0] - x, -p[1]])
        .collect();
    side.sort_by(|a, b| a[1].total_cmp(&b[1]));
    simplified(&side, STRAY)
}

/// A slab with rounded edges lying on the floor, `half` its half extents
/// along x and z and `height` tall, its edges rounded by `round`.
fn slab(half: [f64; 2], height: f64, round: f64) -> Mesh {
    let [hx, hz] = half;
    let c = (1.5 * round).clamp(0.8, 0.7 * hx.min(hz));
    let mut plan = Vec::new();
    for (sx, sz, start) in [
        (1.0, 1.0, 0.0),
        (-1.0, 1.0, 0.5),
        (-1.0, -1.0, 1.0),
        (1.0, -1.0, 1.5),
    ] {
        for k in 0..=3 {
            let a = PI * (start + f64::from(k) / 6.0);
            plan.push([sx * (hx - c) + c * cos(a), sz * (hz - c) + c * sin(a)]);
        }
    }
    // The plan's y becomes depth toward the back, and its thickness height.
    let lying = Affine {
        m: [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
        t: [0.0, 0.5 * height, 0.0],
    };
    transform(plate(&plan, height, round.min(0.45 * height)), &lying)
}

/// Moves several meshes of one piece together so that their lowest point is
/// on the floor.
fn grounded_together(meshes: &mut [(usize, &'static str, Mesh)]) {
    let low = meshes
        .iter()
        .flat_map(|(_, _, m)| m.positions.iter())
        .map(|p| p[1])
        .fold(f64::INFINITY, f64::min);
    for (_, _, m) in meshes.iter_mut() {
        for p in &mut m.positions {
            p[1] = (p[1] - low) + 0.0;
        }
    }
}

/// Half the width of a wheel turned to face the front, by the wheel-width
/// trait and the wheel's own.
fn disc_half(b: &Builder, tyre_width: f64) -> f64 {
    b.depth.wheel_width * b.body_half_depth() * tyre_width
}

/// How far in front of the robot's middle an arm must be at a point of the
/// upper body's drawing to pass in front of the gear instead of through it,
/// or `None` where there is nothing to pass. `thick` is the arm's half
/// thickness there.
pub fn front_of(b: &Builder, g: &GrownLayout, [x, y]: [f64; 2], thick: f64) -> Option<f64> {
    // The height over the floor.
    let height = -(y + b.oy(Frame::UpperBody));
    match &g.gear {
        GrownGear::Discs {
            tyres, tyre_width, ..
        } => tyres.iter().find_map(|t| {
            let d = [x - t.centre[0], height + t.centre[1]];
            let reach = t.radius + thick;
            let half = disc_half(b, *tyre_width).min(WIDEST * t.radius);
            (d[0] * d[0] + d[1] * d[1] < reach * reach).then_some(half + HUB + CAP + thick)
        }),
        GrownGear::Wheels { tyres, .. } => tyres.iter().find_map(|t| {
            let r = t.profile.iter().map(|p| p[1]).fold(0.0, f64::max);
            let half = t.profile.iter().map(|p| p[0].abs()).fold(0.0, f64::max);
            let up = height + t.base[1];
            let beside = (x - t.base[0]).abs() >= half + thick;
            let out = (r + thick) * (r + thick) - up * up;
            (!beside && out > 0.0).then(|| out.sqrt())
        }),
        GrownGear::Track { belt, .. } => {
            let [x0, y0, x1, _] = bounds(belt);
            let over = x > x0 - thick && x < x1 + thick && height < thick - y0;
            over.then(|| 0.5 * track_width(b) + 1.4 + CAP + thick)
        }
        _ => None,
    }
}

/// Builds the grown gear and returns the indices of the parts that touch the
/// floor at rest.
pub fn build(b: &mut Builder, g: &GrownLayout) -> Vec<usize> {
    let supports = b.layout.gear.supports.clone();
    match &g.gear {
        GrownGear::Legs(legs) => supports
            .iter()
            .zip(legs)
            .enumerate()
            .flat_map(|(i, (s, leg))| self::leg(b, i, supports.len(), s, leg))
            .collect(),
        GrownGear::Treads {
            carriage,
            pods,
            lug_gap,
            ..
        } => treads(b, &supports, carriage, pods, *lug_gap),
        GrownGear::Track {
            carriage,
            belt,
            inner,
            wheels,
            lug_gap,
            ..
        } => {
            let mut out = vec![track(b, &supports[0], carriage, [belt, inner], *lug_gap)];
            let width = track_width(b);
            let metal = b.mats.metal();
            for (i, (s, w)) in supports[1..].iter().zip(wheels).enumerate() {
                let c = b.at(Frame::Ground, w.centre, 0.0);
                let root = b.find("root");
                let bone = b.bone(format!("wheel.{i}"), Some(root), c);
                let half = 0.5 * width + 1.4;
                let mesh = merge(vec![
                    boss(c, Z, w.radius, half, 0.9),
                    boss(c, Z, 0.42 * w.radius, half + CAP, 0.9),
                ]);
                part(b, format!("wheel.{i}"), "wheel", s, metal, bone, mesh);
            }
            out.dedup();
            out
        }
        GrownGear::Wheels {
            carriage,
            tyres,
            hub,
            spokes,
            lug_gap,
            ..
        } => {
            carriage_part(b, &supports[0], carriage, None);
            let mut out = Vec::new();
            for (s, tyre) in supports.iter().zip(tyres) {
                let [lo, hi] = [0, 1].map(|k| {
                    let along = tyre.profile.iter().map(|p| p[0]);
                    if k == 0 {
                        along.fold(f64::INFINITY, f64::min)
                    } else {
                        along.fold(f64::NEG_INFINITY, f64::max)
                    }
                });
                let r = tyre.profile.iter().map(|p| p[1]).fold(0.0, f64::max);
                // The flat of the tread: where the tyre is at its widest.
                let flat = tyre
                    .profile
                    .iter()
                    .filter(|p| r - p[1] < 1e-6)
                    .map(|p| (p[0] - 0.5 * (lo + hi)).abs())
                    .fold(0.0, f64::max);
                let c = b.at(Frame::Ground, s.base, 0.0);
                let spec = Wheel {
                    centre: c,
                    axis: X,
                    radius: r,
                    half: 0.5 * (hi - lo),
                    round: 0.5 * (hi - lo) - flat,
                    hub: *hub,
                    face: Face::Spokes(spokes.0, spokes.1),
                    lug_gap: Some(*lug_gap),
                };
                out.push(wheel(b, s, &spec));
            }
            out
        }
        GrownGear::Discs {
            carriage,
            tyres,
            hub,
            holes,
            tyre_width,
            ..
        } => {
            carriage_part(b, &supports[0], carriage, None);
            let half = disc_half(b, *tyre_width).min(WIDEST * tyres[0].radius);
            let mut out = Vec::new();
            for ((s, tyre), holes) in supports.iter().zip(tyres).zip(holes) {
                let spec = Wheel {
                    centre: b.at(Frame::Ground, tyre.centre, 0.0),
                    axis: Z,
                    radius: tyre.radius,
                    half,
                    round: (0.3 * half).min(0.2 * tyre.radius),
                    hub: *hub,
                    face: Face::Holes(
                        holes
                            .iter()
                            .map(|h| (b.at(Frame::Ground, h.centre, 0.0), h.radius))
                            .collect(),
                    ),
                    lug_gap: None,
                };
                out.push(wheel(b, s, &spec));
            }
            out
        }
        GrownGear::Mono {
            tyre,
            hub,
            fork,
            bolt,
            tyre_width,
            ..
        } => {
            let s = &supports[0];
            let half = (0.7 * disc_half(b, *tyre_width)).min(WIDEST * tyre.radius);
            let c = b.at(Frame::Ground, tyre.centre, 0.0);
            let spec = Wheel {
                centre: c,
                axis: Z,
                radius: tyre.radius,
                half,
                round: (0.3 * half).min(0.2 * tyre.radius),
                hub: *hub,
                face: Face::Plain,
                lug_gap: None,
            };
            let out = vec![wheel(b, s, &spec)];
            // The fork holds the wheel in front and behind.
            let thick = fork[0].half_widths[0] + 0.5 * LEG_INK;
            let z = half + HUB + CAP + 0.6 * thick;
            let mut parts: Vec<Mesh> = [z, -z]
                .into_iter()
                .flat_map(|z| fork.iter().map(move |prong| (z, prong)))
                .map(|(z, prong)| shapes::stem(prong, 0.5 * LEG_INK, |p| b.at(Frame::Ground, p, z)))
                .collect();
            parts.push(boss(c, Z, *bolt, z + thick + 0.9, 1.0));
            let (metal, root) = (b.mats.metal(), b.find("root"));
            part(b, "fork".into(), "fork", s, metal, root, merge(parts));
            out
        }
        GrownGear::Ball {
            ball,
            band,
            painted,
            bar,
            ..
        } => {
            vec![rolling_ball(b, &supports[0], ball, band, *painted, bar)]
        }
        GrownGear::Hover { .. } => {
            hover(b, &supports[0], &g.gear);
            Vec::new()
        }
        // Every kind of gear the 2D type grows is handled above.
        _ => Vec::new(),
    }
}

fn part(
    b: &mut Builder,
    name: String,
    role: &'static str,
    s: &SupportLayout,
    material: usize,
    bone: usize,
    mesh: Mesh,
) -> usize {
    let entry = ("gear", b.layout.gear.kind);
    b.rigid(
        name, entry, role, s.class, s.frame, s.base, material, bone, mesh,
    )
}

/// The middle of a line's x, whichever of its ends comes first.
fn on_line(p: [f64; 2], a: [f64; 2], c: [f64; 2]) -> f64 {
    let d = [c[0] - a[0], c[1] - a[1]];
    let l = d[0] * d[0] + d[1] * d[1];
    if l < 1e-9 {
        return 0.0;
    }
    (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0)
}

/// Weights for a leg between the hull and the floor: `top` follows the hull
/// on the body's bone and the `ankle` stands on the leg's own, and what is
/// between them blends the two evenly along the leg. So a hull that sinks,
/// rises or tilts keeps the leg's top where it was in it, and the foot stays
/// where it stands, as in the drawing.
fn between(mesh: &Mesh, top: V3, ankle: V3, [body, leg]: [usize; 2]) -> SkinSpec {
    let d = sub(ankle, top);
    let long = dot(d, d).max(1e-9);
    let down = mesh.positions.iter().map(|p| {
        let t = (dot(sub(*p, top), d) / long).clamp(0.0, 1.0);
        [1.0 - t, t, 0.0, 0.0]
    });
    let weights: Vec<[f64; 4]> = down.collect();
    SkinSpec::Skinned(
        vec![[body as u32, leg as u32, 0, 0]; weights.len()],
        weights,
    )
}

/// One leg and its foot: the foot's parts, which touch the floor.
fn leg(b: &mut Builder, i: usize, count: usize, s: &SupportLayout, g: &GrownLeg) -> Vec<usize> {
    let kind = b.layout.gear.kind;
    let shape = b.layout.gear.shape.clone();
    let x = label(s, i, &shape);
    let depth = 2.0 * b.body_half_depth();
    // How far in front of the middle a leg starts and stands. Pairs of
    // splayed legs and hoses spread from front to back, their feet wider
    // than their hips; a tripod stands on two feet in front and one behind.
    let [zh, zf] = match kind {
        "quad" | "hexa" | "hoses" => {
            let pairs = count.div_ceil(2);
            let z = 0.28 * depth * (1.0 - 2.0 * (i / 2) as f64 / (pairs.max(2) - 1) as f64);
            [z, 1.55 * z]
        }
        "tripod" if s.class.ends_with("-c") => [-0.18 * depth, -0.42 * depth],
        "tripod" => [0.1 * depth, 0.24 * depth],
        _ => [0.0, 0.0],
    };
    let hip = s.base;
    let end = s.end.unwrap_or(hip);
    // The thigh's round top is hidden in the drawing, by the hull in front
    // of it. Round hulls and those that taper are not as deep at the hip as
    // in their middle, so the leg starts nearer to the middle there.
    let thigh = g
        .parts
        .iter()
        .map(|(line, _)| line)
        .chain(g.hose.iter().map(|(line, _)| line))
        .find(|line| near(line.points[0], hip))
        .map(|line| line.half_widths[0] + LEG_INK);
    let at = b.at(s.frame, hip, 0.0);
    let zh = match thigh.and_then(|r| room(b, [at[0], at[1]], r)) {
        Some([back, front]) if back <= front => zh.clamp(back, front),
        Some([back, front]) => 0.5 * (back + front),
        None => zh,
    };
    let place = |b: &Builder, p: [f64; 2]| b.at(s.frame, p, zh + (zf - zh) * on_line(p, hip, end));
    let root = b.find("root");
    let name = if kind == "pogo" {
        "spring.0".to_owned()
    } else {
        format!("leg.{x}")
    };
    let bone = b.bone(name, Some(root), place(b, hip));
    let metal = b.mats.metal();
    // Legs in fours and sixes stand close together, and every triangle of
    // one is drawn four or six times.
    let sides = if count >= 4 { THIN_SIDES } else { SIDES };
    let mut bare = Vec::new();
    let mut painted = Vec::new();
    for (line, paint) in &g.parts {
        let last = line.points.len() - 1;
        let stands = near(line.points[last], end);
        let mesh = if stands {
            on_foot(b, line, foot_height(&g.foot), sides, &place)
        } else {
            stem_ending(line, LEG_INK, [LimbEnd::Round; 2], sides, |p| place(b, p))
        };
        let list = if *paint { &mut painted } else { &mut bare };
        list.push(mesh);
        // A piston's cylinder ends in a collar.
        if kind == "piston" && *paint {
            let (a, c) = (place(b, line.points[0]), place(b, line.points[last]));
            let r = line.half_widths[last] + LEG_INK + 0.7;
            bare.push(boss(c, sub(c, a), r, 1.9, 0.9));
        }
    }
    // The hip may stand beside its hull.
    bare.extend(thigh.and_then(|r| strut(b, place(b, hip), r)));
    if let Some(knee) = &g.knee {
        let c = place(b, knee.centre);
        let limb = g
            .parts
            .iter()
            .flat_map(|(line, _)| line.half_widths.iter())
            .copied()
            .fold(0.0, f64::max);
        let at = add(from_drawing(b.oy(s.frame)).t, [0.0, 0.0, c[2]]);
        let frame = Affine {
            t: at,
            ..from_drawing(0.0)
        };
        bare.push(transform(
            bolt(knee, 0.5 * LEG_INK, limb + LEG_INK + 0.7),
            &frame,
        ));
    }
    if let Some(spring) = &g.spring {
        bare.push(coil(spring, 0.4, |p| {
            let mut q = place(b, p);
            q[1] = q[1].max(spring.half_width + 0.6);
            q
        }));
    }
    let mut hose = None;
    if let Some((line, ribs)) = &g.hose {
        hose = Some(ribbed(line, 0.5 * LEG_INK, *ribs, |p| {
            let mut q = place(b, p);
            q[1] = q[1].max(line.half_widths[0] + 0.5 * LEG_INK + 0.2);
            q
        }));
    }
    // Four or six legs splayed from the edges of the hull would show their
    // tops beside it in the moods that sink or tilt it.
    let ends = matches!(kind, "quad" | "hexa").then(|| {
        let bones = [b.find("body"), bone];
        (place(b, hip), place(b, end), bones)
    });
    let put = |b: &mut Builder, name: String, material: usize, mesh: Mesh| {
        let skin = match ends {
            Some((top, ankle, bones)) => between(&mesh, top, ankle, bones),
            None => SkinSpec::Rigid(bone),
        };
        b.add(NewPart {
            name,
            entry: ("gear", kind),
            role: "leg",
            class: s.class,
            frame: s.frame,
            placement: s.base,
            material,
            mesh,
            skin,
        });
    };
    if !bare.is_empty() {
        let name = match hose {
            Some(_) => format!("leg.{x}.hip"),
            None => format!("leg.{x}"),
        };
        put(b, name, metal, merge(bare));
    }
    if !painted.is_empty() {
        let paint = b.mats.paint();
        put(b, format!("leg.{x}.shell"), paint, merge(painted));
    }
    if let Some(mesh) = hose {
        let material = match &shape {
            avatar_small_robots::layout::GearShape::Hoses { mat, .. } => {
                b.mats.named("hose", mat.base, Some(mat.line))
            }
            _ => metal,
        };
        part(b, format!("leg.{x}"), "leg", s, material, bone, mesh);
    }
    let Some(foot) = s.foot else {
        return Vec::new();
    };
    let ankle = place(b, end);
    let foot_bone = b.bone(format!("foot.{x}"), Some(bone), ankle);
    let mut meshes = foot_meshes(b, &g.foot, [ankle[0], 0.0, ankle[2]]);
    grounded_together(&mut meshes);
    let mut standing_on = Vec::new();
    for (material, role, mesh) in meshes {
        // Only what reaches the floor stands on it.
        let stands = mesh.positions.iter().any(|p| p[1] <= 1e-9);
        let name = if role == "foot" {
            format!("foot.{x}")
        } else {
            format!("foot.{x}.{role}")
        };
        let index = b.rigid(
            name,
            ("foot", foot.kind),
            role,
            s.class,
            Frame::Ground,
            foot.sole,
            material,
            foot_bone,
            mesh,
        );
        if stands {
            standing_on.push(index);
        }
    }
    standing_on
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// How high a foot is, in robot units.
fn foot_height(foot: &GrownFoot) -> f64 {
    match foot {
        GrownFoot::Dome(outline)
        | GrownFoot::Block(outline)
        | GrownFoot::Pad(outline, _)
        | GrownFoot::Sucker(outline) => {
            let [_, y0, _, y1] = bounds(outline);
            y1 - y0
        }
        GrownFoot::Toes(_, joint) => joint.radius - joint.centre[1],
        GrownFoot::Ball(d) | GrownFoot::Roller(d, _) => 2.0 * d.radius,
        _ => 0.0,
    }
}

/// The last part of a leg, which goes `height` high into its foot. Into a
/// high foot it goes cut square, a little way down; in a low one, such as
/// the pad of a splayed leg, it stands with a round end as in a socket.
/// Neither reaches below the floor.
fn on_foot(
    b: &Builder,
    line: &Stem,
    height: f64,
    sides: u32,
    place: &impl Fn(&Builder, [f64; 2]) -> V3,
) -> Mesh {
    let last = line.points.len() - 1;
    let (a, c) = (place(b, line.points[last - 1]), place(b, line.points[last]));
    let r = line.half_widths[last] + LEG_INK;
    let d = unit(sub(a, c));
    // How far the rim hangs below the middle of a square cut.
    let hang = r * (1.0 - d[1] * d[1]).max(0.0).sqrt() + 0.3;
    let (level, end) = if height < 1.8 * r || height - 1.5 < hang {
        (r + 0.15, LimbEnd::Round)
    } else {
        (c[1].min(height - 1.5).max(hang), LimbEnd::Flat)
    };
    let up = if d[1] > 0.2 {
        (level - c[1]) / d[1]
    } else {
        0.0
    };
    let whole = dot(sub(a, c), sub(a, c)).sqrt();
    let tip = add(c, scale(d, up.min(0.9 * whole)));
    stem_ending(line, LEG_INK, [LimbEnd::Round, end], sides, |p| {
        if near(p, line.points[last]) {
            tip
        } else {
            place(b, p)
        }
    })
}

/// A foot around the point `at` on the floor, its depth its width times the
/// foot-length trait: each mesh with its material and role.
fn foot_meshes(b: &mut Builder, foot: &GrownFoot, at: V3) -> Vec<(usize, &'static str, Mesh)> {
    let long = b.depth.foot_length;
    let there = Affine::translate(at);
    match foot {
        GrownFoot::Dome(outline) => {
            let mut points = right_side(outline);
            points.insert(0, [0.0, 0.0]);
            let top = points[points.len() - 1];
            points[0] = [0.0, points[1][1]];
            if top[0] > 0.0 {
                points.push([0.0, top[1]]);
            }
            let dome = lathed(&points, [0.0; 3], Y);
            let deep = Affine::scale([1.0, 1.0, long]).then(there);
            vec![(b.mats.metal(), "foot", transform(dome, &deep))]
        }
        GrownFoot::Block(outline) | GrownFoot::Pad(outline, _) => {
            let [x0, y0, x1, y1] = bounds(outline);
            let (half, height) = (0.5 * (x1 - x0), y1 - y0);
            let round = corner(outline).min(0.45 * height);
            let body = transform(slab([half, half * long], height, round), &there);
            match foot {
                GrownFoot::Pad(_, Some(_)) => {
                    // A rubber sole under the pad, a little wider than it.
                    let sole = slab([half + 0.5, half * long + 0.5], 3.0, 1.0);
                    let raised = Affine::translate([0.0, 1.2, 0.0]);
                    vec![
                        (b.mats.metal(), "foot", transform(body, &raised)),
                        (b.mats.rubber(), "sole", transform(sole, &there)),
                    ]
                }
                GrownFoot::Pad(..) => vec![(b.mats.metal(), "foot", body)],
                _ => vec![(b.mats.paint(), "foot", body)],
            }
        }
        GrownFoot::Sucker(outline) => {
            let side = right_side(outline);
            let (rim, top) = (side[0], side[side.len() - 1]);
            let mut points = vec![
                [0.0, 0.4 * top[1]],
                [0.5 * rim[0], 0.3 * top[1]],
                [rim[0] - 1.0, rim[1]],
            ];
            points.extend(side);
            points.push([0.0, top[1]]);
            let cup = lathed(&points, [0.0; 3], Y);
            vec![(b.mats.rubber(), "foot", transform(cup, &there))]
        }
        GrownFoot::Toes(lines, joint) => {
            let toes = &lines[0];
            let r = toes.half_widths[0] + 0.3;
            let half = 0.5 * (toes.points[2][0] - toes.points[0][0]);
            let top = [0.0, -joint.centre[1], 0.0];
            let reach = half * long;
            // Two toes to the sides, one forward and a heel behind.
            let mut parts: Vec<Mesh> = [
                [-half, 0.35 * reach],
                [half, 0.35 * reach],
                [0.0, reach],
                [0.0, -0.7 * reach],
            ]
            .into_iter()
            .map(|[x, z]| {
                let bend = [0.72 * x, 0.55 * top[1] + 0.45 * r, 0.72 * z];
                shapes::limb(&[top, bend, [x, r, z]], &[r; 3], [LimbEnd::Round; 2])
            })
            .collect();
            parts.push(ball(top, joint.radius + 0.4));
            vec![(b.mats.metal(), "foot", transform(merge(parts), &there))]
        }
        GrownFoot::Ball(d) => {
            let c = add(at, [0.0, d.radius, 0.0]);
            vec![(b.mats.metal(), "foot", ball(c, d.radius))]
        }
        GrownFoot::Roller(d, hub) => {
            let c = add(at, [0.0, d.radius, 0.0]);
            let half = 0.62 * d.radius * long;
            vec![
                (b.mats.rubber(), "foot", boss(c, Z, d.radius, half, 1.6)),
                (b.mats.metal(), "hub", boss(c, Z, *hub, half + HUB, 0.9)),
            ]
        }
        // Every foot the 2D type grows is handled above.
        _ => Vec::new(),
    }
}

/// The axle, post and plate between the hull and what it rolls on, with
/// `more` of the same metal; nothing when there is none of it.
fn carriage_part(b: &mut Builder, s: &SupportLayout, g: &GrownCarriage, more: Option<Mesh>) {
    let mut parts: Vec<Mesh> = more.into_iter().collect();
    for line in [&g.axle, &g.post].into_iter().flatten() {
        parts.push(shapes::stem(line, 0.5 * LEG_INK, |p| {
            b.at(Frame::Ground, p, 0.0)
        }));
    }
    if let Some(outline) = &g.plate {
        let depth = 0.66 * track_width(b);
        parts.push(transform(plate(outline, depth, 1.4), &from_drawing(0.0)));
    }
    if !parts.is_empty() {
        let (metal, root) = (b.mats.metal(), b.find("root"));
        part(
            b,
            "carriage".into(),
            "carriage",
            s,
            metal,
            root,
            merge(parts),
        );
    }
}

/// What a wheel's face shows round its cap.
enum Face {
    Plain,
    /// This many ribs of this half-width from the cap to the rim.
    Spokes(u32, f64),
    /// Dark holes: each one's middle at the wheel's middle depth, and its
    /// radius.
    Holes(Vec<(V3, f64)>),
}

struct Wheel {
    centre: V3,
    axis: V3,
    radius: f64,
    /// Half its width.
    half: f64,
    /// How round the tyre's shoulders are.
    round: f64,
    hub: f64,
    face: Face,
    /// How far apart the lugs round its tread are, if it has any.
    lug_gap: Option<f64>,
}

/// A wheel on its own bone, a mesh for each of its materials; returns the
/// index of its tyre.
fn wheel(b: &mut Builder, s: &SupportLayout, w: &Wheel) -> usize {
    let x = if b.layout.gear.supports.len() == 1 {
        "M"
    } else if s.base[0] < 0.0 {
        "L"
    } else {
        "R"
    };
    let root = b.find("root");
    let bone = b.bone(format!("wheel.{x}"), Some(root), w.centre);
    let (c, a) = (w.centre, w.axis);
    // Two unit directions perpendicular to the axle and each other, the first down.
    let down = [0.0, -1.0, 0.0];
    let side = [a[2], 0.0, -a[0]];
    let around = |angle: f64, r: f64| {
        add(
            c,
            add(scale(down, r * cos(angle)), scale(side, r * sin(angle))),
        )
    };
    let mut tread = w.radius;
    let mut tyre = Vec::new();
    if let Some(gap) = w.lug_gap {
        tread -= LUG;
        let n = ((2.0 * PI * w.radius / gap).round() as usize).clamp(6, MOST_LUGS);
        for i in 0..n {
            let angle = 2.0 * PI * i as f64 / n as f64;
            let out = unit(sub(around(angle, 1.0), c));
            let run = unit(sub(around(angle + 0.5 * PI, 1.0), c));
            // The lug's own x runs along the axle, y out and z round.
            let frame = Affine {
                m: [0, 1, 2].map(|k| [a[k], out[k], run[k]]),
                t: around(angle, w.radius - 0.8),
            };
            let long = (w.half - 0.7 * w.round).max(0.4 * w.half);
            tyre.push(brick(frame, [long, 0.8, 0.9]));
        }
    }
    tyre.insert(0, boss(c, a, tread, w.half, w.round));
    let (rubber, metal) = (b.mats.rubber(), b.mats.metal());
    let index = part(
        b,
        format!("wheel.{x}"),
        "wheel",
        s,
        rubber,
        bone,
        standing(merge(tyre)),
    );
    let face = w.half + HUB;
    let mut hub = vec![
        boss(c, a, w.hub, face, 0.9),
        boss(c, a, 0.34 * w.hub, face + CAP, 0.9),
    ];
    let mut dark = Vec::new();
    match &w.face {
        Face::Plain => {}
        Face::Spokes(n, half) => {
            for i in 0..*n {
                let angle = 2.0 * PI * f64::from(i) / f64::from(*n);
                let out = unit(sub(around(angle, 1.0), c));
                let run = unit(sub(around(angle + 0.5 * PI, 1.0), c));
                let frame = Affine {
                    m: [0, 1, 2].map(|k| [a[k], out[k], run[k]]),
                    t: around(angle, 0.58 * w.hub),
                };
                hub.push(brick(frame, [face + SPOKE, 0.32 * w.hub, *half]));
            }
        }
        Face::Holes(holes) => {
            for (at, r) in holes {
                dark.push(boss(*at, a, *r, face + 0.12, 0.0));
            }
        }
    }
    part(
        b,
        format!("wheel.{x}.hub"),
        "hub",
        s,
        metal,
        bone,
        merge(hub),
    );
    if !dark.is_empty() {
        let material = b.mats.metal_dark();
        part(
            b,
            format!("wheel.{x}.holes"),
            "holes",
            s,
            material,
            bone,
            merge(dark),
        );
    }
    index
}

/// The points and outward directions every `gap` along a closed outline.
fn studs(outline: &[[f64; 2]], gap: f64) -> Vec<([f64; 2], [f64; 2])> {
    let n = outline.len();
    let edge = |i: usize| {
        let (a, c) = (outline[i], outline[(i + 1) % n]);
        let d = [c[0] - a[0], c[1] - a[1]];
        (a, d, (d[0] * d[0] + d[1] * d[1]).sqrt())
    };
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, c) = (outline[i], outline[(i + 1) % n]);
            a[0] * c[1] - c[0] * a[1]
        })
        .sum();
    let sign = if twice > 0.0 { 1.0 } else { -1.0 };
    let whole: f64 = (0..n).map(|i| edge(i).2).sum();
    let count = ((whole / gap).round() as usize).clamp(8, MOST_LUGS);
    let step = whole / count as f64;
    let mut out = Vec::with_capacity(count);
    let (mut walked, mut next) = (0.0, 0.5 * step);
    for i in 0..n {
        let (a, d, l) = edge(i);
        while l > 1e-9 && next <= walked + l && out.len() < count {
            let t = (next - walked) / l;
            out.push((
                [a[0] + t * d[0], a[1] + t * d[1]],
                [sign * d[1] / l, -sign * d[0] / l],
            ));
            next += step;
        }
        walked += l;
    }
    out
}

/// How wide a track's belt is and how long a tread pod is, along z.
fn track_width(b: &Builder) -> f64 {
    b.depth.tread_width * 2.0 * b.body_half_depth()
}

/// One track seen from the side: the belt round it, its lugs, and the dark
/// frame inside; returns the belt's index.
fn track(
    b: &mut Builder,
    s: &SupportLayout,
    carriage: &GrownCarriage,
    [outer, inner]: [&Vec<[f64; 2]>; 2],
    lug_gap: f64,
) -> usize {
    let width = track_width(b);
    let up = from_drawing(0.0);
    let [x0, y0, ..] = bounds(outer);
    let belt = mesh::loop_band(outer, inner, width);
    let mut rubber = vec![transform(
        or_ball(belt, [0.0, 0.5 * y0, 0.0], -0.5 * x0),
        &up,
    )];
    for (p, out) in studs(outer, lug_gap) {
        let out = [out[0], -out[1], 0.0];
        let frame = Affine {
            m: [0, 1, 2].map(|k| [Z[k], out[k], [-out[1], out[0], 0.0][k]]),
            t: up.apply([p[0], p[1], 0.0]),
        };
        rubber.push(brick(frame, [0.5 * width - 1.2, LUG, 1.1]));
    }
    let (material, root) = (b.mats.rubber(), b.find("root"));
    let index = part(
        b,
        "track".into(),
        "track",
        s,
        material,
        root,
        standing(merge(rubber)),
    );
    let mut loop_points = inner.clone();
    loop_points.dedup_by(|a, c| near(*a, *c));
    if near(loop_points[0], loop_points[loop_points.len() - 1]) {
        loop_points.pop();
    }
    let frame = plate(&loop_points, 0.8 * width, 0.4);
    let dark = b.mats.metal_dark();
    part(
        b,
        "track.frame".into(),
        "track-frame",
        s,
        dark,
        root,
        transform(frame, &up),
    );
    carriage_part(b, s, carriage, None);
    index
}

/// A stadium's outline, `half` its half-length and `r` its half-height.
fn stadium(half: f64, r: f64) -> Vec<[f64; 2]> {
    let straight = (half - r).max(0.05);
    let mut points = Vec::new();
    for (end, start) in [(straight, -0.5), (-straight, 0.5)] {
        for k in 0..=6 {
            let a = PI * (start + f64::from(k) / 6.0);
            points.push([end + r * cos(a), r * sin(a)]);
        }
    }
    points
}

/// Two track pods seen from their ends. Each is a rounded loop of rubber
/// with lugs across it, its road wheels showing on both sides; the pods are
/// one mesh a material, since nothing moves them apart.
fn treads(
    b: &mut Builder,
    supports: &[SupportLayout],
    carriage: &GrownCarriage,
    pods: &[Vec<[f64; 2]>; 2],
    lug_gap: f64,
) -> Vec<usize> {
    let long = track_width(b);
    let (mut rubber, mut metal, mut dark) = (Vec::new(), Vec::new(), Vec::new());
    for pod in pods {
        let [x0, y0, x1, y1] = bounds(pod);
        let (wide, r) = (x1 - x0, 0.5 * (y1 - y0) - LUG);
        let half = (0.5 * long).max(1.25 * r);
        let c = [0.5 * (x0 + x1), -0.5 * (y0 + y1), 0.0];
        // The side view's x runs along z, its thickness along x.
        let turned = Affine {
            m: [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
            t: c,
        };
        let loop_points = stadium(half, r);
        let round = corner(pod).min(0.3 * wide);
        rubber.push(transform(plate(&loop_points, wide, round), &turned));
        for (p, out) in studs(&loop_points, lug_gap) {
            let frame = Affine {
                m: [
                    [0.0, out[0], -out[1]],
                    [0.0, out[1], out[0]],
                    [1.0, 0.0, 0.0],
                ],
                t: [p[0], p[1], 0.0],
            };
            let lug = brick(frame, [0.5 * wide - 0.55 * round, LUG, 1.0]);
            rubber.push(transform(lug, &turned));
        }
        let inside = stadium(half - 0.42 * r, 0.58 * r);
        dark.push(transform(plate(&inside, wide + 0.8, 0.3), &turned));
        let reach = half - r;
        let count = if reach > 1.1 * r { 3 } else { 2 };
        for i in 0..count {
            let z = reach * (2.0 * f64::from(i) / f64::from(count - 1) - 1.0);
            let hub = add(c, [0.0, 0.0, z]);
            metal.push(boss(hub, X, 0.42 * r, 0.5 * wide + 1.3, 0.8));
        }
    }
    let (material, root) = (b.mats.rubber(), b.find("root"));
    let s = &supports[0];
    let index = part(
        b,
        "tread".into(),
        "tread",
        s,
        material,
        root,
        standing(merge(rubber)),
    );
    let material = b.mats.metal_dark();
    part(
        b,
        "tread.frame".into(),
        "track-frame",
        s,
        material,
        root,
        merge(dark),
    );
    carriage_part(b, s, carriage, Some(merge(metal)));
    vec![index]
}

/// A ball the robot balances on, the band round it and the collar it turns
/// in; returns the ball's index.
fn rolling_ball(
    b: &mut Builder,
    s: &SupportLayout,
    disc: &avatar_small_robots::layout::Disc,
    band: &Stem,
    painted: bool,
    bar: &Stem,
) -> usize {
    let c = b.at(Frame::Ground, disc.centre, 0.0);
    let r = disc.radius;
    let root = b.find("root");
    let bone = b.bone("wheel.M", Some(root), c);
    let metal = b.mats.metal();
    let mesh = or_ball(mesh::sphere(r, steps(r), steps(r) / 2), [0.0; 3], r);
    let index = part(
        b,
        "ball".into(),
        "wheel",
        s,
        metal,
        bone,
        transform(mesh, &Affine::translate(c)),
    );
    // The drawn band is the front of a circle round the ball: it lies in the
    // plane through the band's two ends and its middle on the ball's front.
    let on_ball = |p: [f64; 2]| {
        let (x, y) = (p[0] - disc.centre[0], disc.centre[1] - p[1]);
        [x, y, (r * r - x * x - y * y).max(0.0).sqrt()]
    };
    let (end, middle) = (
        on_ball(band.points[0]),
        on_ball(band.points[band.points.len() / 2]),
    );
    let axis = unit([0.0, middle[2] - end[2], end[1] - middle[1]]);
    let height = dot(axis, middle);
    let half = band.half_widths[0];
    let ring: Vec<[f64; 2]> = [-1.0, -0.34, 0.34, 1.0]
        .into_iter()
        .map(|k| {
            let y = height + k * half;
            [((r + 0.45) * (r + 0.45) - y * y).max(0.01).sqrt(), y]
        })
        .collect();
    let mut points = vec![[0.0, ring[0][1]]];
    points.extend(&ring);
    points.push([0.0, ring[3][1]]);
    let material = if painted {
        b.mats.accent()
    } else {
        b.mats.metal_dark()
    };
    part(
        b,
        "ball.band".into(),
        "band",
        s,
        material,
        bone,
        lathed(&points, c, axis),
    );
    let (a, d) = (bar.points[0], bar.points[1]);
    let top = b.at(
        Frame::Ground,
        [0.5 * (a[0] + d[0]), 0.5 * (a[1] + d[1])],
        0.0,
    );
    let wide = 0.5 * (d[0] - a[0]).abs() + bar.half_widths[0];
    let collar = boss(top, Y, wide, bar.half_widths[0] + 0.8, 1.6);
    part(b, "cup".into(), "cup", s, metal, root, collar);
    index
}

/// A nozzle with a flame, or an emitter with rings of light under it.
fn hover(b: &mut Builder, s: &SupportLayout, g: &GrownGear) {
    let GrownGear::Hover {
        nozzle,
        lip,
        flame,
        rings,
        ..
    } = g
    else {
        return;
    };
    let body = b.find("body");
    let frame = Frame::UpperBody;
    let mount = b.at(frame, nozzle.base, 0.0);
    let bone = b.bone("jet.0", Some(body), mount);
    let down = [0.0, -1.0, 0.0];
    let mut parts = vec![lathed(
        &profile(nozzle, 0.6, Mouth::Hollow(0.4)),
        mount,
        down,
    )];
    if let Some(lip) = lip {
        parts.push(lathed(&profile(lip, 0.4, Mouth::Hollow(0.8)), mount, down));
    }
    let metal = b.mats.metal();
    part(b, "nozzle".into(), "nozzle", s, metal, bone, merge(parts));
    let outlet = b.at(frame, s.end.unwrap_or(s.base), 0.0);
    let exhaust = b.bone("exhaust.0", Some(bone), outlet);
    let light = b.mats.flame();
    if let Some(flame) = flame {
        let mut points = profile(flame, 0.0, Mouth::Flat);
        // The flame ends a little above the floor.
        let reach = points.iter().map(|p| p[1]).fold(0.0, f64::max);
        let start = points[0][1];
        let room = mount[1] - 1.5;
        if reach > room && reach > start {
            let k = (room - start).max(1.0) / (reach - start);
            for p in &mut points {
                p[1] = start + (p[1] - start) * k;
            }
        }
        let mesh = lathed(&points, mount, down);
        part(b, "flame".into(), "flame", s, light, exhaust, mesh);
        return;
    }
    let circles: Vec<Mesh> = rings
        .iter()
        .map(|[y, half, _]| {
            let minor = 1.5_f64.min(0.4 * half);
            let ring = or_ball(
                mesh::torus(*half, minor, Axis::Y, steps(*half), 8),
                [0.0; 3],
                1.0,
            );
            let mut at = b.at(frame, [0.0, *y], 0.0);
            at[1] = at[1].max(minor + 0.5);
            transform(ring, &Affine::translate(at))
        })
        .collect();
    if !circles.is_empty() {
        part(b, "rings".into(), "ring", s, light, exhaust, merge(circles));
    }
}
