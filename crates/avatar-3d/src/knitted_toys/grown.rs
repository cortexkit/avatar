//! What only version 4 asks of the builder. Its toys grew from the genome:
//! their pieces turn more often down their sides, their limbs swell, bend
//! and end in points, blunt ends or balls, and some toys are lopsided.
//!
//! The solids are made as the earlier versions' are, rounds about an axis
//! and tubes along a spine. The earlier versions' meshes must stay what they
//! are, so how finely a grown toy is meshed, and how a round of a lopsided
//! one lies, is here.
//!
//! # Lopsided rounds
//!
//! The 2D bends the outline of a piece point by point and then lays its
//! rounds across the bent outline, each straight from edge to edge, with the
//! face in the middle between the edges. [`Chord`] does the same: a round
//! goes from where the bend takes its left end to where it takes its right
//! end. It stays round, about the middle between the two, and as deep for its
//! new width as the even toy's rounds are, so a side that swells does so all
//! the way round and the face stays on the foremost part of it. What the bend
//! would make of a point inside the outline is never drawn and is not used.

use avatar_svg::wild::math;

use super::rings::{add, cross, dot, scale, sub, unit};
use crate::mesh::MeshError;

/// How far, in canvas units, the sides of a finely meshed grown toy's round
/// parts may cut inside the circle they stand for: about a quarter of a pixel
/// of a toy that fills a phone's screen.
pub const SLACK: f64 = 0.06;

/// The fewest stretches a tube has down its length, so that it bends
/// smoothly between its bones.
const STRETCHES: usize = 8;

/// The least half-width, in canvas units, of the first and the last round of
/// a piece. A smaller one would make slivers of its triangles.
const LEAST_ROUND: f64 = 2.0;

/// The least way, in canvas units, along a piece's side from one round to the
/// next. The profile is given to a tenth of a unit, and round a crown its
/// points can lie so close that rounding turns them back on one another.
const LEAST_STEP: f64 = 0.3;

/// The nearest, in canvas units, two points of a tube may be.
const NEAREST: f64 = 0.15;

/// How finely a grown toy is meshed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mesh {
    /// The most canvas units between a piece's rounds.
    pub ring_step: f64,
    /// The most canvas units between columns round a piece's widest round.
    pub column_step: f64,
    /// The most canvas units between a sewn-on layer's rounds and columns.
    pub layer_step: f64,
    /// How far a round's sides may cut inside its circle: see [`SLACK`].
    pub slack: f64,
}

impl Mesh {
    /// The finest.
    pub const FINE: Self = Self {
        ring_step: 4.5,
        column_step: 7.0,
        layer_step: 2.5,
        slack: SLACK,
    };

    /// The meshing that makes about `most` triangles of a toy that has
    /// `triangles` with this one.
    pub fn coarser(self, triangles: usize, most: usize) -> Self {
        // A count goes with the square of the lengths, and a circle's slack
        // with the square of its sides' length. A little is taken off
        // because no part has fewer than a few rounds.
        let over = 1.08 * triangles as f64 / most.max(1) as f64;
        let k = over.sqrt();
        Self {
            ring_step: self.ring_step * k,
            column_step: self.column_step * k,
            layer_step: self.layer_step * k,
            slack: self.slack * over,
        }
    }
}

/// How many columns a round of radius `r` has whose sides cut no more than
/// `slack` inside it: a multiple of 4 from 8 to 32.
pub fn columns_round(r: f64, slack: f64) -> usize {
    // The sagitta of a side of a regular n-gon is r (1 - cos(pi / n)),
    // nearly r pi^2 / (2 n^2).
    let n = std::f64::consts::PI * (r.max(0.0) / (2.0 * slack)).sqrt();
    4 * ((n / 4.0).round() as usize).clamp(2, 8)
}

