//! How the shapes of one grown part are built and laid on each other.
//!
//! A part has a frame of its own whose plane z = 0 is the plane it is drawn
//! in. Its solids (a limb, a ball at the end of a stalk) are centred on that
//! plane. What is drawn as a mark on them (the inside of an ear, a vein)
//! follows their surface. The feathers of a wing lie on each other as they
//! are drawn. A part that belongs to a limb welded into the body has only
//! marks left, which follow the body's surface. A part drawn in front of the
//! body has its plane laid on the body's front.

use avatar_svg::Rgb;
use avatar_wild_plus::layout::{AnatomyPart, DrawOrder, Geometry, PartShape, Run};
use avatar_wild_plus::Layout;

use super::solids::{ball, band, filled, settle, wire};
use super::solids::{Detail, Limb, Patch, Round, Section, STRETCHES};
use crate::inflated::{clip_floor, front::Front, joined};
use crate::mesh::{check, Mesh, Solid};
use crate::wild_plus::depth::Depth;
use crate::wild_plus::shapes::{are_mirrored, colour_of, fit, samples, soft, Context, Plane, LIFT};

/// How far a mark stands out of what it lies on, in canvas units.
const MARK: f64 = 0.45;

/// How far a mark reaches into what it lies on.
const MARK_IN: f64 = 0.7;

/// The longest stretch of a mark in canvas units, so that it follows a round
/// surface.
const MARK_STEP: f64 = 3.5;

/// The shapes made of pieces that stand on the crown each on its own.
const PERCHED: [&str; 2] = ["plates", "comb"];

/// How much deeper than it is drawn a plate of a ridge stands in the crown,
/// in canvas units.
const PLATE_ROOT: f64 = 4.0;

/// How much of the half-depths of two feathers lies between their middles.
const SHINGLE: f64 = 0.7;

/// How much deeper than a ball of its height a foot may be made, from front
/// to back.
const FOOT_DEEPER: f64 = 1.7;

/// How far a bird's toes come forward over how far they go sideways: the one
/// drawn pointing down at the viewer, then the two beside it.
const TOES: [f64; 2] = [2.2, 0.5];

/// The solids of one part.
pub(in crate::wild_plus) struct Laid {
    /// Each shape's index, colour and solid, in the order they are drawn.
    pub built: Vec<(usize, Rgb, Solid)>,
    /// How deep the part's plane lies at each point of its spine.
    pub spine_z: Vec<f64>,
}

/// What a shape of a part is built as.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// A solid centred on the part's plane.
    Solid,
    /// A solid in front of the ones before it.
    Shingle,
    /// A mark on the front of what it lies on, and with `round` on its back
    /// as well, since it goes round it.
    Mark { round: bool },
    /// A band round the limb.
    Band,
}

impl Way {
    fn of(shape: &PartShape, over: bool, limb: bool) -> Self {
        match shape.piece {
            "band" if limb && !over => Way::Band,
            "band" | "ridge" => Way::Mark { round: true },
            "inner" | "sucker" | "crease" | "rib" | "vein" | "ray" | "shine" => {
                Way::Mark { round: false }
            }
            "feather" => Way::Shingle,
            _ if over => Way::Mark { round: false },
            _ => Way::Solid,
        }
    }
}

