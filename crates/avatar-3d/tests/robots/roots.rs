//! Where a version 4 robot's legs grow out of its hulls. The drawing hides
//! the round top of a leg behind the hull it hangs on, and moves it with the
//! hull while the foot stands still. So in 3D what the drawing hides of that
//! top is inside the hull or under its floor, from wherever the robot is
//! seen and in every mood.

use avatar_3d::mesh::Mesh;
use avatar_3d::model::{Model, Skin};
use avatar_3d::motion::{Actor, Pose, REACTIONS};
use avatar_3d::robot::{extension, Version, UNIT};
use avatar_small_robots::layout::{GrownGear, GrownLeg, Layout};
use avatar_small_robots::{decode_v4, Mood, MOODS};

use crate::grown::{assert_none, each, genome, untextured, winding};
use crate::motion::{posed, V3};

/// The parts that are hulls.
const HULLS: [&str; 3] = ["head", "chassis", "pelvis"];
/// How much thicker a leg is to each side than its line, in robot units, as
/// the builder makes it.
const LEG_INK: f64 = 1.2;
/// How far out of its hull, in robot units, a top may be: about a pixel at
/// the size a phone shows a robot.
const SLACK: f64 = 0.25;

/// The legs whose tops still show a little, by robot and bone, and how far
/// at most, in robot units. The first four hang so near the edge of a round
/// hull that it is hardly deeper there than the leg is thick. The fifth is
/// that deep only at rest. The last is a hose, which doesn't follow its hull.
const LEFT: [(u64, &str, f64); 6] = [
    (494, "leg.L2", 0.8),
    (586, "leg.R3", 0.8),
    (1137, "leg.R2", 0.8),
    (1256, "leg.L3", 0.8),
    (1108, "leg.L3", 2.5),
    (233, "leg.R2", 6.2),
];

