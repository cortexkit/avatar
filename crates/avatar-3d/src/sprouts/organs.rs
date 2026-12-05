//! The organs: each one's solids, built at z = 0 from its 2D shapes, with
//! the bones it asks for and how its skin follows them. The caller places
//! them in depth ([`super::shoots`]).

use avatar_sprouts::layout::{
    Blade, Colours, Crozier, Flower, Fruit, Leaflets, Lens, Line, Needles, Organ, OrganShape,
    Spline,
};
use avatar_svg::Rgb;

use super::depth::Depth;
use super::materials::Look;
use super::plan::{Class, Parent, Plan, Weights};
use super::solids::{ball, cone, cup, lens_sheet, outline_sheet, shift_z, tube, z_range, Density};
use super::union::wound;
use crate::mesh::Solid;

/// Points each cubic piece of an organ's outline is traced with.
pub const ORGAN_POINTS: usize = 5;

/// How far along a hand leaf its second bone lies, as a share of the
/// blade's length.
pub const HAND_BONE_AT: f64 = 0.45;

/// How far into a blade, as a share of its midrib, its stalk reaches.
const JOIN: f64 = 0.15;

/// The share of a cone's base width it is deep: a thorn is round.
const CONE_DEPTH: f64 = 0.9;

/// The half-width of a leaf's or a bud's stalk, over the blade's
/// half-width, and its least, in canvas units.
const STALK: f64 = 0.12;
const STALK_MIN: f64 = 0.6;

/// One solid of an organ, at z = 0, before it is placed.
pub(super) struct OrganSolid {
    pub colour: Rgb,
    pub look: Look,
    pub solid: Solid,
    pub weights: Weights,
}

/// What an organ grows from and is called.
pub(super) struct OrganContext<'a> {
    pub depth: &'a Depth,
    pub colours: &'a Colours,
    /// The bone it hangs on.
    pub parent: Parent,
    /// Its shoot's and its own index, such as `2.5`, which its bones'
    /// names end in.
    pub name: String,
    /// Whether it serves as a hand, and so has a second bone 45% along.
    pub hand: bool,
    /// The next flower head's number across the creature.
    pub heads: &'a mut usize,
    /// How finely it is meshed.
    pub density: Density,
}

fn polygon(spline: &Spline) -> Vec<[f64; 2]> {
    let ring: Vec<[f64; 2]> = spline
        .polygon(ORGAN_POINTS)
        .into_iter()
        .map(|p| [p.0, p.1])
        .collect();
    wound(&ring)
}

fn pt(p: (f64, f64)) -> [f64; 2] {
    [p.0, p.1]
}

fn line_tube(line: &Line, extra: f64, thickness: f64, density: Density) -> Option<Solid> {
    let spine: Vec<[f64; 2]> = line.points.iter().map(|p| pt(*p)).collect();
    let half = vec![0.5 * line.width + extra; spine.len()];
    tube(&spine, &half, thickness, density)
}