/// The heights and half-widths of a grown piece's rounds, crown and base
/// included: points of its profile `points`, no more than `step` apart, and
/// so many of them that no turn of the profile is cut by more than `slack`.
pub fn rounds(points: &[(f64, f64)], step: f64, slack: f64) -> Vec<(f64, f64)> {
    let last = points.len() - 1;
    let first_wide = (1..last).find(|&i| points[i].1 >= LEAST_ROUND).unwrap_or(1);
    let last_wide = (1..last)
        .rev()
        .find(|&i| points[i].1 >= LEAST_ROUND)
        .unwrap_or(last - 1);
    // How far going straight from one point to another cuts into the profile.
    let cut = |a: usize, b: usize| {
        points[a + 1..b]
            .iter()
            .map(|&p| off(p, points[a], points[b]))
            .fold(0.0, f64::max)
    };
    let mut out = vec![first_wide];
    let mut from = first_wide;
    while from < last_wide {
        let mut to = from + 1;
        while to < last_wide
            && apart(points[from], points[to + 1]) <= step
            && cut(from, to + 1) <= slack
        {
            to += 1;
        }
        out.push(to);
        from = to;
    }
    // Of two rounds too close to each other the one goes whose loss cuts less
    // off, but never the first or the last. Under a body, where the profile
    // runs nearly level, its rounding also makes it go out and straight back;
    // the round between two such goes too, or the piece would touch itself.
    while out.len() > 3 {
        let near = |a: usize, b: usize| apart(points[out[a]], points[out[b]]) < LEAST_STEP;
        if let Some(k) = (0..out.len() - 2).find(|&k| near(k, k + 2)) {
            out.remove(k + 1);
            continue;
        }
        let Some(k) = (0..out.len() - 1).find(|&k| near(k, k + 1)) else {
            break;
        };
        let loss = |k: usize| match k {
            0 => f64::INFINITY,
            k if k + 1 == out.len() => f64::INFINITY,
            k => cut(out[k - 1], out[k + 1]),
        };
        let goes = if loss(k) <= loss(k + 1) { k } else { k + 1 };
        out.remove(goes);
    }
    let ends = [points[0], points[last]];
    let between = out.into_iter().map(|k| points[k]);
    [ends[0]]
        .into_iter()
        .chain(between)
        .chain([ends[1]])
        .collect()
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    length((b.0 - a.0, b.1 - a.1))
}

fn length((a, b): (f64, f64)) -> f64 {
    (a * a + b * b).sqrt()
}

