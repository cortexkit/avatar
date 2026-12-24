//! The shoots, the body's curls and the roots: tubes swept along their 2D
//! axes with their widths, grown by the outline's ink, each with its
//! organs, placed in depth by the 2D's draw order (see [`super`]).

use avatar_sprouts::layout::{DrawOrder, Layout, OrganShape, Root, RootPiece, Shoot, Tube};

use super::depth::Depth;
use super::grown::Lopside;
use super::hands::HandPlan;
use super::materials::Look;
use super::organs::{organ, OrganContext};
use super::plan::{Class, Parent, Piece, Plan, Weights};
use super::round::rooted;
use super::solids::{ball, ball_of, clip, clip_leg, joined, shift_z, tube, z_range, Density};
use super::{Source, GAP, INK};
use crate::inflated::thin_spine;
use crate::mesh::{check, Solid};

/// Where an axis's bones lie along it, as shares of its length: one bone
/// on an axis shorter than [`SHORT_AXIS`], two on one shorter than
/// [`LONG_AXIS`], else three, as Wild++'s limbs.
pub const BONE_AT: [&[f64]; 3] = [&[0.0], &[0.0, 0.5], &[0.0, 0.42, 0.78]];

/// The longest axis with one bone, in canvas units.
pub const SHORT_AXIS: f64 = 14.0;

/// The longest axis with two bones, in canvas units.
pub const LONG_AXIS: f64 = 34.0;

/// How far along a free stem, over its first width, its skin hands over
/// from what it grows from to its own bones.
pub const STEM_BLEND: f64 = 1.0;

/// What the shoots are built against.
pub(super) struct Ctx<'a> {
    pub layout: &'a Layout,
    pub depth: &'a Depth,
    pub ground: f64,
    pub hands: &'a HandPlan,
    /// How the body is bent, on a lopsided creature.
    pub lopside: Option<&'a Lopside<'a>>,
    /// How finely the shoots, curls and roots are meshed.
    pub density: Density,
}

impl Ctx<'_> {
    /// The part of the trunk that something growing at the canvas point `p`
    /// hangs on. The trunk is laid out by the even body's heights.
    pub fn trunk(&self, p: [f64; 2]) -> Parent {
        Parent::Trunk(self.lopside.map_or(p, |l| l.even(p))[1])
    }
}

/// The bones one shoot asked for, by request.
#[derive(Clone, Debug, Default)]
pub(super) struct ShootReqs {
    /// Each axis's chain.
    pub axes: Vec<Vec<usize>>,
    /// Each organ's bones, its base bone first.
    pub organs: Vec<Vec<usize>>,
    /// What each organ hangs on.
    pub organ_parent: Vec<Parent>,
    /// Each axis's tip, and each organ's farthest point, in canvas units
    /// (x, y, z) as placed.
    pub axis_tips: Vec<[f64; 3]>,
    pub organ_tips: Vec<[f64; 3]>,
}

fn pt(p: (f64, f64)) -> [f64; 2] {
    [p.0, p.1]
}

/// The arclength at each point of a polyline.
pub(super) fn arclengths(spine: &[[f64; 2]]) -> Vec<f64> {
    let mut out = vec![0.0];
    for k in 1..spine.len() {
        let d = [spine[k][0] - spine[k - 1][0], spine[k][1] - spine[k - 1][1]];
        out.push(out[k - 1] + (d[0] * d[0] + d[1] * d[1]).sqrt());
    }
    out
}

/// Where an axis of `length` canvas units has its bones.
pub(super) fn bone_at(length: f64) -> &'static [f64] {
    if length < SHORT_AXIS {
        BONE_AT[0]
    } else if length < LONG_AXIS {
        BONE_AT[1]
    } else {
        BONE_AT[2]
    }
}

/// A tube's spine and half-widths, grown by `extra`.
fn tube_parts(t: &Tube, extra: f64) -> (Vec<[f64; 2]>, Vec<f64>) {
    (
        t.points.iter().map(|p| pt(*p)).collect(),
        t.widths.iter().map(|w| 0.5 * w + extra).collect(),
    )
}

/// The tube of something that grows out of the body.
fn rooted_tube(cx: &Ctx, spine: &[[f64; 2]], half: &[f64], thickness: f64) -> Option<Solid> {
    if cx.density.grown() && spine.len() >= 2 {
        let (spine, half) = rooted(spine, half);
        return tube(&spine, &half, thickness, cx.density);
    }
    tube(spine, half, thickness, cx.density)
}