/// The point a share `f` of the way along a polyline.
pub(super) fn along(points: &[[f64; 2]], f: f64) -> [f64; 2] {
    let mut lengths = vec![0.0];
    for w in points.windows(2) {
        let d = ((w[1][0] - w[0][0]) * (w[1][0] - w[0][0])
            + (w[1][1] - w[0][1]) * (w[1][1] - w[0][1]))
            .sqrt();
        lengths.push(lengths[lengths.len() - 1] + d);
    }
    let total = lengths[lengths.len() - 1];
    let s = f * total;
    for k in 0..points.len().saturating_sub(1) {
        if s <= lengths[k + 1] || k + 2 == points.len() {
            let span = lengths[k + 1] - lengths[k];
            let u = if span > 0.0 {
                ((s - lengths[k]) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (a, b) = (points[k], points[k + 1]);
            return [a[0] + u * (b[0] - a[0]), a[1] + u * (b[1] - a[1])];
        }
    }
    points[0]
}

/// The solids of `organ` and the bones it asks for; see the module
/// documentation.
pub(super) fn organ(cx: &mut OrganContext, plan: &mut Plan, organ: &Organ) -> Vec<OrganSolid> {
    let fill = organ.fill.unwrap_or(cx.colours.leaf);
    match &organ.shape {
        OrganShape::Blade(b) => blade(cx, plan, organ, b, fill),
        OrganShape::Leaflets(l) => leaflets(cx, plan, organ, l, fill),
        OrganShape::Fan(f) => {
            let leaf = leaf_bone(cx, plan, organ);
            let mut out = Vec::new();
            // A short stalk from the node into the fan, whose pointed base
            // its sheet rounds off.
            let into = [
                organ.base.0 + f.direction.0 * JOIN * f.length,
                organ.base.1 + f.direction.1 * JOIN * f.length,
            ];
            out.extend(
                stalk(cx, pt(organ.base), into, STALK_MIN, leaf).map(|mut s| {
                    s.colour = fill;
                    s
                }),
            );
            if let Some(mut solid) = outline_sheet(&polygon(&f.outline), cx.depth.sheet, cx.density)
            {
                let tip = [
                    organ.base.0 + f.direction.0 * f.length,
                    organ.base.1 + f.direction.1 * f.length,
                ];
                cup(
                    &mut solid,
                    &[pt(organ.base), tip],
                    0.5 * f.length,
                    cx.depth.leaf_cup,
                );
                out.push(OrganSolid {
                    colour: fill,
                    look: Look::Leaf,
                    solid,
                    weights: Weights::Rigid(leaf),
                });
            }
            out
        }
        OrganShape::Needles(n) => needles(cx, plan, organ, n, fill),
        OrganShape::Crozier(c) => crozier(cx, plan, organ, c, fill),
        OrganShape::Flower(f) => flower(cx, plan, organ, f, fill),
        OrganShape::Fruit(f) => fruit(cx, plan, organ, f, fill),
        OrganShape::Thorn(t) => {
            let [a, tip, b] = t.outline;
            let base = [0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)];
            let radius = 0.5 * ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
            cone(base, pt(tip), radius, CONE_DEPTH)
                .map(|solid| OrganSolid {
                    colour: fill,
                    look: Look::Vinyl,
                    solid,
                    weights: Weights::Follow(cx.parent),
                })
                .into_iter()
                .collect()
        }
        OrganShape::Tendril(line) => {
            let bone = plan.req(
                format!("tendril.{}", cx.name),
                cx.parent,
                [organ.base.0, organ.base.1, 0.0],
                Class::Base,
            );
            line_tube(line, 0.0, 1.0, cx.density)
                .map(|solid| OrganSolid {
                    colour: cx.colours.leaf_dark,
                    look: Look::Leaf,
                    solid,
                    weights: Weights::Rigid(bone),
                })
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A leaf's base bone.
fn leaf_bone(cx: &OrganContext, plan: &mut Plan, organ: &Organ) -> usize {
    plan.req(
        format!("leaf.{}", cx.name),
        cx.parent,
        [organ.base.0, organ.base.1, 0.0],
        Class::Leaf,
    )
}

fn stalk(
    cx: &OrganContext,
    from: [f64; 2],
    to: [f64; 2],
    half: f64,
    bone: usize,
) -> Option<OrganSolid> {
    tube(&[from, to], &[half, half], 1.0, cx.density).map(|solid| OrganSolid {
        colour: cx.colours.leaf_dark,
        look: Look::Leaf,
        solid,
        weights: Weights::Rigid(bone),
    })
}

fn blade(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    b: &Blade,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let leaf = leaf_bone(cx, plan, organ);
    let midrib: Vec<[f64; 2]> = b.midrib.iter().map(|p| pt(*p)).collect();
    let base = midrib.first().copied().unwrap_or(pt(organ.base));
    let hinge = if cx.hand && midrib.len() >= 2 {
        let at = along(&midrib, HAND_BONE_AT);
        Some(plan.req(
            format!("leaf.{}.hand", cx.name),
            Parent::Req(leaf),
            [at[0], at[1], 0.0],
            Class::LeafHand,
        ))
    } else {
        None
    };
    let fold_parent = Parent::Req(hinge.unwrap_or(leaf));
    let left = plan.req(
        format!("leaf.{}.fold.L", cx.name),
        fold_parent,
        [base[0], base[1], 0.0],
        Class::Fold,
    );
    let right = plan.req(
        format!("leaf.{}.fold.R", cx.name),
        fold_parent,
        [base[0], base[1], 0.0],
        Class::Fold,
    );
    let mut out = Vec::new();
    // The stalk, or where there is none a short one from the leaf's node,
    // reaches into the blade along its midrib, so the blade, whose pointed
    // base its sheet rounds off, stays joined to what it grows from.
    let half = (STALK * b.half_width).max(STALK_MIN);
    let from = b.stalk.map_or(pt(organ.base), |s| pt(s[0]));
    let into = if midrib.len() >= 2 {
        along(&midrib, JOIN)
    } else {
        b.stalk.map_or(pt(organ.base), |s| pt(s[1]))
    };
    out.extend(stalk(cx, from, into, half, leaf).map(|mut s| {
        if b.stalk.is_none() {
            s.colour = fill;
        }
        s
    }));
    if let Some(mut solid) = outline_sheet(&polygon(&b.outline), cx.depth.sheet, cx.density) {
        if midrib.len() >= 2 {
            cup(&mut solid, &midrib, b.half_width, cx.depth.leaf_cup);
        }
        out.push(OrganSolid {
            colour: fill,
            look: Look::Leaf,
            solid,
            weights: Weights::Fold {
                leaf,
                left,
                right,
                midrib,
                half_width: b.half_width,
                hand: hinge.is_some(),
            },
        });
    }
    out
}

/// A lens sheet cupped across its own middle line.
fn cupped_lens(lens: &Lens, ratio: f64, amount: f64, density: Density) -> Option<Solid> {
    lens_sheet(lens, 0.0, ratio, amount, density)
}

fn leaflets(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    l: &Leaflets,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let leaf = leaf_bone(cx, plan, organ);
    let mut out = Vec::new();
    if let Some(solid) = line_tube(&l.stalk, 0.0, 1.0, cx.density) {
        out.push(OrganSolid {
            colour: cx.colours.leaf_dark,
            look: Look::Leaf,
            solid,
            weights: Weights::Rigid(leaf),
        });
    }
    for (k, leaflet) in l.leaflets.iter().enumerate() {
        let bone = plan.req(
            format!("leaf.{}.leaflet.{k}", cx.name),
            Parent::Req(leaf),
            [leaflet.lens.base.0, leaflet.lens.base.1, 0.0],
            Class::Leaflet { leaf },
        );
        if let Some(solid) =
            cupped_lens(&leaflet.lens, cx.depth.sheet, cx.depth.leaf_cup, cx.density)
        {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Leaf,
                solid,
                weights: Weights::Rigid(bone),
            });
        }
    }
    out
}

fn needles(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    n: &Needles,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let leaf = leaf_bone(cx, plan, organ);
    let mut out = Vec::new();
    let radius = 0.5 * n.width.max(n.edge_width);
    for (k, [a, b]) in n.needles.iter().enumerate() {
        let bone = plan.req(
            format!("leaf.{}.needle.{k}", cx.name),
            Parent::Req(leaf),
            [a.0, a.1, 0.0],
            Class::Leaflet { leaf },
        );
        let spine = [pt(*a), pt(*b)];
        if let Some(solid) = tube(&spine, &[radius, 0.6 * radius], 1.0, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Leaf,
                solid,
                weights: Weights::Rigid(bone),
            });
        }
    }
    out
}