/// Builds the shapes of `part`, whose points `at` places in the part's own
/// plane; see the module's documentation. `spine` is the part's spine as
/// drawn.
pub(in crate::wild_plus) fn lay(
    cx: &Context,
    part: &AnatomyPart,
    spine: &[[f64; 2]],
    at: &dyn Fn((f64, f64)) -> [f64; 2],
) -> Laid {
    let over = part.order == DrawOrder::Over;
    let plane = (part.order == DrawOrder::Front)
        .then(|| front_plane(cx, part, at))
        .flatten();
    // Where a point of the drawing lies in the part's plane.
    let place = |p: (f64, f64)| plane.map_or_else(|| at(p), |plane| plane.along(at(p)));
    let fallback = cx.layout.colours().body;
    let mut own = Front::new(extent(part, &place));
    let mut built: Vec<(usize, Rgb, Solid)> = Vec::new();
    // How the limb is made that a band goes round, how far it reaches past
    // the drawing's outline, and how far forward the feathers so far reach.
    let round = limb_of(cx.detail, cx.depth, part, &place).filter(|_| !over);
    let mut reached = 0.0;
    for (k, shape) in part.shapes.iter().enumerate() {
        let ratio = ratio(cx.depth, part, shape);
        let way = Way::of(shape, over, round.is_some());
        let solid = match way {
            Way::Solid | Way::Shingle => {
                let mut solid = solid(
                    cx.detail,
                    cx.cut,
                    &|mesh| Some(perch(cx, mesh)),
                    shape,
                    &place,
                    ratio,
                    cx.depth.thickness,
                );
                if let (Some(solid), Way::Shingle) = (&mut solid, way) {
                    let half = highest(&solid.mesh);
                    if !built.is_empty() {
                        reached += SHINGLE * half;
                        fan(&mut solid.mesh, at((part.root.0, part.root.1)), reached);
                    }
                    reached += SHINGLE * half;
                }
                if let (Some(solid), "toes") = (&mut solid, shape.piece) {
                    splay(solid, shape, &place, cx.cut);
                }
                solid
            }
            Way::Band => round.and_then(|(round, reach)| {
                let [from, to] = ends(shape, &place, reach)?;
                band(round, from, to, MARK)
            }),
            Way::Mark { round } => {
                let (front, back): (&Front, Option<&Front>) = if over {
                    (cx.body, Some(cx.back))
                } else {
                    (&own, None)
                };
                mark(cx.detail, shape, &place).and_then(|flat| {
                    let mut solids = vec![draped(&flat, front, 1.0, cx.cut)];
                    if round {
                        // The part's own solids are the same behind as in
                        // front.
                        solids.push(draped(&flat, back.unwrap_or(front), -1.0, cx.cut));
                    }
                    joined(solids)
                })
            }
        };
        let Some(solid) = solid else {
            continue;
        };
        if !over && !matches!(way, Way::Mark { .. }) {
            own.add(&solid.mesh);
        }
        built.push((k, colour_of(part, shape, fallback), solid));
    }
    let mut spine_z = vec![0.0; spine.len()];
    if let Some(plane) = plane {
        let forward = settle_on_body(cx, part, &plane, &built);
        for (_, _, solid) in &mut built {
            plane.turn(&mut solid.mesh, forward);
        }
        // A small foot can be drawn just below where the body ends.
        let first = built.first().map(|(_, _, solid)| &solid.mesh.positions);
        if let Some(by) = first.and_then(|p| beside(cx.body, p)) {
            for (_, _, solid) in &mut built {
                for p in &mut solid.mesh.positions {
                    *p = [p[0] + 1.3 * by[0], p[1] + 1.3 * by[1], p[2]];
                }
                settle(&mut solid.mesh);
            }
        }
        for (z, p) in spine_z.iter_mut().zip(spine) {
            *z = plane.height(at((p[0], p[1]))) + forward;
        }
    } else if over {
        for (z, p) in spine_z.iter_mut().zip(spine) {
            *z = cx.body.at(*p).unwrap_or(0.0) + LIFT;
        }
    }
    Laid { built, spine_z }
}