/// The farthest point of a set of solids from `from`, in the plane.
fn farthest(solids: &[Solid], from: [f64; 2]) -> Option<[f64; 3]> {
    let mut best: Option<(f64, [f64; 3])> = None;
    for s in solids {
        for p in &s.mesh.positions {
            let d = (p[0] - from[0]) * (p[0] - from[0]) + (p[1] - from[1]) * (p[1] - from[1]);
            if best.is_none_or(|(b, _)| d > b) {
                best = Some((d, *p));
            }
        }
    }
    best.map(|b| b.1)
}

/// Leans `solid` toward the viewer by `rise` at `node`, by less the farther
/// a vertex lies from it in the plane, and not at all at its farthest.
fn lean(solid: &mut Solid, node: [f64; 2], rise: f64) {
    let far = solid
        .mesh
        .positions
        .iter()
        .map(|p| ((p[0] - node[0]) * (p[0] - node[0]) + (p[1] - node[1]) * (p[1] - node[1])).sqrt())
        .fold(0.0, f64::max);
    if far <= 0.0 {
        return;
    }
    for p in &mut solid.mesh.positions {
        let d = ((p[0] - node[0]) * (p[0] - node[0]) + (p[1] - node[1]) * (p[1] - node[1])).sqrt();
        p[2] = (p[2] + rise * (1.0 - d / far)) + 0.0;
    }
}