/// Where a crozier's chain of bones lies, as shares of its runs' length.
pub const CROZIER_AT: [f64; 4] = [0.0, 0.25, 0.5, 0.75];

fn crozier(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    c: &Crozier,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let mut spine: Vec<[f64; 2]> = Vec::new();
    for run in &c.runs {
        for p in &run.points {
            if spine.last() != Some(&pt(*p)) {
                spine.push(pt(*p));
            }
        }
    }
    if spine.is_empty() {
        spine.push(pt(organ.base));
    }
    let first = plan.req(
        format!("leaf.{}", cx.name),
        cx.parent,
        [organ.base.0, organ.base.1, 0.0],
        Class::Crozier { first: 0, k: 0 },
    );
    plan.reqs[first].class = Class::Crozier { first, k: 0 };
    let mut bones = vec![first];
    for (k, f) in CROZIER_AT.iter().enumerate().skip(1) {
        let at = along(&spine, *f);
        let parent = Parent::Req(bones[bones.len() - 1]);
        bones.push(plan.req(
            format!("leaf.{}.coil.{k}", cx.name),
            parent,
            [at[0], at[1], 0.0],
            Class::Crozier { first, k },
        ));
    }
    let mut out = Vec::new();
    for run in &c.runs {
        if let Some(solid) = line_tube(run, 0.5 * c.edge, 1.0, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Leaf,
                solid,
                weights: Weights::Chain {
                    bones: bones.clone(),
                    at: CROZIER_AT.to_vec(),
                    spine: spine.clone(),
                    from: Parent::Req(first),
                    blend: 0.0,
                },
            });
        }
    }
    out
}