/// How many triangles the parts of the creature `layout` describes will
/// have, its eyes on stalks among them.
pub(super) fn triangles(layout: &Layout, depth: &Depth, detail: Detail) -> usize {
    let place = |p: (f64, f64)| [p.0, p.1];
    let of = |part: &AnatomyPart| -> usize {
        let over = part.order == DrawOrder::Over;
        let of = |shape: &PartShape| {
            let ratio = ratio(depth, part, shape);
            let (made, times) = match Way::of(shape, over, true) {
                Way::Mark { round } => (mark(detail, shape, &place), 1 + usize::from(round)),
                Way::Band => {
                    let limb = limb_of(detail, depth, part, &place);
                    let ends = limb.zip(ends(shape, &place, 0.0));
                    let made = ends.and_then(|((round, _), [a, b])| band(round, a, b, MARK));
                    (made, 1)
                }
                _ => (
                    solid(
                        detail,
                        f64::INFINITY,
                        &|_| Some(0.0),
                        shape,
                        &place,
                        ratio,
                        depth.thickness,
                    ),
                    1,
                ),
            };
            times * made.map_or(0, |made| made.mesh.triangles.len())
        };
        part.shapes.iter().map(of).sum()
    };
    // The two parts of a mirrored pair have as many.
    let parts = layout.parts();
    let axis = layout.axis_x();
    let mut count = 0;
    let mut k = 0;
    while k < parts.len() {
        let twin = parts.get(k + 1).filter(|p| p.pair == parts[k].pair);
        let twins = 1 + usize::from(twin.is_some_and(|p| are_mirrored(&parts[k], p, axis)));
        count += twins * of(&parts[k]);
        k += twins;
    }
    let eyes = layout.stalk_eyes().iter();
    let eyes = eyes.filter_map(|e| ball(detail, [0.0; 2], e.radius, 1.0));
    count + eyes.map(|e| e.mesh.triangles.len()).sum::<usize>()
}

/// How the limb is made that the bands of `part` go round, and how far it
/// reaches past the outline drawn: the first solid of the part that is a
/// single limb.
fn limb_of(
    detail: Detail,
    depth: &Depth,
    part: &AnatomyPart,
    place: &dyn Fn((f64, f64)) -> [f64; 2],
) -> Option<(Round, f64)> {
    part.shapes.iter().find_map(|shape| {
        let (Geometry::Polygon(ring), [Run::Limb { blunt }]) = (&shape.geometry, &shape.runs[..])
        else {
            return None;
        };
        if Way::of(shape, false, false) != Way::Solid {
            return None;
        }
        let ring: Vec<[f64; 2]> = ring.iter().map(|&p| place(p)).collect();
        let limb = Limb::of(&ring, *blunt, reach(shape))?;
        let thickness = limb.thickness(ratio(depth, part, shape));
        Some((limb.round(detail, thickness), reach(shape)))
    })
}

/// How deep `shape` is over its width.
fn ratio(depth: &Depth, part: &AnatomyPart, shape: &PartShape) -> f64 {
    let ratio = if soft(part.kind, shape.piece) {
        depth.soft
    } else {
        depth.sheet
    };
    if part.kind != "foot" {
        return ratio;
    }
    // A foot is drawn wide and low. As deep as it is high it would be a
    // sausage from the side and the creature would seem to fall over.
    let ring = match &shape.geometry {
        Geometry::Polygon(ring) => ring,
        Geometry::Polygons(rings) if !rings.is_empty() => &rings[0],
        _ => return ratio,
    };
    let span = |of: fn(&(f64, f64)) -> f64| {
        let of = ring.iter().map(of);
        let [lo, hi] = of.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
            [lo.min(v), hi.max(v)]
        });
        hi - lo
    };
    ratio * (0.5 + 0.5 * span(|p| p.0) / span(|p| p.1).max(1e-6)).clamp(1.0, FOOT_DEEPER)
}

/// The box round a part, with some room.
fn extent(part: &AnatomyPart, place: &dyn Fn((f64, f64)) -> [f64; 2]) -> [f64; 4] {
    const ROOM: f64 = 8.0;
    let mut points = Vec::new();
    for shape in &part.shapes {
        crate::wild_plus::shapes::shape_points(shape, &mut points);
    }
    let mut b = [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY];
    for p in points {
        let p = place((p[0], p[1]));
        b = [
            b[0].min(p[0] - ROOM),
            b[1].min(p[1] - ROOM),
            b[2].max(p[0] + ROOM),
            b[3].max(p[1] + ROOM),
        ];
    }
    if b[0] < b[2] {
        b
    } else {
        [0.0; 4]
    }
}

