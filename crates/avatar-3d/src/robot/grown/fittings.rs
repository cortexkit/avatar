//! Grown fittings: the neck, the masts, what is bolted to the head's sides,
//! and the cable or pipe behind.

use avatar_small_robots::layout::{
    BackLayout, Disc, Frame, GrownBack, GrownEnd, GrownLayout, GrownSide, MastLayout, Stem, Turned,
};

use super::shapes::{
    self, boss, brick, coil, lathed, plate, profile, simplified, stem, Mouth, STRAY, TURNS,
};
use crate::mesh::Mesh;
use crate::robot::build::{Builder, NewPart, SkinSpec};
use crate::robot::fittings::{blend, tan_deg};
use crate::robot::materials::LightKind;
use crate::robot::solids::{add, ball, dot, merge, mid, scale, sub, transform, unit, Affine, V3};

/// How much thicker a mast is to each side than its line, in robot units: a
/// little, because a 3D rod has no ink round it.
const MAST_INK: f64 = 0.35;
/// How much wider turned metal is than its profile, for the same reason.
const TURNED_INK: f64 = 0.4;
/// How deep and how wide to each side the grooves turned into a neck are.
const GROOVE: [f64; 2] = [0.9, 0.7];

/// A turned part's profile with grooves cut round it at `places` along it.
fn grooved(t: &Turned, places: &[f64]) -> Turned {
    let mut out = t.clone();
    let half_at = |along: f64| {
        t.profile
            .windows(2)
            .find(|w| along >= w[0][0] && along <= w[1][0])
            .map(|w| {
                let run = w[1][0] - w[0][0];
                let k = if run > 1e-9 {
                    (along - w[0][0]) / run
                } else {
                    0.0
                };
                w[0][1] + (w[1][1] - w[0][1]) * k
            })
    };
    let (Some(first), Some(last)) = (t.profile.first(), t.profile.last()) else {
        return out;
    };
    let mut points = simplified(&t.profile, STRAY);
    let [deep, wide] = GROOVE;
    for &at in places {
        let (lo, hi) = (at - 1.5 * wide, at + 1.5 * wide);
        let (Some(a), Some(b)) = (half_at(lo), half_at(hi)) else {
            continue;
        };
        if lo <= first[0] + 0.5 || hi >= last[0] - 0.5 {
            continue;
        }
        points.retain(|p| p[0] < lo || p[0] > hi);
        let i = points.partition_point(|p| p[0] < lo);
        let cut = [
            [lo, a],
            [at - 0.5 * wide, a - deep],
            [at + 0.5 * wide, b - deep],
            [hi, b],
        ];
        points.splice(i..i, cut);
    }
    out.profile = points;
    out
}

/// The neck.
pub fn neck(b: &mut Builder, g: &GrownLayout) {
    let (Some(neck), Some(n)) = (b.layout.joints.neck, &g.neck) else {
        return;
    };
    let (lo, hi) = (
        b.at(Frame::UpperBody, neck.base, 0.0),
        b.at(Frame::UpperBody, neck.end, 0.0),
    );
    if hi[1] - lo[1] < 1.0 {
        return;
    }
    let up = [0.0, 1.0, 0.0];
    let at = |b: &Builder, p| b.at(Frame::UpperBody, p, 0.0);
    let mut parts: Vec<Mesh> = Vec::new();
    for (i, stage) in n.stages.iter().enumerate() {
        let grooves: &[f64] = if i == 0 { &n.grooves } else { &[] };
        let turned = grooved(stage, grooves);
        let points = profile(&turned, TURNED_INK, Mouth::Flat);
        parts.push(lathed(&points, at(b, stage.base), up, 24));
    }
    for d in &n.balls {
        parts.push(ball(at(b, d.centre), d.radius + TURNED_INK));
    }
    if let Some(s) = &n.spring {
        parts.push(coil(s, MAST_INK, |p| at(b, p)));
    }
    if parts.is_empty() {
        return;
    }
    let mesh = merge(parts);
    let (neck_bone, head_bone) = (b.find("neck"), b.find("head"));
    // What bends follows both ends; the rest turns with the neck.
    let skin = if n.rubber || n.spring.is_some() || n.balls.len() > 1 {
        blend(&mesh, lo[1], hi[1], neck_bone, head_bone)
    } else {
        SkinSpec::Rigid(neck_bone)
    };
    let material = if n.rubber {
        b.mats.rubber()
    } else {
        b.mats.metal()
    };
    b.add(NewPart {
        name: "neck".into(),
        entry: ("neck", neck.kind),
        role: "neck",
        class: "rb-neck",
        frame: Frame::UpperBody,
        placement: neck.base,
        material,
        mesh,
        skin,
    });
}

