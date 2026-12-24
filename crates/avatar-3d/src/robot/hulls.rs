//! The hulls: head, chassis and pelvis, each the 2D outline extruded with a
//! bevelled edge or, for round kinds, its right half turned on a lathe. From
//! version 4 on a flat hull is less deep where it is narrower
//! ([`super::grown::taper`]), and a round one is stacked from the outline's
//! widths, so that it may lean.

use avatar_small_robots::layout::{Frame, HullLayout};

use super::build::Builder;
use super::depth::Depth;
use super::grown::shapes::{off, simplified, simplified_outline, ROUNDNESS};
use super::grown::taper;
use super::mapping::{self, Kind, Solid};
use super::solids::{self, from_drawing, Affine, V3};
use crate::mesh::{self, Extrusion, Level, Mesh, Outline};
use crate::model::{facing, Facing};

/// Straight steps in each quarter-round bevel of a hull.
pub const BEVEL_STEPS: u32 = 3;
/// Steps round a lathed hull.
pub const LATHE_SEGMENTS: u32 = 32;

/// Builds the hulls and their parts. Each hull's projection coordinates are
/// in the 2D frame its marks layer uses: head-local for the head, and the
/// upper-body frame for the chassis and pelvis.
pub(super) fn build(b: &mut Builder) {
    let layout = b.layout;
    let d = b.depth;
    let paint = b.mats.paint();
    let head_bone = b.find("head");
    let body_bone = b.find("body");
    let elements = face_elements(b);
    let grown = layout.grown.is_some();
    let head = hull(
        &layout.head,
        0.0,
        "head",
        d.head_depth,
        0.76,
        d.head_round,
        &elements,
        grown,
    );
    b.head_half_depth = head.half_depth;
    let mut head_mesh = head.mesh;
    if grown {
        // A grown head's brows may reach its edge, as they do in the 2D
        // drawing: the face lies on the rounded edge too, up to where it
        // turns away from the front.
        for t in 0..head_mesh.triangles.len() {
            head_mesh.textured_front[t] = facing(&head_mesh, t) == Facing::Front;
        }
    }
    let place = b.drawing(Frame::Head);
    b.rigid(
        "head",
        ("head", layout.head.kind),
        "head",
        "rb-head",
        Frame::Head,
        [0.0, 0.0],
        paint,
        head_bone,
        solids::transform(head_mesh, &place),
    );
    let oy = b.oy(Frame::UpperBody);
    if let Some(chassis) = &layout.chassis {
        let made = hull(
            chassis,
            chassis.origin[1],
            "chassis",
            d.chassis_depth,
            0.72,
            d.chassis_round,
            &[],
            grown,
        );
        b.chassis_half_depth = Some(made.half_depth);
        b.rigid(
            "chassis",
            ("chassis", chassis.kind),
            "chassis",
            "rb-chassis",
            Frame::UpperBody,
            chassis.origin,
            paint,
            body_bone,
            solids::transform(made.mesh, &from_drawing(oy)),
        );
    }
    if let Some(pelvis) = &layout.pelvis {
        let made = hull(
            pelvis,
            pelvis.origin[1],
            "pelvis",
            d.chassis_depth,
            0.72,
            d.chassis_round,
            &[],
            grown,
        );
        b.rigid(
            "pelvis",
            ("pelvis", pelvis.kind),
            "pelvis",
            "rb-pelvis",
            Frame::UpperBody,
            pelvis.origin,
            paint,
            body_bone,
            solids::transform(made.mesh, &from_drawing(oy)),
        );
    }
}

/// A hull's mesh in its 2D drawing frame (x, y down, z), and half its depth.
pub(super) struct Made {
    pub mesh: Mesh,
    pub half_depth: f64,
}

/// Outline points closer than this, in robot units, to the point kept before
/// them are dropped: two rounded corners that meet give nearly equal points,
/// and an edge that short would leave no room for a bevel.
pub const MERGE: f64 = 0.01;