/// How far `p` lies from the segment from `a` to `b`.
pub fn off(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (d, q) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let l = d.0 * d.0 + d.1 * d.1;
    let t = if l > 0.0 {
        ((q.0 * d.0 + q.1 * d.1) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length((q.0 - d.0 * t, q.1 - d.1 * t))
}

/// Where a round of a lopsided piece lies in the plane: straight from its
/// bent left end to its bent right end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chord {
    pub middle: [f64; 2],
    /// The unit direction from the left end to the right.
    pub across: [f64; 2],
    pub half: f64,
}

impl Chord {
    /// The round `half` wide to either side of the axis `x` at height `y` of
    /// an even piece that `bend` bends.
    pub fn new(bend: &dyn Fn([f64; 2]) -> [f64; 2], x: f64, y: f64, half: f64) -> Self {
        let (l, r) = (bend([x - half, y]), bend([x + half, y]));
        let d = [r[0] - l[0], r[1] - l[1]];
        let long = (d[0] * d[0] + d[1] * d[1]).sqrt();
        Self {
            middle: [0.5 * (l[0] + r[0]), 0.5 * (l[1] + r[1])],
            across: if long > 1e-9 {
                [d[0] / long, d[1] / long]
            } else {
                [1.0, 0.0]
            },
            half: 0.5 * long,
        }
    }
}

/// A grown tube's spine and half-widths, as rounds that don't cross need them.
///
/// Many a grown limb is hardly longer than it is wide, and it bends. There the
/// rounds would cross on the inside of the bend, where the 2D's outline folds
/// over itself inside the part and doesn't show. So the inside gives way as
/// far as it must and the outside stays where it is drawn, which keeps every
/// round of a short fat limb and with them its shape.
///
/// The last stretch, as long as the tip is wide to one side, runs straight: a
/// round end or a ball is the same whichever way the rounds go through it, and
/// going straight none of it is lost.
pub fn line(spine: &[(f64, f64)], widths: &[f64]) -> Result<Line, MeshError> {
    let (spine, widths) = apart_enough(spine, widths);
    if spine.len() < 2 {
        return Err(MeshError::TooFewPoints { needed: 2 });
    }
    curbed(&with_straight_end(&spine, &widths), &widths)
}

/// A tube's middle line on the canvas and its half-width at each point of it.
type Line = (Vec<(f64, f64)>, Vec<f64>);

/// A tube's points without those that all but coincide with another: the
/// drawing's are rounded to a tenth of a unit or less, and the way between two
/// such says nothing. The root and the tip stay, so there are two at least.
/// Where a stub is shorter than that its tip is moved farther from the root, and
/// straight down where the two coincide.
fn apart_enough(spine: &[(f64, f64)], widths: &[f64]) -> Line {
    let last = spine.len() - 1;
    let mut kept: Vec<usize> = vec![0];
    for i in 1..last {
        let near = |k: usize| apart(spine[k], spine[i]) < NEAREST;
        if !near(kept[kept.len() - 1]) && !near(last) {
            kept.push(i);
        }
    }
    let mut line: Line = kept.iter().map(|&k| (spine[k], widths[k])).unzip();
    if last > 0 {
        let (root, tip) = (spine[0], spine[last]);
        let long = apart(root, tip);
        line.0.push(if kept.len() > 1 || long >= NEAREST {
            tip
        } else if long > 0.0 {
            let k = NEAREST / long;
            (root.0 + (tip.0 - root.0) * k, root.1 + (tip.1 - root.1) * k)
        } else {
            (root.0, root.1 + NEAREST)
        });
        line.1.push(widths[last]);
    }
    line
}

/// `spine` with its last stretch, as long as the tip is wide to one side,
/// straight.
fn with_straight_end(spine: &[(f64, f64)], widths: &[f64]) -> Vec<(f64, f64)> {
    let n = spine.len();
    let mut out = spine.to_vec();
    let mut left = 0.0;
    let mut from = n - 1;
    while from > 1 && left < widths[n - 1] {
        left += apart(spine[from - 1], spine[from]);
        from -= 1;
    }
    let (start, tip) = (spine[from], spine[n - 1]);
    let mut gone = 0.0;
    for i in from + 1..n {
        gone += apart(spine[i - 1], spine[i]);
        let t = gone / left.max(1e-9);
        out[i] = (
            start.0 + (tip.0 - start.0) * t,
            start.1 + (tip.1 - start.1) * t,
        );
    }
    out
}

/// The unit direction across a tube at each point of its middle line.
fn normals(spine: &[(f64, f64)]) -> Result<Vec<(f64, f64)>, MeshError> {
    let points: Vec<[f64; 3]> = spine.iter().map(|&(x, y)| [x, y, 0.0]).collect();
    let along = directions(&points, Stand::Upright)?;
    Ok(along.into_iter().map(|d| (-d[1], d[0])).collect())
}

/// A tube's middle line and half-widths, narrower from the inside of each bend
/// that is tighter than the tube is wide.
fn curbed(spine: &[(f64, f64)], widths: &[f64]) -> Result<Line, MeshError> {
    /// From one round to the next the inside of a bend moves on by at least
    /// this share of the distance the middle line does; and however tight the
    /// bend, a side keeps at least this share of its half-width.
    const ROOM: f64 = 0.3;
    const LEAST: f64 = 0.1;
    let n = spine.len();
    let normals = normals(spine)?;
    // How much of its half-width each point loses on the side its normal
    // points to and on the other.
    let mut lost = [vec![0.0_f64; n], vec![0.0_f64; n]];
    for i in 0..n - 1 {
        let (a, b) = (normals[i], normals[i + 1]);
        let turn = math::atan2(a.0 * b.1 - a.1 * b.0, a.0 * b.0 + a.1 * b.1);
        if turn.abs() < 1e-9 {
            continue;
        }
        let most = (1.0 - ROOM) * apart(spine[i], spine[i + 1]) / turn.abs();
        let inside = usize::from(turn < 0.0);
        for k in [i, i + 1] {
            let over = (widths[k] - most).clamp(0.0, (1.0 - LEAST) * widths[k]);
            lost[inside][k] = lost[inside][k].max(over);
        }
    }
    // The points beside one that gives way give way a little as well.
    for side in &mut lost {
        for _ in 0..3 {
            let before = side.clone();
            for i in 0..n {
                let around = 0.5 * before[i]
                    + 0.25 * (before[i.saturating_sub(1)] + before[(i + 1).min(n - 1)]);
                side[i] = side[i].max(around).min((1.0 - LEAST) * widths[i]);
            }
        }
    }
    Ok((0..n)
        .map(|i| {
            let (at, w) = (spine[i], widths[i]);
            let (to, from) = (w - lost[0][i], w - lost[1][i]);
            let off = 0.5 * (to - from);
            let moved = (at.0 + normals[i].0 * off, at.1 + normals[i].1 * off);
            (moved, 0.5 * (to + from))
        })
        .unzip())
}

/// How the rounds of a tube stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// Square to the way the tube goes on the canvas, however it comes forward
    /// or goes back meanwhile. From the front the tube is exactly as wide as
    /// it is drawn, and as a short fat limb climbs over its toy's flank its
    /// rounds don't tilt into one another.
    Upright,
    /// Square to the way the tube goes in space, for one that runs along the
    /// floor toward the viewer.
    Square,
}