fn sub(a: V3, b: V3) -> V3 {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How far a point is from a triangle.
fn off(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let (u, v, w) = (sub(b, a), sub(c, a), sub(p, a));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let area = uu * vv - uv * uv;
    if area > 0.0 {
        let (s, t) = ((vv * wu - uv * wv) / area, (uu * wv - uv * wu) / area);
        if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
            let d = [0, 1, 2].map(|k| w[k] - s * u[k] - t * v[k]);
            return dot(d, d).sqrt();
        }
    }
    let edge = |a: V3, b: V3| {
        let (d, q) = (sub(b, a), sub(p, a));
        let t = (dot(q, d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
        let e = [0, 1, 2].map(|k| q[k] - t * d[k]);
        dot(e, e).sqrt()
    };
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

/// A hull where it was built, and the bone that carries it.
struct Hull<'a> {
    mesh: &'a Mesh,
    bone: usize,
    joint: V3,
}

impl<'a> Hull<'a> {
    fn all(model: &'a Model) -> Vec<Self> {
        let hulls = model.parts.iter().filter(|p| HULLS.contains(&&*p.name));
        hulls
            .map(|part| {
                let Skin::Rigid { bone } = part.skin else {
                    panic!("a hull is rigid");
                };
                Self {
                    mesh: &part.mesh,
                    bone,
                    joint: model.bones[bone].joint,
                }
            })
            .collect()
    }

    /// Where a posed point is against the hull as it was built: its bone's
    /// rest rotation is the identity.
    fn back(&self, pose: &Pose, p: V3) -> V3 {
        let m = &pose.bones[self.bone];
        let d = [0, 1, 2].map(|r| p[r] - m[12 + r]);
        [0, 1, 2].map(|k| {
            let axis = [m[4 * k], m[4 * k + 1], m[4 * k + 2]];
            dot(d, axis) / dot(axis, axis) + self.joint[k]
        })
    }

    /// The greatest place where the line through a point along the axis
    /// `along` meets the hull, or `None` past the hull.
    fn last_along(&self, p: V3, along: usize) -> Option<f64> {
        let (u, v) = ((along + 1) % 3, (along + 2) % 3);
        // A hair off the grid the vertices lie on.
        let (pu, pv) = (p[u] + 1.234_567e-7, p[v] + 2.345_678e-7);
        let meets = self.mesh.triangles.iter().filter_map(|t| {
            let [a, b, c] = t.map(|i| self.mesh.positions[i as usize]);
            let side = |a: V3, b: V3| (b[u] - a[u]) * (pv - a[v]) - (b[v] - a[v]) * (pu - a[u]);
            let w = [side(b, c), side(c, a), side(a, b)];
            let inside = w.iter().all(|w| *w > 0.0) || w.iter().all(|w| *w < 0.0);
            let sum = w[0] + w[1] + w[2];
            inside.then(|| (w[0] * a[along] + w[1] * b[along] + w[2] * c[along]) / sum)
        });
        meets.max_by(f64::total_cmp)
    }

    /// Whether the hull hides a point seen from the front, as the drawing
    /// draws it over its legs.
    fn before(&self, p: V3) -> bool {
        self.last_along(p, 2).is_some()
    }

    /// Whether a point is inside the hull or somewhere under it.
    fn holds(&self, p: V3) -> bool {
        self.last_along(p, 1).is_some_and(|top| top > p[1]) || winding(self.mesh, p) != 0
    }

    /// How far a point is from the hull's surface, in robot units.
    fn off(&self, p: V3) -> f64 {
        let corners = |t: &[u32; 3]| t.map(|i| self.mesh.positions[i as usize]);
        let all = self.mesh.triangles.iter().map(|t| off(p, corners(t)));
        all.fold(f64::INFINITY, f64::min) / UNIT
    }
}

/// Each leg's bone and the radius of its round top, in robot units.
fn legs(model: &Model, i: u64) -> Vec<(usize, f64)> {
    let layout = Layout::new(&decode_v4(&genome(i, 1_000)));
    let Some(GrownGear::Legs(legs)) = layout.grown.as_ref().map(|g| &g.gear) else {
        return Vec::new();
    };
    let bones = (0..model.bones.len()).filter(|&b| {
        let name = &model.bones[b].name;
        name.starts_with("leg.") || name.starts_with("spring.")
    });
    let top = |leg: &GrownLeg| {
        let line = leg.parts.first().map(|(line, _)| line);
        let line = line.or(leg.hose.as_ref().map(|(line, _)| line));
        line.map_or(0.0, |line| line.half_widths[0] + LEG_INK)
    };
    bones.zip(legs.iter().map(top)).collect()
}

/// Every mood held still, and every reaction at its peak or half way.
fn poses(model: &Model) -> Vec<(String, Pose)> {
    let still = |mood| Actor::new(model, mood).without_idle();
    let moods = MOODS.map(|mood| (format!("{mood:?}"), still(mood).evaluate(0.0)));
    let peaks = REACTIONS.map(|reaction| {
        let clip = model.motion.reaction(reaction);
        let mut actor = still(Mood::Neutral);
        actor.play(0.0, reaction);
        let peak = clip.peak.unwrap_or(0.5 * clip.duration);
        (
            format!("{} at its peak", reaction.name()),
            actor.evaluate(peak),
        )
    });
    moods.into_iter().chain(peaks).collect()
}

/// In 1,000 random robots and 300 as lopsided as a robot gets, no leg's top
/// stands out of the hull that hides it in the drawing, but for [`LEFT`].
#[test]
fn no_legs_top_shows_outside_its_hull() {
    let reports = each(1_300, |i| {
        let model = untextured(&genome(i, 1_000), Version::V4);
        let (hulls, legs) = (Hull::all(&model), legs(&model, i));
        if legs.is_empty() {
            return Vec::new();
        }
        let poses = poses(&model);
        let mut out = Vec::new();
        for (bone, radius) in legs {
            let (name, hip) = (&model.bones[bone].name, model.bones[bone].joint);
            let shell = format!("{name}.shell");
            let left = LEFT.iter().find(|l| l.0 == i && l.1 == name);
            let allowed = left.map_or(SLACK, |l| l.2);
            for (at, part) in model.parts.iter().enumerate() {
                if part.name != *name && part.name != shell {
                    continue;
                }
                // What of the top the drawing hides.
                let top: Vec<usize> = (0..part.mesh.positions.len())
                    .filter(|&v| {
                        let p = part.mesh.positions[v];
                        let d = sub(p, hip);
                        dot(d, d).sqrt() <= 1.02 * radius * UNIT
                            && hulls.iter().any(|h| h.before(p))
                    })
                    .collect();
                for (what, pose) in &poses {
                    let placed = posed(&model, pose, at);
                    let past = top.iter().map(|&v| placed[v]).filter_map(|p| {
                        let seen: Vec<(&Hull<'_>, V3)> =
                            hulls.iter().map(|h| (h, h.back(pose, p))).collect();
                        let hidden = seen.iter().any(|(h, q)| h.holds(*q));
                        let past = || seen.iter().map(|(h, q)| h.off(*q));
                        (!hidden).then(|| past().fold(f64::INFINITY, f64::min))
                    });
                    let past = past.fold(0.0, f64::max);
                    if past > allowed {
                        out.push(format!(
                            "{name} of robot {i} ({}) is {past:.2} out of its hull in {what}",
                            extension(&model).gear.kind
                        ));
                    }
                }
            }
        }
        out
    });
    assert_none(&reports);
}

/// The feet of the legs whose tops follow the hull stand as they do on legs
/// that don't: in every mood and all through every reaction none slides, and
/// none is higher over the floor.
#[test]
fn legs_that_follow_the_hull_leave_their_feet_where_they_stand() {
    let reports = each(1_300, |i| {
        let model = untextured(&genome(i, 1_000), Version::V4);
        if !matches!(extension(&model).gear.kind, "quad" | "hexa") {
            return Vec::new();
        }
        let mut stiff = model.clone();
        let mut followed = 0;
        for part in &mut stiff.parts {
            let Some(leg) = part.name.strip_suffix(".shell").or(Some(&part.name)) else {
                continue;
            };
            let bone = model.bones.iter().position(|b| b.name == leg);
            if let (Some(bone), Skin::Skinned { .. }) = (bone, &part.skin) {
                part.skin = Skin::Rigid { bone };
                followed += 1;
            }
        }
        assert!(followed >= 4, "robot {i} has {followed} legs that follow");
        let feet: Vec<usize> = (0..model.bones.len())
            .filter(|&b| model.bones[b].name.starts_with("foot."))
            .collect();
        let mut out = Vec::new();
        let mut look = |what: &str, now: &Pose, before: &Pose| {
            for &foot in &feet {
                let [now, before] = [now, before].map(|p| &p.bones[foot]);
                let moved = [0, 1, 2].map(|k| (now[12 + k] - before[12 + k]) / UNIT);
                if moved[0].abs() > 1e-6 || moved[2].abs() > 1e-6 || moved[1] > 1e-6 {
                    let foot = &model.bones[foot].name;
                    out.push(format!(
                        "{foot} of robot {i} moves by {moved:.3?} in {what}"
                    ));
                }
            }
        };
        for mood in MOODS {
            let [now, before] = [&model, &stiff].map(|m| Actor::new(m, mood).without_idle());
            look(
                &format!("{mood:?}"),
                &now.evaluate(0.0),
                &before.evaluate(0.0),
            );
        }
        for reaction in REACTIONS {
            let long = model.motion.reaction(reaction).duration;
            let [now, before] = [&model, &stiff].map(|m| {
                let mut actor = Actor::new(m, Mood::Neutral).without_idle();
                actor.play(0.0, reaction);
                actor
            });
            for k in 1..12 {
                let t = long * f64::from(k) / 12.0;
                look(reaction.name(), &now.evaluate(t), &before.evaluate(t));
            }
        }
        out
    });
    assert_none(&reports);
}