/// The masts on the head, each on its own bone at its socket, leaning toward
/// or away from the viewer by the antenna-tilt trait.
pub fn masts(b: &mut Builder, g: &GrownLayout) {
    let masts: Vec<MastLayout> = b.layout.top.masts.clone();
    let top = b.layout.top.kind;
    let head = b.find("head");
    let lean = tan_deg(b.depth.antenna_tilt);
    for (i, (m, grown)) in masts.iter().zip(&g.masts).enumerate() {
        let base = m.rest.base;
        let root = b.at(Frame::Head, base, 0.0);
        let bone = b.bone(format!("antenna.{i}"), Some(head), root);
        let up_from = |p: [f64; 2]| (base[1] - p[1]) * lean;
        let at = |b: &Builder, p: [f64; 2]| b.at(Frame::Head, p, up_from(p));
        // A drawing direction, leaning as the mast does.
        let along = |d: [f64; 2]| unit([d[0], -d[1], -d[1] * lean]);
        let put = |b: &mut Builder,
                   entry: (&'static str, &'static str),
                   role: &'static str,
                   material: usize,
                   placement: [f64; 2],
                   mesh: Mesh| {
            b.rigid(
                format!("antenna.{i}.{role}"),
                entry,
                role,
                m.class,
                Frame::Head,
                placement,
                material,
                bone,
                mesh,
            );
        };
        let turn = |b: &Builder, t: &Turned, mouth: Mouth| {
            lathed(&profile(t, 0.0, mouth), at(b, t.base), along(t.axis), TURNS)
        };
        let sphere = |b: &Builder, d: &Disc| ball(at(b, d.centre), d.radius);
        let metal = b.mats.metal();
        // Everything of the mast that is metal is one mesh.
        let mut parts: Vec<Mesh> = Vec::new();
        if let Some(collar) = &grown.collar {
            let (lo, hi) = collar
                .iter()
                .fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| {
                    (
                        [lo[0].min(p[0]), lo[1].min(p[1])],
                        [hi[0].max(p[0]), hi[1].max(p[1])],
                    )
                });
            let middle = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
            let c = b.at(Frame::Head, middle, 0.0);
            let (r, half) = (0.5 * (hi[0] - lo[0]), 0.5 * (hi[1] - lo[1]));
            parts.push(boss(c, [0.0, 1.0, 0.0], r, half, 1.2, 16));
        }
        if let Some(line) = &grown.line {
            parts.push(stem(line, MAST_INK, |p| at(b, p)));
        }
        if let Some(s) = &grown.coil {
            parts.push(coil(s, MAST_INK, |p| at(b, p)));
        }
        let fitting = ("top", top);
        let tip = ("tip", m.tip.map_or("bare", |t| t.kind));
        let end = m.rest.end;
        let mut light: Option<(&'static str, &'static str, LightKind, Mesh, bool)> = None;
        match &grown.end {
            GrownEnd::Ball(d) => {
                light = Some(("tip", "lamp", LightKind::Lamp, sphere(b, d), true));
            }
            GrownEnd::Fork(prongs) => {
                let mesh = merge(
                    prongs
                        .iter()
                        .map(|p| stem(p, MAST_INK, |q| at(b, q)))
                        .collect(),
                );
                put(b, tip, "tip", metal, end, mesh);
            }
            GrownEnd::Arrow([a, point, c]) => {
                let (pa, pp, pc) = (at(b, *a), at(b, *point), at(b, *c));
                let foot = mid(pa, pc);
                let d = sub(pp, foot);
                let (long, wide) = (dot(d, d).sqrt(), 0.5 * dot(sub(pc, pa), sub(pc, pa)).sqrt());
                let head = lathed(
                    &[[0.0, 0.0], [wide - 0.8, 0.0], [wide, 0.7], [0.0, long]],
                    foot,
                    d,
                    16,
                );
                light = Some(("tip", "lamp", LightKind::Lamp, head, true));
            }
            GrownEnd::Ring(d, half) => {
                let minor = (half + MAST_INK).min(0.45 * d.radius);
                let ring = crate::robot::solids::or_ball(
                    crate::mesh::torus(d.radius, minor, crate::mesh::Axis::Z, 24, 8),
                    [0.0; 3],
                    d.radius,
                );
                parts.push(transform(ring, &Affine::translate(at(b, d.centre))));
            }
            GrownEnd::Dish(bowl, feed, lamp) => {
                // The bowl looks where the drawing's does and a little toward
                // the viewer.
                let c = at(b, bowl.base);
                let face = unit(add(along(bowl.axis), [0.0, 0.0, 0.45]));
                let shell = profile(bowl, 0.0, Mouth::Hollow(0.72));
                parts.push(lathed(&shell, c, face, 24));
                let out = |p: [f64; 2]| {
                    let d = [p[0] - bowl.base[0], p[1] - bowl.base[1]];
                    let k = d[0] * bowl.axis[0] + d[1] * bowl.axis[1];
                    add(c, scale(face, k))
                };
                parts.push(stem(feed, 0.2, out));
                let bulb = ball(out(lamp.centre), lamp.radius);
                light = Some(("lamp", "lamp", LightKind::Lamp, bulb, false));
            }
            GrownEnd::Bulb { socket, glass, .. } => {
                parts.push(turn(b, socket, Mouth::Flat));
                light = Some(("bulb", "bulb", LightKind::Bulb, sphere(b, glass), false));
            }
            GrownEnd::Beacon { dome, plate, .. } => {
                parts.push(turn(b, plate, Mouth::Flat));
                let mesh = turn(b, dome, Mouth::Flat);
                light = Some(("beacon", "beacon", LightKind::Beacon, mesh, false));
            }
            _ => {}
        }
        if !parts.is_empty() {
            put(b, fitting, "mast", metal, base, merge(parts));
        }
        if let Some((role, name, kind, mesh, at_tip)) = light {
            let material = b.mats.light(name, kind);
            let (entry, placement) = if at_tip { (tip, end) } else { (fitting, base) };
            put(b, entry, role, material, placement, mesh);
        }
    }
}