/// The points of a tube in space it needs: the fewest between which its
/// middle and its half-widths across (`ws`) and in depth (`ds`) run straight
/// within `slack`, no more than `step` apart and in at least [`STRETCHES`]
/// stretches of about one length. A point whose round, standing as `stand`
/// says, would cut into a neighbour's is left out.
pub fn thinned(
    points: &mut Vec<[f64; 3]>,
    ws: &mut Vec<f64>,
    ds: &mut Vec<f64>,
    slack: f64,
    step: f64,
    stand: Stand,
) -> Result<(), MeshError> {
    let mut i = 1;
    while points.len() > 2 && i < points.len() {
        let d = way(points[i - 1], points[i], stand);
        if dot(d, d) >= NEAREST * NEAREST {
            i += 1;
            continue;
        }
        // The tip stays, whichever comes before it.
        let k = if i + 1 == points.len() { i - 1 } else { i };
        points.remove(k);
        ws.remove(k);
        ds.remove(k);
    }
    let n = points.len();
    let mut along = vec![0.0];
    for w in points.windows(2) {
        let d = sub(w[1], w[0]);
        along.push(along[along.len() - 1] + dot(d, d).sqrt());
    }
    let longest = (1.01 * along[n - 1] / STRETCHES as f64).min(step);
    let mut keep = vec![false; n];
    (keep[0], keep[n - 1]) = (true, true);
    let mut open = vec![(0, n - 1)];
    while let Some((a, b)) = open.pop() {
        if b - a < 2 {
            continue;
        }
        let stray = |k: usize| {
            let t = (along[k] - along[a]) / (along[b] - along[a]).max(1e-9);
            let on = add(points[a], scale(sub(points[b], points[a]), t));
            let d = sub(points[k], on);
            let width = ws[k] - (ws[a] + (ws[b] - ws[a]) * t);
            let depth = ds[k] - (ds[a] + (ds[b] - ds[a]) * t);
            dot(d, d).sqrt() + width.abs().max(depth.abs())
        };
        let worst = (a + 1..b)
            .max_by(|&i, &j| stray(i).total_cmp(&stray(j)))
            .unwrap_or(a + 1);
        let split = if stray(worst) > slack {
            worst
        } else if along[b] - along[a] > longest {
            let middle = 0.5 * (along[a] + along[b]);
            let from = |k: usize| (along[k] - middle).abs();
            (a + 1..b)
                .min_by(|&i, &j| from(i).total_cmp(&from(j)))
                .unwrap_or(worst)
        } else {
            continue;
        };
        keep[split] = true;
        open.extend([(a, split), (split, b)]);
    }
    let kept = |k: &usize| keep[*k];
    *points = (0..n).filter(kept).map(|k| points[k]).collect();
    *ws = (0..n).filter(kept).map(|k| ws[k]).collect();
    *ds = (0..n).filter(kept).map(|k| ds[k]).collect();
    while points.len() > 2 {
        let Some(k) = crossed(points, ws, ds, stand)? else {
            break;
        };
        points.remove(k);
        ws.remove(k);
        ds.remove(k);
    }
    Ok(())
}

/// The way from `a` to `b` that rounds standing as `stand` says follow.
fn way(a: [f64; 3], b: [f64; 3], stand: Stand) -> [f64; 3] {
    let d = sub(b, a);
    match stand {
        Stand::Upright => [d[0], d[1], 0.0],
        Stand::Square => d,
    }
}