/// How far the outline drawn round a shape reaches past it. The solid is as
/// wide as the ink, so that shapes whose ink meets in the drawing touch. Only
/// a tube is as wide as its colour: its ink is a wider stroke all round it,
/// and the border puts that round the solid. As wide as the ink, a thin
/// stalk would be twice as thick as it is drawn, and hide its own barbs.
fn reach(shape: &PartShape) -> f64 {
    shape.outline.map_or(0.0, |o| 0.5 * o.width)
}

fn placed(ring: &[(f64, f64)], place: &dyn Fn((f64, f64)) -> [f64; 2]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = ring.iter().map(|&p| place(p)).collect();
    out.dedup();
    out
}

/// The solid of a shape about z = 0, without what lies below canvas height
/// `floor`. Its tubes are `tube` times as deep as wide. `perch` says how deep
/// a piece that stands on the crown on its own lies.
fn solid(
    detail: Detail,
    floor: f64,
    perch: &dyn Fn(&Mesh) -> Option<f64>,
    shape: &PartShape,
    place: &dyn Fn((f64, f64)) -> [f64; 2],
    ratio: f64,
    tube: f64,
) -> Option<Solid> {
    // The end of a brush has a colour of its own: drawn over the tail, it is
    // put over it like a cap.
    let cap = if shape.piece == "tail-tip" {
        0.8 * MARK
    } else {
        0.0
    };
    let reach = reach(shape) + cap;
    let run = |i: usize| shape.runs.get(i).copied().unwrap_or(Run::Free);
    match &shape.geometry {
        Geometry::Polygon(ring) => filled(detail, &placed(ring, place), run(0), reach, ratio),
        Geometry::Polygons(rings) if PERCHED.contains(&shape.piece) => {
            let pieces = rings.iter().enumerate().filter_map(|(i, ring)| {
                let ring = placed(ring, place);
                let mut solid = match run(i) {
                    Run::Limb { blunt } => {
                        let plate = Limb::of(&ring, blunt, reach)?.rooted(PLATE_ROOT);
                        plate.solid(detail, plate.thickness(ratio), 1)
                    }
                    run => filled(detail, &ring, run, reach, ratio)?,
                };
                let deep = perch(&solid.mesh)?;
                shift(&mut solid.mesh, deep);
                Some(solid)
            });
            joined(pieces.collect())
        }
        Geometry::Polygons(rings) => {
            let rings: Vec<Vec<[f64; 2]>> = rings.iter().map(|r| placed(r, place)).collect();
            let mut solids = Vec::new();
            // A limb that ends in a ball round its last point, as a claw's
            // arm does in its palm, is one solid with it.
            let palm = match (&rings[..], run(0), run(1)) {
                ([arm, palm, ..], Run::Limb { blunt }, Run::Round) => {
                    Limb::of(arm, blunt, reach).zip(ball_at_end(arm, palm))
                }
                _ => None,
            };
            // Where a short, wide arm turns sharply into its palm, the two
            // can't be one without a fold, and are two.
            let palm = palm.and_then(|(arm, r)| {
                let arm = arm.with_ball(r + reach);
                let made = arm.solid(detail, arm.thickness(ratio), STRETCHES);
                check::outward(&made.mesh).is_ok().then_some(made)
            });
            let from = if palm.is_some() { 2 } else { 0 };
            solids.extend(palm);
            for (i, ring) in rings.iter().enumerate().skip(from) {
                solids.extend(filled(detail, ring, run(i), reach, ratio));
            }
            // Each is cut on its own: cut as one, solids that run into each
            // other would share a sole. Each also lies a hair further forward
            // than the one before, or two that start at one place would share
            // an edge.
            let cut = solids.into_iter().enumerate().filter_map(|(i, mut solid)| {
                shift(&mut solid.mesh, 0.01 * i as f64);
                stood(solid, floor)
            });
            joined(cut.collect())
        }
        Geometry::Tube { path, half_widths } => {
            let widest = half_widths.iter().copied().fold(0.0, f64::max);
            let mut path = placed(path, place);
            if shape.piece == "toes" {
                // A bird's toes lie on the floor.
                for p in &mut path {
                    p[1] = p[1].min(floor - widest);
                }
            }
            if shape.piece == "tail" {
                // What a tail ends in is drawn against its ink, so the tail
                // reaches as far as that does.
                if let [.., a, b] = path[..] {
                    let k = (reach - widest).max(0.0) / apart(a, b).max(1e-9);
                    path.push([b[0] + k * (b[0] - a[0]), b[1] + k * (b[1] - a[1])]);
                }
            }
            wire(detail, &path, widest, tube, f64::INFINITY, STRETCHES)
        }
        Geometry::Line(path) => wire(detail, &placed(path, place), reach, 1.0, f64::INFINITY, 1),
        &Geometry::Disc { centre, radius } => ball(detail, place(centre), radius + reach, ratio),
        _ => None,
    }
}