/// Builds every shoot into `plan`; returns each shoot's bone requests.
pub(super) fn shoots(cx: &Ctx, plan: &mut Plan, shoots: &[Shoot]) -> Vec<ShootReqs> {
    let colours = cx.layout.colours();
    let mut heads = 0;
    let mut out = Vec::new();
    for (si, shoot) in shoots.iter().enumerate() {
        let mut reqs = ShootReqs::default();
        // Each axis's middle plane and its half-depth at each point.
        let mut planes: Vec<(f64, Vec<f64>)> = Vec::new();
        for (ai, axis) in shoot.axes.iter().enumerate() {
            let (spine, half) = tube_parts(&axis.tube, INK);
            let thickness = cx.depth.roundness;
            let widest = half.iter().copied().fold(0.0, f64::max);
            let h = widest * thickness;
            let z = if axis.welded { 0.0 } else { -(GAP + h) };
            planes.push((z, half.iter().map(|w| w * thickness).collect()));
            let along = arclengths(&spine);
            let length = along.last().copied().unwrap_or(0.0);
            let at = bone_at(length);
            let parent = match axis.parent {
                Some((p, node)) => node_parent(&reqs, shoot, p, node),
                None if axis.welded => Parent::Chest,
                None => spine
                    .first()
                    .map_or(Parent::Trunk(cx.ground), |p| cx.trunk(*p)),
            };
            let mut bones = Vec::new();
            let mut previous = parent;
            for (k, f) in at.iter().enumerate() {
                let j = super::organs::along(&spine, *f);
                let b = plan.req(
                    format!("stem.{si}.{ai}.{k}"),
                    previous,
                    [j[0], j[1], z],
                    Class::Stem,
                );
                bones.push(b);
                previous = Parent::Req(b);
            }
            let tip = spine.last().copied().unwrap_or([0.0, 0.0]);
            reqs.axis_tips.push([tip[0], tip[1], z]);
            let blend = STEM_BLEND * 2.0 * half.first().copied().unwrap_or(0.0);
            let solid = if axis.parent.is_none() {
                rooted_tube(cx, &spine, &half, thickness)
            } else {
                tube(&spine, &half, thickness, cx.density)
            };
            if let Some(mut solid) = solid {
                shift_z(&mut solid, z);
                if let Some(solid) = clip(&solid, cx.ground) {
                    plan.pieces.push(Piece {
                        name: format!("stem.{si}.{ai}"),
                        colour: axis.fill,
                        look: Look::Vinyl,
                        solid,
                        weights: Weights::Chain {
                            bones: bones.clone(),
                            at: at.to_vec(),
                            spine,
                            from: parent,
                            blend,
                        },
                        source: Source::Axis {
                            shoot: si,
                            axis: ai,
                        },
                    });
                }
            }
            reqs.axes.push(bones);
        }
        for (oi, o) in shoot.organs.iter().enumerate() {
            let parent = match o.axis {
                Some(a) => node_parent(&reqs, shoot, a, o.node),
                None => cx.trunk(pt(o.base)),
            };
            // The host's middle plane and half-depth where the organ grows.
            let (host_z, host_h) = o.axis.map_or((0.0, 2.0 * GAP), |a| {
                let (z, depths) = &planes[a];
                (*z, depths[o.node.min(depths.len() - 1)])
            });
            let first_req = plan.reqs.len();
            let mut ocx = OrganContext {
                depth: cx.depth,
                colours,
                parent,
                name: format!("{si}.{oi}"),
                hand: cx.hands.leaf_hand(si, oi),
                heads: &mut heads,
                density: cx.density,
            };
            let solids = organ(&mut ocx, plan, o);
            if solids.is_empty() {
                reqs.organs.push(plan_range(first_req, plan.reqs.len()));
                reqs.organ_parent.push(parent);
                reqs.organ_tips.push([o.base.0, o.base.1, host_z]);
                continue;
            }
            let hi = solids
                .iter()
                .map(|s| z_range(&s.solid)[1])
                .fold(f64::NEG_INFINITY, f64::max);
            // An organ is built about its own middle plane, where its
            // stalks lie: behind the stems that plane lies half its stem's
            // depth behind the stem's middle, in front of them half its
            // depth in front, so it grows from inside its stem; and what
            // the 2D draws behind the body never comes forward of the
            // plane GAP behind the body's middle.
            let welded_host = o.axis.is_some_and(|a| shoot.axes[a].welded);
            let c = match o.order {
                DrawOrder::OverBody if welded_host => host_z + 0.5 * host_h,
                DrawOrder::BehindStems => (host_z - 0.5 * host_h).min(-GAP - hi),
                _ => (host_z + 0.5 * host_h).min(-GAP - hi),
            };
            for r in &mut plan.reqs[first_req..] {
                r.joint[2] += c;
            }
            let placed: Vec<Solid> = solids
                .iter()
                .filter_map(|s| {
                    let mut solid = s.solid.clone();
                    shift_z(&mut solid, c);
                    clip(&solid, cx.ground)
                })
                .collect();
            let tip = farthest(&placed, pt(o.base)).unwrap_or([o.base.0, o.base.1, c]);
            let leaning = solids.len() > 1
                && matches!(o.shape, OrganShape::Blade(_) | OrganShape::Fan(_))
                && c < host_z - 0.5 * host_h;
            for (k, s) in solids.into_iter().enumerate() {
                let mut solid = s.solid;
                shift_z(&mut solid, c);
                // A blade's or a fan's stalk, which it builds first, leans
                // from the organ's own plane forward into the back half of
                // its stem at the node, so it stays joined to the stem
                // however far back the blade's cupped rim sets the organ.
                if k == 0 && leaning {
                    lean(&mut solid, pt(o.base), host_z - 0.5 * host_h - c);
                }
                let Some(solid) = clip(&solid, cx.ground) else {
                    continue;
                };
                plan.pieces.push(Piece {
                    name: format!("organ.{si}.{oi}#{k}"),
                    colour: s.colour,
                    look: s.look,
                    solid,
                    weights: s.weights,
                    source: Source::Organ {
                        shoot: si,
                        organ: oi,
                    },
                });
            }
            reqs.organs.push(plan_range(first_req, plan.reqs.len()));
            reqs.organ_parent.push(parent);
            reqs.organ_tips.push(tip);
        }
        out.push(reqs);
    }
    out
}

fn plan_range(from: usize, to: usize) -> Vec<usize> {
    (from..to).collect()
}

/// The bone of axis `axis` of `shoot` that point `node` of it hangs on:
/// the last of its bones at or before the node.
fn node_parent(reqs: &ShootReqs, shoot: &Shoot, axis: usize, node: usize) -> Parent {
    let Some(bones) = reqs.axes.get(axis) else {
        return Parent::Chest;
    };
    let spine: Vec<[f64; 2]> = shoot.axes[axis]
        .tube
        .points
        .iter()
        .map(|p| pt(*p))
        .collect();
    let along = arclengths(&spine);
    let length = along.last().copied().unwrap_or(0.0);
    let f = if length > 0.0 {
        along[node.min(along.len() - 1)] / length
    } else {
        0.0
    };
    let at = bone_at(length);
    let k = at.iter().rposition(|a| *a <= f).unwrap_or(0);
    Parent::Req(bones[k.min(bones.len() - 1)])
}