/// The outline of a hull in its texture frame: shifted down by `dy`, with
/// points within [`MERGE`] of the point before them (and a closing point
/// within it of the first) dropped.
pub(super) fn outline_points(h: &HullLayout, dy: f64) -> Vec<[f64; 2]> {
    let near = |a: &[f64; 2], b: &[f64; 2]| {
        let d = [a[0] - b[0], a[1] - b[1]];
        (d[0] * d[0] + d[1] * d[1]).sqrt() < MERGE
    };
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(h.outline.len());
    for p in &h.outline {
        let q = [p[0], p[1] + dy];
        if !pts.last().is_some_and(|last| near(last, &q)) {
            pts.push(q);
        }
    }
    while pts.len() > 1 && near(&pts[0], &pts[pts.len() - 1]) {
        pts.pop();
    }
    pts
}

/// Whether the mapping table lathes this hull.
pub(super) fn lathed(field: &str, kind: &str) -> bool {
    matches!(
        mapping::entry(field, kind).map(|e| e.kind),
        Some(Kind::Drawable {
            solid: Solid::Lathe,
            ..
        })
    )
}

/// Builds one hull. `ratio` is its depth trait and `low` the bottom of that
/// trait's range; `round` its rounding trait. The head's front cap must
/// contain every face element. `grown` says that the hull is one of version
/// 4's, whose outline has more points and may differ from left to right.
#[allow(clippy::too_many_arguments)]
pub(super) fn hull(
    h: &HullLayout,
    dy: f64,
    field: &str,
    ratio: f64,
    low: f64,
    round: f64,
    elements: &[(Vec<[f64; 2]>, bool)],
    grown: bool,
) -> Made {
    let pts = outline_points(h, dy);
    let width = 2.0 * h.half_width;
    if lathed(field, h.kind) {
        let ratio = Depth::lathe_ratio(ratio, low);
        let made = if grown {
            stacked(
                &pts,
                ratio,
                if field == "head" { LATHE_SEGMENTS } else { 24 },
            )
        } else {
            lathe(&pts, width, ratio)
        };
        if let Some(made) = made {
            return made;
        }
    }
    let mut depth = width * ratio;
    if !grown {
        return extrusion(&pts, width, h.height, depth, round, elements);
    }
    // Much deeper than it is wide or high, it would be a bar.
    depth = depth.min(MOST_DEEP[0] * width).min(MOST_DEEP[1] * h.height);
    // The bevel is limited by the outline's shortest steps where it bends
    // inward, and a grown outline has many: the first outline without its
    // tiniest steps that has room for nearly all of the bevel is taken, or
    // the one with the most room.
    let wanted = wanted_bevel(width, h.height, round).min(0.45 * depth);
    let side = width.min(h.height);
    let mut best: Option<(f64, Outline)> = None;
    for stray in FLAT_STRAYS {
        let fewer = simplified_outline(&pts, stray);
        let Ok(outline) = Outline::new(&fewer) else {
            continue;
        };
        let bevel = grown_bevel(&outline, wanted, side, elements);
        if best.as_ref().is_none_or(|(most, _)| bevel > *most) {
            best = Some((bevel, outline));
        }
        if bevel >= 0.9 * wanted {
            break;
        }
    }
    // With the points along its wide curves back, at the cost of up to a
    // quarter of the bevel, which hardly shows where a corner does.
    if let Some((bevel, outline)) = best.clone() {
        let mut most = 0.75 * bevel;
        for wide in WIDE_CURVES {
            let more = rounded_where_wide(&pts, outline.points(), wide * bevel);
            let Ok(rounder) = Outline::new(&more) else {
                continue;
            };
            let room = grown_bevel(&rounder, bevel, side, elements);
            if room >= most {
                (most, best) = (room, Some((room, rounder)));
            }
            if room >= 0.9 * bevel {
                break;
            }
        }
    }
    let made = match &best {
        Some((bevel, outline)) => {
            // The head is what is looked at; the other hulls are smaller.
            let steps = if field == "head" { BEVEL_STEPS } else { 2 };
            extruded(outline, depth, &[*bevel, 0.7 * bevel, 0.0], steps)
        }
        None => boxed(&pts, depth),
    };
    // The face takes the heights from the top of the eyes to the bottom of
    // the mouth, its screen included.
    let face = elements
        .iter()
        .flat_map(|(e, _)| e)
        .fold(None, |span: Option<[f64; 2]>, p| {
            let [lo, hi] = span.unwrap_or([p[1]; 2]);
            Some([lo.min(p[1]), hi.max(p[1])])
        });
    let shape = best.as_ref().map_or(&pts[..], |(_, o)| o.points());
    let profile = taper::profile(shape, made.half_depth, face);
    match mesh::deepen(made.mesh.clone(), &profile) {
        Ok(mesh) => Made { mesh, ..made },
        Err(_) => made,
    }
}

