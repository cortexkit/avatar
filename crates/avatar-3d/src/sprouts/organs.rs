//! The organs: each one's solids, built at z = 0 from its 2D shapes, with
//! the bones it asks for and how its skin follows them. The caller places
//! them in depth ([`super::shoots`]).

use avatar_sprouts::layout::{
    Blade, Colours, Crozier, Disc, Flower, Fruit, Leaflets, Lens, Line, Needles, Organ, OrganShape,
    Spline, SplinePoint,
};
use avatar_svg::Rgb;

use super::depth::Depth;
use super::materials::Look;
use super::plan::{Class, Parent, Plan, Weights};
use super::round::{blob, plump, spike};
use super::solids::{
    ball, blade_sheet, cone, cup, lens_sheet, outline_sheet, shift_z, star_sheet, tube, z_range,
    Density,
};
use super::union::wound;
use crate::mesh::Solid;

/// Points each cubic piece of an organ's outline is traced with.
pub const ORGAN_POINTS: usize = 5;

/// How far along a hand leaf its second bone lies, as a share of the
/// blade's length.
pub const HAND_BONE_AT: f64 = 0.45;

/// Where a simple blade's midrib is cut into the spans its pairs of fold
/// bones carry, as shares of its length: two spans, cut at the hand bone on
/// a hand leaf and else halfway, and on a long blade one more span for each
/// [`LONG_BLADE`] times its half-width it is long past the first, up to
/// [`MOST_SPANS`], the spans past the hand bone or past the base cut evenly.
/// A grown blade has at least three: even a broad one may bend sharply, and
/// its edges are far from the midrib.
/// Each span turns as the 2D turns that span's chord, so the blade bends as
/// the 2D bends its midrib by mood.
pub fn blade_splits(hand: bool, blade: &Blade, grown: bool) -> Vec<f64> {
    let long = if blade.half_width > 0.0 {
        blade.length / (LONG_BLADE * blade.half_width)
    } else {
        0.0
    };
    let least = if grown { 3 } else { 2 };
    let spans = (long.floor() as usize + 1).clamp(least, MOST_SPANS);
    let (first, rest) = if hand {
        (HAND_BONE_AT, spans - 1)
    } else {
        (0.0, spans)
    };
    let mut out = vec![0.0];
    for k in 1..=rest {
        out.push(first + (1.0 - first) * k as f64 / rest as f64);
    }
    if hand {
        out.insert(1, first);
    }
    out
}

/// How many times as long as its half-width a blade is for each span it
/// bends in past the first: a blade under twice this bends in two spans.
pub const LONG_BLADE: f64 = 2.0;

/// The most spans a blade bends in.
pub const MOST_SPANS: usize = 4;

/// How far into a blade, as a share of its midrib, its stalk reaches.
const JOIN: f64 = 0.15;

/// The share of a cone's base width it is deep: a thorn is round.
const CONE_DEPTH: f64 = 0.9;

/// The half-width of a leaf's or a bud's stalk, over the blade's
/// half-width, and its least, in canvas units.
const STALK: f64 = 0.12;
const STALK_MIN: f64 = 0.6;
/// Half the width of the line the 2D draws a leaf's stalk with, in canvas
/// units: a grown leaf may be so broad that a share of it is far too much.
const DRAWN_STALK: f64 = 1.1;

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

/// The distance between two points.
fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt()
}