/// Builds the body's curls into `plan`: tubes in the body's fill on its
/// middle plane, rigid to `body`.
pub(super) fn curls(cx: &Ctx, plan: &mut Plan) {
    for (i, curl) in cx.layout.drawn_body().curls.iter().enumerate() {
        let (spine, half) = tube_parts(&curl.tube, INK);
        let Some(solid) = rooted_tube(cx, &spine, &half, cx.depth.roundness) else {
            continue;
        };
        let Some(solid) = clip(&solid, cx.ground) else {
            continue;
        };
        plan.pieces.push(Piece {
            name: format!("curl.{i}"),
            colour: cx.layout.colours().body,
            look: Look::Vinyl,
            solid,
            weights: Weights::Body,
            source: Source::Curl(i),
        });
    }
}

/// Builds the roots into `plan`: each leg a tube from its hip to its ankle
/// skinned from `body` to `root`, and its support span (its floor disc and
/// everything beyond it) carried wholly by `root`; a front root on the
/// body's middle plane, a back root behind the body.
pub(super) fn roots(cx: &Ctx, plan: &mut Plan, roots: &[Root]) {
    let colours = cx.layout.colours();
    for (ri, root) in roots.iter().enumerate() {
        let thickness = cx.depth.roundness;
        let (spine, half) = tube_parts(&root.leg, INK);
        let leg = rooted_tube(cx, &spine, &half, thickness);
        let mut support = Vec::new();
        let floor = &root.support.floor;
        let heel = floor.radius + INK;
        let segments = if cx.density.grown() {
            // Only its heel shows between the leg and the foot.
            cx.density.tube_segments(heel)
        } else {
            cx.density.ball_segments(heel)
        };
        support.extend(ball_of(pt(floor.centre), heel, thickness, segments));
        for piece in &root.support.beyond {
            match piece {
                RootPiece::Tube(t) => {
                    let (spine, half) = tube_parts(t, INK);
                    support.extend(tube(&spine, &half, thickness, cx.density));
                }
                RootPiece::Disc(d) => {
                    support.extend(ball(pt(d.centre), d.radius + INK, thickness, cx.density));
                }
            }
        }
        let all: Vec<&Solid> = leg.iter().chain(&support).collect();
        let hi = all
            .iter()
            .map(|s| z_range(s)[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let c = if root.back { -GAP - hi } else { 0.0 };
        let colour = if root.back {
            colours.shade
        } else {
            colours.body
        };
        let place = |s: &Solid| {
            let mut s = s.clone();
            shift_z(&mut s, c);
            if cx.density.grown() {
                clip_leg(&s, cx.ground)
            } else {
                clip(&s, cx.ground)
            }
        };
        let whole =
            |s: &Solid| check::watertight(&s.mesh).is_ok() && check::outward(&s.mesh).is_ok();
        let mut placed_leg = leg.as_ref().and_then(place);
        if cx.density.grown() && placed_leg.as_ref().is_some_and(|s| !whole(s)) {
            // A leg wider than it is long may lie along the floor, and then
            // the line it is cut along crosses itself however low the cut is.
            // It seldom does when the inside of the leg's bends is held back,
            // and never when the leg is straight: the first of the two that
            // can be cut takes the leg's place.
            let held = thin_spine(&spine, &half, 0.0, 1);
            let ends = |v: &[f64]| vec![v[0], v[v.len() - 1]];
            let straight = (vec![spine[0], spine[spine.len() - 1]], ends(&half));
            let instead = [held, straight].into_iter().find_map(|(line, half)| {
                let leg = place(&rooted_tube(cx, &line, &half, thickness)?)?;
                whole(&leg).then_some(leg)
            });
            placed_leg = instead.or(placed_leg);
        }
        if let Some(solid) = placed_leg {
            plan.pieces.push(Piece {
                name: format!("root.{ri}"),
                colour,
                look: Look::Vinyl,
                solid,
                weights: Weights::Leg {
                    hip: pt(root.hip),
                    ankle: pt(root.ankle),
                },
                source: Source::Root {
                    root: ri,
                    support: false,
                },
            });
        }
        let placed: Vec<Solid> = support.iter().filter_map(place).collect();
        if let Some(solid) = joined(&placed) {
            plan.pieces.push(Piece {
                name: format!("root.{ri}.support"),
                colour,
                look: Look::Vinyl,
                solid,
                weights: Weights::Root,
                source: Source::Root {
                    root: ri,
                    support: true,
                },
            });
        }
    }
}