/// The fittings at the head's sides, at its middle depth.
pub fn sides(b: &mut Builder, g: &GrownLayout) {
    let fittings = b.layout.sides.fittings.clone();
    let head = b.find("head");
    let metal = b.mats.metal();
    for (f, grown) in fittings.iter().zip(&g.sides) {
        let s = f64::from(f.side);
        let out: V3 = [s, 0.0, 0.0];
        let name = if f.side < 0 { "side.L" } else { "side.R" };
        let at = |b: &Builder, p: [f64; 2]| b.at(Frame::Head, p, 0.0);
        let mut cap: Option<(usize, Mesh)> = None;
        let (material, mesh) = match grown {
            GrownSide::Bolts(stages) => (
                metal,
                merge(
                    stages
                        .iter()
                        .map(|t| {
                            let points = profile(t, TURNED_INK, Mouth::Flat);
                            lathed(&points, at(b, t.base), out, TURNS)
                        })
                        .collect(),
                ),
            ),
            GrownSide::Rod(rod, knob) => {
                cap = Some((b.mats.accent(), ball(at(b, knob.centre), knob.radius + 0.3)));
                (metal, stem(rod, MAST_INK, |p| at(b, p)))
            }
            GrownSide::Horn(horn, [_, glass]) => {
                let points = profile(horn, TURNED_INK, Mouth::Hollow(0.35));
                let mouth = horn.profile.iter().map(|p| p[0]).fold(0.0, f64::max);
                let c = add(at(b, horn.base), scale(out, mouth - 1.6));
                let r = glass.min(0.82 * horn.profile.iter().map(|p| p[1]).fold(0.0, f64::max));
                cap = Some((b.mats.glass(), boss(c, out, r, 0.8, 0.5, TURNS)));
                (metal, lathed(&points, at(b, horn.base), out, TURNS))
            }
            GrownSide::Knob(knob, slots) => {
                let points = profile(knob, 0.0, Mouth::Flat);
                let r = knob.profile.iter().map(|p| p[1]).fold(0.0, f64::max);
                let ends = [knob.profile[0][0], knob.profile[knob.profile.len() - 1][0]];
                let c = add(
                    at(b, knob.base),
                    scale(out, 0.5 * (ends[0] + ends[1]) + 0.4),
                );
                // Raised ribs round the knob, as many between the slots one
                // sees from the front as the drawing has, and as many more
                // round the rest of it.
                let n = 2 * slots.max(&1) + 4;
                let half = 0.5 * (ends[1] - ends[0]) - 1.8;
                let mut parts = vec![lathed(&points, at(b, knob.base), out, TURNS)];
                for i in 0..n {
                    use avatar_svg::wild::math::{cos, sin};
                    let a = 2.0 * std::f64::consts::PI * f64::from(i) / f64::from(n);
                    let (c1, s1) = (cos(a), sin(a));
                    let frame = Affine {
                        m: [[1.0, 0.0, 0.0], [0.0, c1, -s1], [0.0, s1, c1]],
                        t: add(c, scale([0.0, c1, s1], r)),
                    };
                    let width = (std::f64::consts::PI * r / f64::from(n) * 0.5).min(1.5);
                    parts.push(brick(frame, [half.max(0.8), 0.7, width]));
                }
                (metal, merge(parts))
            }
            GrownSide::Fin(outline) => (
                b.mats.paint(),
                transform(plate(outline, 3.4, 1.0), &b.drawing(Frame::Head)),
            ),
            _ => continue,
        };
        let entry = ("side", f.kind);
        let class = f.class;
        b.rigid(
            name,
            entry,
            "side",
            class,
            Frame::Head,
            f.mount,
            material,
            head,
            mesh,
        );
        if let Some((material, mesh)) = cap {
            let name = format!("{name}.cap");
            b.rigid(
                name,
                entry,
                "side-cap",
                class,
                Frame::Head,
                f.mount,
                material,
                head,
                mesh,
            );
        }
    }
}