/// The direction a tube goes at each of its points, the ends' included, as
/// its rounds see it that stand as `stand` says: that of the circle through
/// the point and its two neighbours, however unlike their distances are, so
/// that the rounds of a curl don't tilt into one another where the points
/// come closer.
fn directions(points: &[[f64; 3]], stand: Stand) -> Result<Vec<[f64; 3]>, MeshError> {
    let n = points.len();
    let mut steps = Vec::with_capacity(n);
    for w in points.windows(2) {
        let d = way(w[0], w[1], stand);
        steps.push((unit(d).ok_or(MeshError::Degenerate)?, dot(d, d).sqrt()));
    }
    if steps.len() < 2 {
        let only = steps
            .first()
            .ok_or(MeshError::TooFewPoints { needed: 2 })?
            .0;
        return Ok(vec![only; n]);
    }
    let mut out = vec![[0.0; 3]; n];
    for i in 1..n - 1 {
        let ((d, l), (e, m)) = (steps[i - 1], steps[i]);
        out[i] = unit(add(scale(d, m), scale(e, l))).unwrap_or(d);
    }
    // An end turns from its stretch as much as the stretch's other end does,
    // the other way.
    let end = |d: [f64; 3], t: [f64; 3]| unit(sub(scale(d, 2.0 * dot(d, t)), t)).unwrap_or(d);
    out[0] = end(steps[0].0, out[1]);
    out[n - 1] = end(steps[n - 2].0, out[n - 2]);
    Ok(out)
}

/// The frame of each of a tube's rounds: along the tube, in depth across it,
/// and to its side.
pub fn frames(points: &[[f64; 3]], stand: Stand) -> Result<Vec<[[f64; 3]; 3]>, MeshError> {
    let up = [0.0, 0.0, 1.0];
    let frame = |t: [f64; 3]| {
        let v = unit(sub(up, scale(t, dot(t, up)))).unwrap_or([0.0, 1.0, 0.0]);
        [t, v, cross(t, v)]
    };
    Ok(directions(points, stand)?.into_iter().map(frame).collect())
}