/// The deepest a grown flat hull is, as shares of its width and of its
/// height.
const MOST_DEEP: [f64; 2] = [1.1, 1.15];

/// How far the outline of a grown flat hull may stray, in robot units, when
/// points it does not need are left out: each is tried in turn.
const FLAT_STRAYS: [f64; 3] = [0.2, 0.35, 0.5];

/// How wide a curve of a hull's outline is that keeps all its points, as
/// multiples of the hull's bevel: each is tried in turn. A curve wider than
/// the bevel keeps its steps when the outline is drawn in by it; it is the
/// tight corners that have no room for them.
const WIDE_CURVES: [f64; 2] = [1.6, 4.0];

/// `kept`, some of the points of the closed outline `pts` in their order,
/// with more of them put back along its curves of at least this `radius`, so
/// that no straight piece there strays further from the outline than a round
/// part from its circle.
fn rounded_where_wide(pts: &[[f64; 2]], kept: &[[f64; 2]], radius: f64) -> Vec<[f64; 2]> {
    let n = pts.len();
    let Some(first) = pts.iter().position(|p| *p == kept[0]) else {
        return kept.to_vec();
    };
    let mut out = Vec::with_capacity(n);
    let mut at = first;
    for i in 0..kept.len() {
        let next = kept[(i + 1) % kept.len()];
        let Some(to) = (at + 1..=at + n).find(|&j| pts[j % n] == next) else {
            return kept.to_vec();
        };
        let mut spans = vec![(at, to)];
        while let Some((a, b)) = spans.pop() {
            let (p, q) = (pts[a % n], pts[b % n]);
            let far = (a + 1..b)
                .map(|j| (j, off(pts[j % n], p, q)))
                .max_by(|x, y| x.1.total_cmp(&y.1))
                .filter(|(_, d)| *d > ROUNDNESS[0]);
            let long = (q[0] - p[0]) * (q[0] - p[0]) + (q[1] - p[1]) * (q[1] - p[1]);
            match far {
                // The radius of the arc that rises `d` over a chord.
                Some((j, d)) if long / (8.0 * d) > radius => {
                    spans.extend([(j, b), (a, j)]);
                }
                _ => out.push(p),
            }
        }
        at = to;
    }
    out
}

/// How much of a grown hull's rounded edge its face must keep off, as a
/// share of the edge's width. The inner half of the edge turns away by no
/// more than 30 degrees, and a grown head's face is drawn on the edge too.
const FACE_ON_EDGE: f64 = 0.5;

/// The narrowest edge of a grown hull whose outline has room for it, as a
/// share of the hull's smaller side.
const NARROW: f64 = 0.02;

/// How wide the rounding trait asks a hull's bevel to be.
fn wanted_bevel(width: f64, height: f64, round: f64) -> f64 {
    let m = width.min(height);
    (m * 0.1 * round).max(m * 0.03)
}