/// The cable or exhaust pipe at the robot's back.
pub fn back(b: &mut Builder, g: &GrownLayout) {
    match (b.layout.back, &g.back) {
        (
            Some(BackLayout::Cable { class, rest, .. }),
            Some(GrownBack::Cable {
                line, plug, prongs, ..
            }),
        ) => cable(b, class, rest.base, line, plug, prongs),
        (Some(BackLayout::Pipe { class, base, .. }), Some(GrownBack::Pipe { line, cap, .. })) => {
            let head = b.find("head");
            let z = -b.head_half_depth * 0.5;
            let at = |b: &Builder, p: [f64; 2]| b.at(Frame::Head, p, z);
            let bone = b.bone("pipe", Some(head), at(b, base));
            let n = line.points.len();
            let (bend, end) = (at(b, line.points[n - 2]), at(b, line.points[n - 1]));
            let out = unit(sub(end, bend));
            let half = cap.half_widths[0] + 0.8;
            // The cap across the outlet is a collar with the outlet in it.
            let wide = {
                let d = sub(at(b, cap.points[1]), at(b, cap.points[0]));
                0.5 * dot(d, d).sqrt() + 0.3 * cap.half_widths[0]
            };
            let collar = [
                [0.0, -half],
                [wide - 0.9, -half],
                [wide, -half + 0.9],
                [wide, half - 0.7],
                [wide - 0.7, half],
                [0.72 * wide, half],
                [0.6 * wide, -0.4 * half],
                [0.0, -0.4 * half],
            ];
            let mesh = merge(vec![
                stem(line, 0.6, |p| at(b, p)),
                lathed(&collar, end, out, TURNS),
            ]);
            let metal = b.mats.metal();
            let entry = ("back", "pipe");
            b.rigid(
                "pipe",
                entry,
                "pipe",
                class,
                Frame::Head,
                base,
                metal,
                bone,
                mesh,
            );
        }
        _ => {}
    }
}