fn flower(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    f: &Flower,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let mut out = Vec::new();
    let follow = Weights::Follow(cx.parent);
    // A short stalk from the flower's node (it may have been lifted clear
    // of the ground) to where each head, the bud or the bloom sits, so it
    // stays joined to its stem.
    let mut seats: Vec<(f64, f64)> = f.heads.iter().map(|h| h.centre).collect();
    if let Some(bud) = &f.bud {
        seats.push(bud.bud.base);
    }
    if f.heads.is_empty() {
        seats.push(f.base);
    }
    let half = f
        .heads
        .first()
        .and_then(|h| h.disc)
        .map_or(STALK_MIN, |d| (0.35 * d.radius).max(STALK_MIN));
    for seat in seats {
        out.extend(seat_stalk(cx, organ.base, seat, half, follow.clone()));
    }
    if let Some(bud) = &f.bud {
        if let Some(solid) = lens_sheet(&bud.bud, 0.0, 0.6, 0.0, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Petal,
                solid,
                weights: follow.clone(),
            });
        }
        for sepal in &bud.sepals {
            if let Some(solid) = cupped_lens(sepal, cx.depth.sheet, cx.depth.leaf_cup, cx.density) {
                out.push(OrganSolid {
                    colour: cx.colours.leaf,
                    look: Look::Leaf,
                    solid,
                    weights: follow.clone(),
                });
            }
        }
        return out;
    }
    if let Some(bell) = &f.bell {
        if let Some(solid) = outline_sheet(&polygon(bell), cx.depth.soft, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Petal,
                solid,
                weights: follow.clone(),
            });
        }
    }
    if let Some(rose) = &f.rose {
        if let Some(solid) = ball(pt(rose.ball.centre), rose.ball.radius, 0.85, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Petal,
                solid,
                weights: follow.clone(),
            });
        }
    }
    for head in &f.heads {
        let number = *cx.heads;
        *cx.heads += 1;
        let mut petal_front: f64 = 0.0;
        for (k, petal) in head.petals.iter().enumerate() {
            let hinge = plan.req(
                format!("petal.{number}.{k}"),
                cx.parent,
                [petal.base.0, petal.base.1, 0.0],
                Class::Petal { head: number, k },
            );
            if let Some(mut solid) =
                cupped_lens(petal, cx.depth.sheet, cx.depth.petal_cup, cx.density)
            {
                // Each petal a little behind the one before, so that
                // petals overlapping in the 2D do not cut through each
                // other.
                shift_z(&mut solid, -0.05 * k as f64);
                petal_front = petal_front.max(z_range(&solid)[1]);
                out.push(OrganSolid {
                    colour: fill,
                    look: Look::Petal,
                    solid,
                    weights: Weights::Rigid(hinge),
                });
            }
        }
        if let Some(disc) = &head.disc {
            if let Some(mut solid) = ball(pt(disc.centre), disc.radius, cx.depth.dome, cx.density) {
                // The centre stands on the petals.
                shift_z(&mut solid, 0.5 * petal_front);
                out.push(OrganSolid {
                    colour: cx.colours.flower_centre,
                    look: Look::Vinyl,
                    solid,
                    weights: follow.clone(),
                });
            }
        }
    }
    out
}

/// A stalk in the leaves' dark colour from an organ's node to where it
/// sits, where the two lie apart.
fn seat_stalk(
    cx: &OrganContext,
    node: (f64, f64),
    seat: (f64, f64),
    half: f64,
    weights: Weights,
) -> Option<OrganSolid> {
    let (a, b) = (pt(node), pt(seat));
    let gap = ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
    if gap <= half {
        return None;
    }
    tube(&[a, b], &[half, half], 1.0, cx.density).map(|solid| OrganSolid {
        colour: cx.colours.leaf_dark,
        look: Look::Leaf,
        solid,
        weights,
    })
}

fn fruit(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    f: &Fruit,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let bone = plan.req(
        format!("fruit.{}", cx.name),
        cx.parent,
        [f.base.0, f.base.1, 0.0],
        Class::Base,
    );
    let mut out = Vec::new();
    // The fruit hangs from its node, lifted clear of the ground if need
    // be: a stalk joins the two.
    let half = f
        .berries
        .first()
        .map_or(STALK_MIN, |b| (0.12 * b.ball.radius).max(STALK_MIN));
    out.extend(seat_stalk(
        cx,
        organ.base,
        f.base,
        half,
        Weights::Rigid(bone),
    ));
    for berry in &f.berries {
        let half = (0.12 * berry.ball.radius).max(STALK_MIN);
        if let Some(solid) = tube(
            &[pt(berry.stalk[0]), pt(berry.stalk[1])],
            &[half, half],
            1.0,
            cx.density,
        ) {
            out.push(OrganSolid {
                colour: cx.colours.stalk,
                look: Look::Leaf,
                solid,
                weights: Weights::Rigid(bone),
            });
        }
        if let Some(solid) = ball(
            pt(berry.ball.centre),
            berry.ball.radius,
            cx.depth.berry,
            cx.density,
        ) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Vinyl,
                solid,
                weights: Weights::Rigid(bone),
            });
        }
    }
    if let Some(outline) = &f.outline {
        if let Some(solid) = outline_sheet(&polygon(outline), cx.depth.soft, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Vinyl,
                solid,
                weights: Weights::Rigid(bone),
            });
        }
    }
    out
}