/// The largest bevel, up to the rounding trait's share of the hull's
/// smaller side, that the outline allows and that keeps every face element
/// on the front cap. Zero always qualifies, because the 2D type fits every
/// face element inside the outline with a margin.
pub(super) fn clamp_bevel(
    outline: &Outline,
    width: f64,
    height: f64,
    depth: f64,
    round: f64,
    elements: &[(Vec<[f64; 2]>, bool)],
) -> f64 {
    let m = width.min(height);
    let wanted = (m * 0.1 * round).max(m * 0.03);
    let limit = (outline.max_bevel(BEVEL_STEPS) * 0.999).min(depth * 0.49);
    let fits = |bevel: f64| {
        bevel == 0.0
            || outline.inset(bevel).is_ok_and(|cap| {
                elements
                    .iter()
                    .all(|(e, closed)| inside(cap.points(), e, *closed))
            })
    };
    let mut bevel = wanted.min(limit).max(0.0);
    if fits(bevel) {
        return bevel;
    }
    let mut low = 0.0;
    for _ in 0..40 {
        let middle = 0.5 * (low + bevel);
        if fits(middle) {
            low = middle;
        } else {
            bevel = middle;
        }
    }
    low
}

/// The bevel of a grown flat hull: as much of `wanted` as its outline has
/// room for and as keeps every face element off the outer [`FACE_ON_EDGE`]
/// of it. A hull whose face reaches its very edge still gets a narrow bevel,
/// which the face bends round. `side` is the hull's smaller side.
fn grown_bevel(
    outline: &Outline,
    wanted: f64,
    side: f64,
    elements: &[(Vec<[f64; 2]>, bool)],
) -> f64 {
    let room = |bevel: f64| outline.inset(bevel).is_ok();
    let fits = |bevel: f64| {
        room(bevel)
            && outline.inset(bevel * FACE_ON_EDGE).is_ok_and(|cap| {
                elements
                    .iter()
                    .all(|(e, closed)| inside(cap.points(), e, *closed))
            })
    };
    let most = |fits: &dyn Fn(f64) -> bool, bevel: f64| {
        if fits(bevel) {
            return bevel;
        }
        // It need not be found to the last bit.
        let (mut low, mut high) = (0.0, bevel);
        for _ in 0..6 {
            let middle = 0.5 * (low + high);
            if fits(middle) {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    };
    let bevel = most(&fits, wanted);
    let least = wanted.min(NARROW * side);
    if bevel < least {
        most(&room, least)
    } else {
        bevel
    }
}

fn extrusion(
    pts: &[[f64; 2]],
    width: f64,
    height: f64,
    depth: f64,
    round: f64,
    elements: &[(Vec<[f64; 2]>, bool)],
) -> Made {
    let Ok(outline) = Outline::new(pts) else {
        return boxed(pts, depth);
    };
    let bevel = clamp_bevel(&outline, width, height, depth, round, elements);
    extruded(&outline, depth, &[bevel, 0.0], BEVEL_STEPS)
}

/// An outline extruded to `depth` with the first of these bevels that the
/// mesh module takes, each in `steps` straight steps.
fn extruded(outline: &Outline, depth: f64, bevels: &[f64], steps: u32) -> Made {
    bevels
        .iter()
        .find_map(|&bevel| {
            let spec = Extrusion {
                depth,
                bevel,
                bevel_steps: steps,
            };
            mesh::extrude(outline, &spec).ok()
        })
        .map_or_else(
            || boxed(outline.points(), depth),
            |mesh| Made {
                mesh,
                half_depth: 0.5 * depth,
            },
        )
}

/// The outline's bounding box extruded: the stand-in for an outline the
/// `mesh` module cannot take.
fn boxed(pts: &[[f64; 2]], depth: f64) -> Made {
    solids::stand_in("a box for a hull outline the mesh module refused");
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in pts {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let rect = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ];
    let outline = Outline::new(&rect).expect("a bounding rectangle is simple");
    let mesh = mesh::extrude(
        &outline,
        &Extrusion {
            depth,
            bevel: 0.0,
            bevel_steps: 1,
        },
    )
    .expect("an unbevelled rectangle is in the mesh module's domain");
    Made {
        mesh,
        half_depth: 0.5 * depth,
    }
}

/// Turns the outline's right half round its centreline (x = 0), scaled
/// along z to `ratio` of the width. `None` when the outline does not cross
/// the centreline exactly twice.
fn lathe(pts: &[[f64; 2]], width: f64, ratio: f64) -> Option<Made> {
    let profile = right_half(pts)?;
    let mesh = mesh::lathe(&profile, LATHE_SEGMENTS).ok()?;
    let mesh = solids::transform(mesh, &Affine::scale([1.0, 1.0, ratio]));
    Some(Made {
        mesh,
        half_depth: 0.5 * width * ratio,
    })
}

/// A grown round hull: a stack of level ellipses, one for each height, from
/// the outline's left edge there to its right one and `ratio` times as deep
/// as it is wide, each of `segments` steps round. An even hull's is its lathe; a lopsided one leans or
/// swells as a solid, whichever side it is seen from, and covers exactly
/// its outline from the front. `None` where a height crosses the outline
/// more than twice, as between two shoulders: no ellipse fits there.
fn stacked(pts: &[[f64; 2]], ratio: f64, segments: u32) -> Option<Made> {
    let levels = slices(pts)?;
    let depth = |[a, b]: [f64; 2]| 0.5 * (b - a) * ratio;
    let half_depth = levels.iter().map(|(_, x)| depth(*x)).fold(0.0, f64::max);
    let levels: Vec<Level> = levels
        .iter()
        .map(|&(y, x)| Level {
            ends: x.map(|x| [x, y]),
            depth: depth(x),
        })
        .collect();
    let mesh = mesh::stack(&levels, segments).ok()?;
    Some(Made { mesh, half_depth })
}

/// How deep a dip in the top of an outline and a hollow in its base may be,
/// in robot units, to be filled up rather than make the outline one no round
/// solid fits. A hollow base is hidden under the hull.
const DIP: f64 = 2.5;
const HOLLOW: f64 = 5.0;
/// How far the edges of a round hull may stray, in robot units, when points
/// they do not need are left out.
const LEVEL_STRAY: f64 = 0.2;
/// The heights a round hull may be cut at are this far apart, in robot
/// units. A ledge that slopes by a hair on one side of a lopsided hull,
/// beside a straight wall on the other, would be a band too thin to turn
/// from the one to the other; so it is level all the way round.
const HEIGHT_STEP: f64 = 0.25;

/// An outline cut across at every height that matters, from its highest
/// point to its lowest: each height with its left and right end, equal at
/// the first and the last. Where the outline runs level there are two cuts
/// at one height, the inner and the outer end of the run. `None` where a
/// height crosses the outline more than twice, beyond a dip of [`DIP`] or a
/// hollow of [`HOLLOW`].
fn slices(pts: &[[f64; 2]]) -> Option<Vec<(f64, [f64; 2])>> {
    let pts: Vec<[f64; 2]> = pts
        .iter()
        .map(|p| [p[0], (p[1] / HEIGHT_STEP).round() * HEIGHT_STEP])
        .collect();
    let n = pts.len();
    let extreme = |sign: f64| {
        // The middle of the run of points at the greatest height.
        let far = pts.iter().map(|p| sign * p[1]).fold(f64::MIN, f64::max);
        let level = |i: usize| far - sign * pts[i % n][1] < 1e-6;
        let start = (0..n).find(|&i| level(i) && !level(i + n - 1))?;
        let end = (start..start + n).take_while(|&i| level(i)).last()?;
        let x = 0.5 * (pts[start][0] + pts[end % n][0]);
        Some((start, end, [x, pts[start][1]]))
    };
    // Heights grow downward here, as in the drawing.
    let (top_from, top_to, top) = extreme(-1.0)?;
    let (low_from, low_to, low) = extreme(1.0)?;
    // The two ways round from the highest point to the lowest.
    let way = |from: usize, to: usize, step: usize| {
        let mut out = vec![top];
        let mut i = from % n;
        loop {
            out.push(pts[i]);
            if i == to % n {
                break;
            }
            i = (i + step) % n;
        }
        out.push(low);
        out
    };
    let mut ways = [way(top_to, low_from, 1), way(top_from + n, low_to, n - 1)];
    for way in &mut ways {
        // Going down, fill each dip up to the next hump's height, and past
        // the lowest rim, lower a hollow to it.
        let mut next = f64::INFINITY;
        for i in (0..way.len()).rev() {
            next = next.min(way[i][1]);
            let deep = way[i][1] - next;
            let base = low[1] - way[i][1] < HOLLOW && low[1] - next < HOLLOW;
            if deep > if base { HOLLOW } else { DIP } {
                return None;
            }
            way[i][1] = next;
        }
        *way = simplified(way, LEVEL_STRAY);
    }
    if ways[0].iter().map(|p| p[0]).sum::<f64>() / ways[0].len() as f64
        > ways[1].iter().map(|p| p[0]).sum::<f64>() / ways[1].len() as f64
    {
        ways.swap(0, 1);
    }
    let mut heights: Vec<f64> = ways.iter().flatten().map(|p| p[1]).collect();
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|a, b| *a - *b < 0.02);
    // The first and the last place a way is at a height.
    let at = |way: &[[f64; 2]], y: f64| {
        let mut found: Option<[f64; 2]> = None;
        for w in way.windows(2) {
            let ([xa, ya], [xb, yb]) = (w[0], w[1]);
            if y < ya - 0.02 || y > yb + 0.02 {
                continue;
            }
            let run = yb - ya;
            let (a, b) = if run < 0.02 {
                (xa, xb)
            } else {
                let x = xa + (xb - xa) * ((y - ya) / run).clamp(0.0, 1.0);
                (x, x)
            };
            found = Some(found.map_or([a, b], |[first, _]| [first, b]));
        }
        found
    };
    let mut out = vec![(top[1], [top[0]; 2])];
    for y in heights {
        let ([la, lb], [ra, rb]) = (at(&ways[0], y)?, at(&ways[1], y)?);
        for x in [[la, ra], [lb, rb]] {
            let (_, last) = out[out.len() - 1];
            let moved = (x[0] - last[0]).abs() + (x[1] - last[1]).abs() > 0.02;
            let height = y - out[out.len() - 1].0;
            // Left of right, and apart from the cut before.
            if x[1] - x[0] > 0.05 && (moved || height > 0.02) {
                out.push((y, x));
            }
        }
    }
    out.push((low[1], [low[0]; 2]));
    // Two cuts at one height lie inside each other, not touching at a side
    // where the outline does not run level. Three or more in a row may need
    // it, so it is done until it settles.
    for _ in 0..4 {
        for i in 1..out.len().saturating_sub(2) {
            let ((ya, a), (yb, b)) = (out[i], out[i + 1]);
            if yb - ya > 0.05 {
                continue;
            }
            let inner = if a[1] - a[0] < b[1] - b[0] { i } else { i + 1 };
            let around = if inner == i { b } else { a };
            let x = &mut out[inner].1;
            *x = [x[0].max(around[0] + 0.25), x[1].min(around[1] - 0.25)];
        }
    }
    let last = out.len() - 1;
    let mut cut = 0;
    out.retain(|(_, x)| {
        cut += 1;
        cut == 1 || cut == last + 1 || x[1] - x[0] > 0.05
    });
    let last = out.len() - 1;
    if last < 3 {
        return None;
    }
    // A slightly sloping top is highest at its edge, but its middle is
    // nearer the middle.
    for (end, next) in [(0, 1), (last, last - 1)] {
        let [a, b] = out[next].1;
        let x = out[end].1[0].clamp(a + 0.3 * (b - a), b - 0.3 * (b - a));
        out[end].1 = [x; 2];
    }
    Some(out)
}

/// The outline's part with x > 0, closed at both ends where it meets the
/// centreline, as (radius, y) lathe profile points. `None` unless those
/// points form one run round the outline.
pub(super) fn right_half(pts: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    let n = pts.len();
    let positive = pts.iter().filter(|p| p[0] > 0.0).count();
    let start = (0..n).find(|&s| pts[s][0] <= 0.0 && pts[(s + 1) % n][0] > 0.0)?;
    let mut run = Vec::with_capacity(positive);
    let mut i = (start + 1) % n;
    while pts[i][0] > 0.0 && run.len() < n {
        run.push(pts[i]);
        i = (i + 1) % n;
    }
    if run.len() != positive || run.len() < 2 {
        return None;
    }
    // Where the edge from `a` (x ≤ 0) to `b` (x > 0) meets the centreline.
    let meet = |a: [f64; 2], b: [f64; 2]| {
        if a[0] == 0.0 {
            a[1]
        } else {
            a[1] + (b[1] - a[1]) * (a[0] / (a[0] - b[0]))
        }
    };
    let first = meet(pts[start], run[0]);
    let last = meet(pts[i], run[run.len() - 1]);
    let mut profile = vec![[0.0, first]];
    profile.extend(run);
    profile.push([0.0, last]);
    profile.dedup();
    (profile.len() >= 4 && first != last).then_some(profile)
}

/// Every face element outline in head-local robot units: eye housings, the
/// mouth's contours and a screen's bezel, each with whether it is closed.
pub(super) fn face_elements(b: &Builder) -> Vec<(Vec<[f64; 2]>, bool)> {
    let f = &b.layout.face;
    let mut out: Vec<(Vec<[f64; 2]>, bool)> =
        f.eyes.iter().map(|e| (e.outline.clone(), true)).collect();
    out.extend(
        f.mouth_outlines
            .iter()
            .map(|c| (c.points.clone(), c.closed)),
    );
    if let Some(bezel) = &f.bezel_outline {
        out.push((bezel.clone(), true));
    }
    out
}

/// Whether every point of an element lies inside or on `cap`, and none of
/// its segments crosses one of `cap`'s edges.
pub(super) fn inside(cap: &[[f64; 2]], element: &[[f64; 2]], closed: bool) -> bool {
    if !element.iter().all(|p| contains(cap, *p)) {
        return false;
    }
    let n = cap.len();
    let m = element.len();
    let segments = if closed { m } else { m.saturating_sub(1) };
    (0..segments).all(|j| {
        let (p, q) = (element[j], element[(j + 1) % m]);
        (0..n).all(|i| !crosses(cap[i], cap[(i + 1) % n], p, q))
    })
}

/// Point in polygon by the even-odd rule; a point on an edge counts as in.
pub(super) fn contains(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let within = p[0] >= a[0].min(b[0])
            && p[0] <= a[0].max(b[0])
            && p[1] >= a[1].min(b[1])
            && p[1] <= a[1].max(b[1]);
        if cross == 0.0 && within {
            return true;
        }
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Whether segments ab and pq cross at a point inside both.
fn crosses(a: [f64; 2], b: [f64; 2], p: [f64; 2], q: [f64; 2]) -> bool {
    let o = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let (d1, d2) = (o(a, b, p), o(a, b, q));
    let (d3, d4) = (o(p, q, a), o(p, q, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// The model-space z of a mesh's textured front over a projection point:
/// the front-most textured-front triangle whose projection holds it.
pub(super) fn front_z(mesh: &Mesh, point: [f64; 2]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for (t, front) in mesh.triangles.iter().zip(&mesh.textured_front) {
        if !front {
            continue;
        }
        let [a, b, c] = t.map(|i| mesh.projection[i as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let w = |p: [f64; 2], q: [f64; 2]| {
            ((q[0] - p[0]) * (point[1] - p[1]) - (q[1] - p[1]) * (point[0] - p[0])) / area
        };
        let (wa, wb, wc) = (w(b, c), w(c, a), w(a, b));
        if wa < -1e-12 || wb < -1e-12 || wc < -1e-12 {
            continue;
        }
        let [za, zb, zc] = t.map(|i| mesh.positions[i as usize][2]);
        let z = wa * za + wb * zb + wc * zc;
        best = Some(best.map_or(z, |v: f64| v.max(z)));
    }
    best
}

/// The face region's centre on the head's front, in model space.
pub(super) fn face_centre(b: &Builder) -> V3 {
    let f = &b.layout.face;
    let centre = f.region.map_or(f.mouth_centre, |r| {
        [r.origin[0] + 0.5 * r.size[0], r.origin[1] + 0.5 * r.size[1]]
    });
    let head = &b.parts[0];
    let z = front_z(&head.mesh, centre).unwrap_or(b.head_half_depth * super::UNIT);
    let p = b.at(Frame::Head, centre, 0.0);
    [p[0] * super::UNIT + 0.0, p[1] * super::UNIT + 0.0, z]
}