/// `solid` cut off at the floor. What would leave a mere sliver above the
/// floor or below it is left out or raised: the tip of a toe that hardly
/// reaches the floor needs no sole. `None` for nothing left.
pub(in crate::wild_plus) fn stood(mut solid: Solid, floor: f64) -> Option<Solid> {
    const SLIVER: f64 = 0.4;
    let ys = solid.mesh.positions.iter().map(|p| p[1]);
    let [top, low] = ys.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], y| {
        [lo.min(y), hi.max(y)]
    });
    if floor - top < SLIVER {
        return None;
    }
    if low - floor >= SLIVER {
        // A cut close beside a corner would leave a splinter there.
        for p in &mut solid.mesh.positions {
            if (p[1] - floor).abs() < 0.6 * SLIVER {
                p[1] = floor;
            }
        }
        return clip_floor(&solid, floor);
    }
    let up = (low - floor).max(0.0);
    let positions = solid.mesh.positions.iter_mut();
    positions.for_each(|p| p[1] = (p[1] - up).min(floor));
    Some(solid)
}

/// Whether the pieces of `part` stand on the crown each on its own, as the
/// plates of a ridge and the lobes of a comb do.
pub(in crate::wild_plus) fn perched(part: &AnatomyPart) -> bool {
    let first = part.shapes.first();
    first.is_some_and(|shape| PERCHED.contains(&shape.piece))
}

/// How deep a piece that stands on the crown lies: in the middle of the body
/// where it stands. The crown can be drawn out into two thin horns, each
/// with a lobe of the comb on it.
fn perch(cx: &Context, mesh: &Mesh) -> f64 {
    let held = mesh.positions.iter().filter_map(|p| {
        let q = [p[0], p[1]];
        Some((cx.body.at(q)?, cx.back.at(q)?))
    });
    let deepest = held.max_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
    deepest.map_or(0.0, |(front, back)| 0.5 * (front - back))
}

/// The radius of the ball `ball` if its middle is where the limb `ring` ends.
fn ball_at_end(ring: &[[f64; 2]], ball: &[[f64; 2]]) -> Option<f64> {
    let n = ball.len() as f64;
    let middle = ball
        .iter()
        .fold([0.0; 2], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    let r = ball.iter().map(|p| apart(*p, middle)).sum::<f64>() / n;
    let end = ring[ring.len() / 2];
    (apart(end, middle) < 0.2 * r).then_some(r)
}

/// A mark as a flat patch about z = 0, before it is laid on anything.
fn mark(
    detail: Detail,
    shape: &PartShape,
    place: &dyn Fn((f64, f64)) -> [f64; 2],
) -> Option<Solid> {
    let step = detail.stretch(MARK_STEP);
    let patch = Patch {
        depths: [MARK, MARK_IN],
        step,
    };
    let reach = reach(shape);
    let run = |i: usize| shape.runs.get(i).copied().unwrap_or(Run::Free);
    let filled = |ring: Vec<[f64; 2]>, run: Run| match run {
        // Two cross-sections of a limb: a band that runs across it.
        Run::Limb { .. } if ring.len() == 4 => {
            let across = [ring[1], ring[2], ring[3], ring[0]];
            Limb::of(&across, false, reach).map(|limb| patch.limb(&limb))
        }
        Run::Limb { blunt } => Limb::of(&ring, blunt, reach).map(|limb| patch.limb(&limb)),
        Run::Round => patch.outline(&ring, true, reach),
        Run::Free => patch.outline(&ring, false, reach),
    };
    match &shape.geometry {
        Geometry::Polygon(ring) => filled(placed(ring, place), run(0)),
        Geometry::Polygons(rings) => {
            let patches = rings.iter().enumerate();
            let patches = patches.filter_map(|(i, ring)| filled(placed(ring, place), run(i)));
            joined(patches.collect())
        }
        Geometry::Tube { path, half_widths } => {
            let widest = half_widths.iter().copied().fold(0.0, f64::max);
            let limb = Limb::along(&placed(path, place), widest);
            limb.map(|limb| patch.limb(&limb))
        }
        Geometry::Line(path) => {
            let path = placed(path, place);
            let length: f64 = path.windows(2).map(|w| apart(w[0], w[1])).sum();
            let stretches = (length / step).ceil().max(1.0) as usize;
            wire(detail, &path, reach, 1.0, step, stretches)
        }
        &Geometry::Disc { centre, radius } => patch.disc(place(centre), radius + reach),
        _ => None,
    }
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1]];
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