fn line_tube(line: &Line, extra: f64, thickness: f64, density: Density) -> Option<Solid> {
    /// Points along each curve of a grown creature's line. The 2D draws the
    /// line as one smooth curve through its points, and a grown tendril may
    /// turn by more than a right angle from one point to the next but one.
    const STEPS: usize = 4;
    let spine: Vec<[f64; 2]> = if density.grown() && line.points.len() > 2 {
        let points = line.points.iter();
        let curve = Spline {
            points: points
                .map(|&point| SplinePoint {
                    point,
                    tension: 1.0,
                })
                .collect(),
            closed: false,
        };
        curve.polygon(STEPS).iter().map(|p| pt(*p)).collect()
    } else {
        line.points.iter().map(|p| pt(*p)).collect()
    };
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
            // Built out from its middle, so its rim is the 2D outline; an
            // outline that cannot be is inflated on a grid instead.
            // A grown one's middle may be notched so deep that only a place
            // near its foot sees all of its edge.
            let near = |k: f64| {
                [
                    organ.base.0 + f.direction.0 * k * f.length,
                    organ.base.1 + f.direction.1 * k * f.length,
                ]
            };
            let feet = [0.45, 0.35, 0.25, 0.15, 0.08].map(near);
            let feet = if cx.density.grown() { &feet[..] } else { &[] };
            let sheet = star_sheet(&f.outline, feet, cx.depth.sheet, cx.density)
                .or_else(|| outline_sheet(&polygon(&f.outline), cx.depth.sheet, cx.density));
            if let Some(mut solid) = sheet {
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
            let cone = if cx.density.grown() {
                spike(pt(a), pt(tip), pt(b), CONE_DEPTH, cx.density)
            } else {
                cone(base, pt(tip), radius, CONE_DEPTH)
            };
            cone.map(|solid| OrganSolid {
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
    let hand = cx.hand && midrib.len() >= 2;
    let hinge = if hand {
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
    // A pair of fold bones to each span of the midrib, at the span's start:
    // the spans past the hand bone hang on it.
    let splits = blade_splits(hand, b, cx.density.grown());
    let mut folds = Vec::new();
    for (segment, &from) in splits[..splits.len() - 1].iter().enumerate() {
        let parent = match hinge {
            Some(h) if from >= HAND_BONE_AT => h,
            _ => leaf,
        };
        let at = if midrib.len() >= 2 {
            along(&midrib, from)
        } else {
            base
        };
        let pair = ["L", "R"].map(|side| {
            plan.req(
                format!("leaf.{}.fold.{segment}.{side}", cx.name),
                Parent::Req(parent),
                [at[0], at[1], 0.0],
                Class::Fold { segment },
            )
        });
        folds.push(pair);
    }
    let mut out = Vec::new();
    // The stalk, or where there is none a short one from the leaf's node,
    // reaches into the blade along its midrib, so the blade, whose pointed
    // base its sheet rounds off, stays joined to what it grows from.
    let half = if cx.density.grown() && b.stalk.is_some() {
        DRAWN_STALK
    } else {
        (STALK * b.half_width).max(STALK_MIN)
    };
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
    // Built along the midrib, so its rim is the 2D outline; an outline
    // that sheet cannot follow is inflated on a grid instead.
    let star = || {
        let grown = cx.density.grown();
        grown.then(|| star_sheet(&b.outline, &[], cx.depth.sheet, cx.density))?
    };
    let sheet = blade_sheet(b, cx.depth.sheet, cx.density)
        .or_else(star)
        .or_else(|| outline_sheet(&polygon(&b.outline), cx.depth.sheet, cx.density));
    if let Some(mut solid) = sheet {
        if midrib.len() >= 2 {
            cup(&mut solid, &midrib, b.half_width, cx.depth.leaf_cup);
        }
        out.push(OrganSolid {
            colour: fill,
            look: Look::Leaf,
            solid,
            weights: Weights::Fold {
                folds,
                splits: splits.to_vec(),
                midrib,
                half_width: b.half_width,
            },
        });
    }
    out
}

/// Where a pinnate leaf's rachis bones lie, as shares of the rachis's
/// length.
pub const RACHIS_AT: [f64; 3] = [0.0, 1.0 / 3.0, 2.0 / 3.0];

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
    // A rachis (a stalk of more than one stroke) has a chain of bones along
    // it, so it bends as the 2D bends it by mood.
    let spine: Vec<[f64; 2]> = l.stalk.points.iter().map(|p| pt(*p)).collect();
    let mut chain: Vec<usize> = Vec::new();
    if spine.len() >= 3 {
        for (k, &at) in RACHIS_AT.iter().enumerate() {
            let j = along(&spine, at);
            let parent = chain.last().copied().unwrap_or(leaf);
            chain.push(plan.req(
                format!("leaf.{}.rachis.{k}", cx.name),
                Parent::Req(parent),
                [j[0], j[1], 0.0],
                Class::Rachis { leaf, k },
            ));
        }
    }
    if let Some(solid) = line_tube(&l.stalk, 0.0, 1.0, cx.density) {
        let weights = if chain.is_empty() {
            Weights::Rigid(leaf)
        } else {
            Weights::Chain {
                bones: chain,
                at: RACHIS_AT.to_vec(),
                spine,
                from: Parent::Req(leaf),
                blend: 0.0,
            }
        };
        out.push(OrganSolid {
            colour: cx.colours.leaf_dark,
            look: Look::Leaf,
            solid,
            weights,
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
        // As wide all along as the 2D's stroke, whose round cap the tube's
        // pointed tip stands for.
        if let Some(solid) = tube(&spine, &[radius, radius], 1.0, cx.density) {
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
    let weights = Weights::Chain {
        bones: bones.clone(),
        at: CROZIER_AT.to_vec(),
        spine: spine.clone(),
        from: Parent::Req(first),
        blend: 0.0,
    };
    for run in &c.runs {
        if let Some(solid) = line_tube(run, 0.5 * c.edge, 1.0, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Leaf,
                solid,
                weights: weights.clone(),
            });
        }
    }
    // The 2D's stroke coils tighter at its tip than a tube can follow, so
    // its tip is a round blob the tube's point comes short of: a ball as
    // wide as the stroke round the points of the coil near the tip.
    if let Some(run) = c.runs.last() {
        let half = 0.5 * run.width + 0.5 * c.edge;
        let tail: Vec<[f64; 2]> = run.points.iter().rev().map(|p| pt(*p)).collect();
        let end = tail.first().copied().unwrap_or(pt(organ.base));
        let near: Vec<[f64; 2]> = tail
            .iter()
            .copied()
            .take_while(|p| dist(*p, end) <= half)
            .collect();
        let count = near.len().max(1) as f64;
        let centre = [
            near.iter().map(|p| p[0]).sum::<f64>() / count,
            near.iter().map(|p| p[1]).sum::<f64>() / count,
        ];
        let spread = near.iter().map(|p| dist(*p, centre)).fold(0.0, f64::max);
        if let Some(solid) = ball(centre, half + spread, 1.0, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Leaf,
                solid,
                weights,
            });
        }
    }
    out
}

/// Where a flower sits: the middle of its heads, or where its bud or its bell
/// or rose starts.
pub(super) fn flower_seat(f: &Flower) -> [f64; 2] {
    let n = f.heads.len() as f64;
    if f.heads.is_empty() {
        return pt(f.bud.as_ref().map_or(f.base, |b| b.bud.base));
    }
    let sum = f
        .heads
        .iter()
        .fold([0.0, 0.0], |s, h| [s[0] + h.centre.0, s[1] + h.centre.1]);
    [sum[0] / n, sum[1] / n]
}

fn flower(
    cx: &mut OrganContext,
    plan: &mut Plan,
    organ: &Organ,
    f: &Flower,
    fill: Rgb,
) -> Vec<OrganSolid> {
    let mut out = Vec::new();
    // A grown flower has a bone of its own: some moods hang it on the other
    // side of its stem, or lift it clear of the ground, further from the
    // stem's tip than its petals could follow.
    let parent = if cx.density.grown() {
        let [x, y] = flower_seat(f);
        Parent::Req(plan.req(
            format!("flower.{}", cx.name),
            cx.parent,
            [x, y, 0.0],
            Class::Base,
        ))
    } else {
        cx.parent
    };
    let follow = Weights::Follow(parent);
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
    if cx.density.grown() {
        // A bud sits on the flower's own base.
        seats.dedup();
    }
    let half = f
        .heads
        .first()
        .and_then(|h| h.disc)
        .map_or(STALK_MIN, |d| (0.35 * d.radius).max(STALK_MIN));
    for seat in seats {
        let weights = match parent {
            // The stalk stretches from the stem to the flower's own bone.
            Parent::Req(bone) if cx.density.grown() => {
                let spine = vec![pt(organ.base), pt(seat)];
                Weights::Chain {
                    bones: vec![bone],
                    at: vec![0.0],
                    from: cx.parent,
                    blend: dist(spine[0], spine[1]),
                    spine,
                }
            }
            _ => follow.clone(),
        };
        out.extend(seat_stalk(cx, organ.base, seat, half, weights));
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
        let sheet = star_sheet(bell, &[], cx.depth.soft, cx.density)
            .or_else(|| outline_sheet(&polygon(bell), cx.depth.soft, cx.density));
        if let Some(solid) = sheet {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Petal,
                solid,
                weights: follow.clone(),
            });
        }
    }
    if let Some(rose) = &f.rose {
        if let Some(solid) = round_ball(&rose.ball, f.rim.as_ref(), 0.85, cx.density) {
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
                parent,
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

/// The ball the 2D draws as `disc`, `ratio` times as deep as wide, or with
/// the outline `rim` where it has one of its own.
fn round_ball(disc: &Disc, rim: Option<&Spline>, ratio: f64, density: Density) -> Option<Solid> {
    let own = rim.and_then(|rim| blob(pt(disc.centre), disc.radius, rim, ratio, density));
    own.or_else(|| ball(pt(disc.centre), disc.radius, ratio, density))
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
    // A mood may carry a grown flower off its stem, so it always has a stalk.
    let least = if cx.density.grown() { 0.5 } else { half };
    if gap <= least {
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
    for (k, berry) in f.berries.iter().enumerate() {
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
        if let Some(solid) = round_ball(&berry.ball, f.rims.get(k), cx.depth.berry, cx.density) {
            out.push(OrganSolid {
                colour: fill,
                look: Look::Vinyl,
                solid,
                weights: Weights::Rigid(bone),
            });
        }
    }
    if let Some(outline) = &f.outline {
        let turned = if cx.density.grown() {
            plump(outline, cx.depth.soft, cx.density)
        } else {
            None
        };
        let solid = turned.or_else(|| outline_sheet(&polygon(outline), cx.depth.soft, cx.density));
        if let Some(solid) = solid {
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