/// The cable from the hull to its plug on the ground.
fn cable(
    b: &mut Builder,
    class: &'static str,
    mount: [f64; 2],
    line: &Stem,
    plug: &Turned,
    prongs: &[Stem; 2],
) {
    let behind = -b.body_half_depth();
    let (body, root) = (b.find("body"), b.find("root"));
    let last = line.points.len() - 1;
    let radius = line.half_widths[0] + 0.5;
    let fat = plug.profile.iter().map(|p| p[1]).fold(0.0, f64::max) + 0.4;
    // The cable runs back from the hull as it runs out and down, and the
    // plug lies on the floor behind the robot's side.
    let tip_height = (-line.points[last][1]).max(fat);
    let points: Vec<V3> = line
        .points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let t = i as f64 / last as f64;
            let z = behind * (0.5 + 0.8 * t - 0.2 * t * t);
            let [x, y, z] = b.at(Frame::Ground, *p, z);
            // The last stretch rises to the middle of the plug.
            let rise = t * t * t * (tip_height + line.points[last][1]);
            [x, (y + rise).max(radius + 0.1), z]
        })
        .collect();
    let bone = b.bone("cable", Some(body), points[0]);
    let radii = vec![radius; points.len()];
    let mesh = shapes::limb(&points, &radii, [crate::mesh::LimbEnd::Round; 2]);
    let tip = points[last];
    let skin = blend(&mesh, points[0][1], tip[1], bone, root);
    let rubber = b.mats.rubber();
    let entry = ("back", "cable");
    b.add(NewPart {
        name: "cable".into(),
        entry,
        role: "cable",
        class,
        frame: Frame::Ground,
        placement: mount,
        material: rubber,
        mesh,
        skin,
    });
    // The plug lies flat, along the way the cable arrives.
    let mut out = sub(tip, points[last - 1]);
    out[1] = 0.0;
    let out = unit(out);
    let side = [-out[2], 0.0, out[0]];
    let accent = b.mats.accent();
    let body_mesh = lathed(&profile(plug, 0.4, Mouth::Flat), tip, out, 14);
    let placement = line.points[last];
    b.rigid(
        "cable.plug",
        entry,
        "plug",
        class,
        Frame::Ground,
        placement,
        accent,
        root,
        body_mesh,
    );
    let metal = b.mats.metal();
    // The prongs keep the drawing's places in the plug, side by side.
    let local = |p: [f64; 2]| {
        let d = [p[0] - plug.base[0], p[1] - plug.base[1]];
        let ahead = d[0] * plug.axis[0] + d[1] * plug.axis[1];
        let across = d[1] * plug.axis[0] - d[0] * plug.axis[1];
        add(tip, add(scale(out, ahead), scale(side, across)))
    };
    let pins = prongs.iter().map(|p| stem(p, 0.2, local)).collect();
    b.rigid(
        "cable.prongs",
        entry,
        "prongs",
        class,
        Frame::Ground,
        placement,
        metal,
        root,
        merge(pins),
    );
}

/// The waist plate of a stack, between its two segments.
pub fn waist(b: &mut Builder) {
    let Some(w) = b.layout.joints.waist else {
        return;
    };
    let body = b.find("body");
    let (lo, hi) = (
        b.at(Frame::UpperBody, w.base, 0.0),
        b.at(Frame::UpperBody, w.end, 0.0),
    );
    let half = 0.5 * (hi[1] - lo[1]);
    let mesh = boss(mid(lo, hi), [0.0, 1.0, 0.0], w.half_width, half, 1.4, 24);
    let metal = b.mats.metal();
    let entry = ("plan", b.layout.plan);
    b.rigid(
        "waist",
        entry,
        "waist",
        "rb-waist",
        Frame::UpperBody,
        w.base,
        metal,
        body,
        mesh,
    );
}