/// The way from the points `positions` to the surface `on` where they come
/// nearest to it. `None` when one of them lies over it.
fn beside(on: &Front, positions: &[[f64; 3]]) -> Option<[f64; 2]> {
    if positions.iter().any(|p| on.at([p[0], p[1]]).is_some()) {
        return None;
    }
    let ways = positions.iter().filter_map(|p| {
        let q = on.nearest([p[0], p[1]])?;
        Some([q[0] - p[0], q[1] - p[1]])
    });
    let far = |by: &[f64; 2]| by[0] * by[0] + by[1] * by[1];
    ways.min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// The flat patch `flat` laid on the surface `on`: each of its points moved
/// by how far the surface reaches there. With `side` −1 it lies on the back,
/// `on` being the back turned over. One that would reach below the floor at
/// canvas height `floor` is moved up to it. Beside the surface it goes on at the
/// height of the nearest place there is.
fn draped(flat: &Solid, on: &Front, side: f64, floor: f64) -> Solid {
    /// The least height, so that a patch on the front and one on the back
    /// don't touch where the surface ends between them.
    const LEAST: f64 = 0.05;
    let mut out = flat.clone();
    let positions = &mut out.mesh.positions;
    // A patch beside the surface, such as a sucker at the very tip of an arm,
    // is moved until it lies on it.
    if let Some(by) = beside(on, positions) {
        for p in positions.iter_mut() {
            *p = [p[0] + 1.3 * by[0], p[1] + 1.3 * by[1], p[2]];
        }
    }
    let positions = &mut out.mesh.positions;
    let low = positions.iter().map(|p| p[1]).fold(floor, f64::max) - floor;
    for p in positions {
        p[1] -= low;
        let q = [p[0], p[1]];
        let height = on.at(q).or_else(|| on.nearest(q).and_then(|q| on.at(q)));
        p[2] = side * (p[2] + height.unwrap_or(0.0).max(LEAST));
    }
    if side < 0.0 {
        for t in &mut out.mesh.triangles {
            t.swap(1, 2);
        }
    }
    settle(&mut out.mesh);
    out
}

/// The two cross-sections a band runs between, on a limb that reaches
/// `reach` past the drawing's outline.
fn ends(
    shape: &PartShape,
    place: &dyn Fn((f64, f64)) -> [f64; 2],
    reach: f64,
) -> Option<[Section; 2]> {
    let Geometry::Polygon(ring) = &shape.geometry else {
        return None;
    };
    let ring: Vec<[f64; 2]> = ring.iter().map(|&p| place(p)).collect();
    let limb = Limb::of(&ring, false, reach)?;
    let [from, to] = limb.sections[..] else {
        return None;
    };
    Some([from, to])
}

/// Brings the toes of a bird's foot forward, which the drawing shows from the
/// front: the one that points at the viewer most. They have been raised onto
/// the floor at canvas height `floor`, and what has only been raised stays
/// under the leg.
fn splay(solid: &mut Solid, shape: &PartShape, place: &dyn Fn((f64, f64)) -> [f64; 2], floor: f64) {
    let Geometry::Tube { path, half_widths } = &shape.geometry else {
        return;
    };
    let radius = half_widths.iter().copied().fold(reach(shape), f64::max);
    let (ankle, by) = match path.len() {
        2 => (place(path[0]), TOES[0]),
        n => (place(path[n / 2]), TOES[1]),
    };
    let raised = (ankle[1] - (floor - radius)).max(0.0);
    for p in &mut solid.mesh.positions {
        p[2] += by * (apart([p[0], p[1]], ankle) - raised).max(0.0);
    }
    settle(&mut solid.mesh);
}

/// Moves a feather forward by `far`, but less near the wing's root at `root`,
/// where all feathers grow out of one place.
fn fan(mesh: &mut Mesh, root: [f64; 2], far: f64) {
    /// The share of the way at the root, and how far from there, in canvas
    /// units, a feather is moved all of it.
    const AT_ROOT: f64 = 0.4;
    const ALL: f64 = 14.0;
    for p in &mut mesh.positions {
        let away = (apart([p[0], p[1]], root) / ALL).min(1.0);
        p[2] += far * (AT_ROOT + (1.0 - AT_ROOT) * away);
    }
    settle(mesh);
}

fn highest(mesh: &Mesh) -> f64 {
    mesh.positions.iter().map(|p| p[2]).fold(0.0, f64::max)
}

fn shift(mesh: &mut Mesh, z: f64) {
    for p in &mut mesh.positions {
        p[2] += z;
    }
}

/// The plane a part drawn in front of the body lies in: the one that fits
/// the body's front under its first shape. A part the creature stands on
/// turns only about an upright line, so that it stays level.
fn front_plane(
    cx: &Context,
    part: &AnatomyPart,
    at: &dyn Fn((f64, f64)) -> [f64; 2],
) -> Option<Plane> {
    let shape = part.shapes.first()?;
    let points: Vec<[f64; 2]> = samples(shape).iter().map(|&p| at(p)).collect();
    if points.is_empty() {
        return None;
    }
    let stands = part.kind == "foot" || points.iter().any(|p| p[1] > cx.cut);
    let height = |p: [f64; 2]| cx.body.at(p).unwrap_or(0.0) + LIFT;
    Some(fit(&points, &height, stands))
}

/// How far a part laid in `plane` on the body's front has to come forward to
/// be seen as it is drawn, or go back to touch the body. Its first solid, in
/// the part's own plane, is the first of `built`.
fn settle_on_body(
    cx: &Context,
    part: &AnatomyPart,
    plane: &Plane,
    built: &[(usize, Rgb, Solid)],
) -> f64 {
    let Some((_, _, first)) = built.first() else {
        return 0.0;
    };
    let highest = highest(&first.mesh);
    let mut laid = first.mesh.clone();
    plane.turn(&mut laid, 0.0);
    // How far each point lies in front of the body, where it lies over it.
    let above: Vec<Option<f64>> = laid
        .positions
        .iter()
        .map(|p| cx.body.at([p[0], p[1]]).map(|z| p[2] - z - LIFT))
        .collect();
    let least = |of: &dyn Fn(&[f64; 3]) -> bool| {
        first
            .mesh
            .positions
            .iter()
            .zip(&above)
            .filter(|(p, _)| of(p))
            .filter_map(|(_, above)| *above)
            .fold(f64::INFINITY, f64::min)
    };
    if part.kind == "foot" {
        // A foot stands under the creature as far as it can: it comes
        // forward only until the body no longer hides the middle of it. Its
        // rim is thin and may sink in.
        let low = least(&|p| p[2] >= 0.55 * highest);
        return if low.is_finite() { -low } else { 0.0 };
    }
    // Any other part stands before the body by half its depth, as far as it
    // lies over it, and touches it.
    let over = above.iter().flatten().count() as f64 / above.len() as f64;
    let gap = least(&|_| true);
    let forward = 0.5 * over * highest;
    if gap.is_finite() {
        forward - gap.max(0.0)
    } else {
        forward
    }
}