/// The first point of a tube whose round cuts into a neighbour's, or nearly.
fn crossed(
    points: &[[f64; 3]],
    ws: &[f64],
    ds: &[f64],
    stand: Stand,
) -> Result<Option<usize>, MeshError> {
    /// From one round to the next each side of the tube moves on by at least
    /// this share of the distance its middle does.
    const ROOM: f64 = 0.03;
    let n = points.len();
    let frames = frames(points, stand)?;
    for k in 0..n - 1 {
        let d = way(points[k], points[k + 1], stand);
        let l = dot(d, d).sqrt();
        let (a, b) = (frames[k], frames[k + 1]);
        for j in 0..8 {
            let turn = std::f64::consts::FRAC_PI_4 * f64::from(j);
            let (s, c) = (math::sin(turn), math::cos(turn));
            let rim = |f: &[[f64; 3]; 3], w: f64, deep: f64| {
                add(scale(f[2], w * s), scale(f[1], deep * c))
            };
            let goes = add(d, sub(rim(&b, ws[k + 1], ds[k + 1]), rim(&a, ws[k], ds[k])));
            if dot(goes, d) <= ROOM * l * l {
                return Ok(Some(if k + 2 < n { k + 1 } else { k.max(1) }));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knitted_toys::pieces::Profile;
    use avatar_knitted_toys::layout::{Layout, Version};
    use avatar_svg::wild::probe_genome;

    /// The bytes that say how lopsided a toy is, the most with both at 255.
    const LOPSIDED: [usize; 2] = [2304, 2305];

    /// However short a limb is, its line has a root and a tip apart.
    #[test]
    fn a_stub_keeps_its_root_and_its_tip() {
        let stubs: [&[(f64, f64)]; 4] = [
            // The third point is far enough from the root, and the tip too near
            // to the third.
            &[(0.0, 0.0), (0.08, 0.08), (0.17, 0.08), (0.25, 0.08)],
            &[(0.0, 0.0), (0.02, 0.0), (0.05, 0.0)],
            &[(3.0, 4.0), (3.0, 4.0)],
            &[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (2.05, 0.0)],
        ];
        for spine in stubs {
            let widths = vec![5.0; spine.len()];
            let (points, ws) = line(spine, &widths).expect("a line");
            assert!(points.len() >= 2 && points.len() == ws.len(), "{points:?}");
            for w in points.windows(2) {
                assert!(apart(w[0], w[1]) > 0.9 * NEAREST, "{points:?}");
            }
        }
    }

    /// Larger rounds have more columns, 32 at most, and their sides keep
    /// within the slack until then.
    #[test]
    fn a_round_has_as_many_columns_as_it_needs() {
        assert_eq!(columns_round(0.5, SLACK), 8);
        assert_eq!(columns_round(12.0, SLACK), 32);
        assert_eq!(columns_round(40.0, SLACK), 32);
        for r in [1.0, 2.0, 4.0, 6.0, 9.0] {
            let n = columns_round(r, SLACK) as f64;
            let cut = r * (1.0 - math::cos(std::f64::consts::PI / n));
            assert!(cut < 1.6 * SLACK, "{r}: {cut}");
        }
    }

    /// No turn of a grown piece's profile is cut off by its rounds.
    #[test]
    fn the_rounds_follow_every_turn_of_a_profile() {
        let mut most: f64 = 0.0;
        for seed in 0..200 {
            let layout = Layout::from_genome(&probe_genome(seed), Version::V4);
            for piece in layout.pieces() {
                let profile = Profile::new(piece, 0.0).points;
                let kept = rounds(&profile, Mesh::FINE.ring_step, SLACK);
                assert!(kept.len() >= 12, "{seed}: {} rounds", kept.len());
                for &p in &profile {
                    let away = kept
                        .windows(2)
                        .map(|w| off(p, w[0], w[1]))
                        .fold(f64::INFINITY, f64::min);
                    if p.1 >= 3.0 * LEAST_ROUND {
                        assert!(away <= SLACK + 1e-9, "{seed}: {away} at {p:?}");
                    }
                    if away > most {
                        println!("seed {seed}: {away} cut off at {p:?}");
                        most = away;
                    }
                }
            }
        }
        assert!(most < 1.5, "{most} cut off at a crown or a base");
    }

    /// However lopsided a toy is, no round of a piece cuts into the next: on
    /// the narrow side of the bend too, each round's end lies past the last.
    #[test]
    fn the_rounds_of_a_lopsided_piece_keep_apart() {
        let mut nearest = f64::INFINITY;
        let mut steepest: f64 = 0.0;
        for seed in 0..300 {
            let mut genome = probe_genome(seed);
            for at in LOPSIDED {
                genome[at] = 255;
            }
            let layout = Layout::from_genome(&genome, Version::V4);
            let bend = layout.bend().expect("a lopsided toy");
            for (k, piece) in layout.pieces().iter().enumerate() {
                let at = |[x, y]: [f64; 2]| {
                    let (x, y) = bend.at(k, (x, y));
                    [x, y]
                };
                let profile = Profile::new(piece, 0.0).points;
                let even = rounds(&profile, Mesh::FINE.ring_step, SLACK);
                let chords: Vec<Chord> = even
                    .iter()
                    .map(|&(y, half)| Chord::new(&at, piece.axis_x, y, half))
                    .collect();
                for (i, w) in chords.windows(2).enumerate() {
                    steepest = steepest.max(w[1].across[1].abs());
                    // Each round is a flat disc that holds the way into the
                    // picture, so two meet only where their chords cross. How
                    // far each end of the lower one lies below the upper, or
                    // the crown above the first.
                    let across = if i == 0 { w[1].across } else { w[0].across };
                    let below = |s: f64| {
                        let end =
                            |c: &Chord| [0, 1].map(|j| c.middle[j] + s * c.half * c.across[j]);
                        let (p, q) = (end(&w[0]), end(&w[1]));
                        across[0] * (q[1] - p[1]) - across[1] * (q[0] - p[0])
                    };
                    let least = below(-1.0).min(below(1.0));
                    // Where the even piece's base turns up again to its middle
                    // the rounds lie one inside the other.
                    let step = even[i + 1].0 - even[i].0;
                    let far = step > 0.05;
                    assert!(
                        least > if far { 0.0 } else { 1.5 * step.min(0.0) - 0.05 },
                        "seed {seed}, piece {k}, rounds {i} and {}: {least} after {step}",
                        i + 1
                    );
                    if far && least / step < nearest {
                        nearest = least / step;
                    }
                }
            }
        }
        println!(
            "two rounds' ends come as near as {nearest:.3} of the even piece's step; \
             the steepest round rises {steepest:.3} of its length"
        );
    }
}
