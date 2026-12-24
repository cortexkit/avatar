//! The body and the layered limbs of a creature whose parts grew from its
//! genome, as version 6 draws them.
//!
//! The solids are made as the earlier versions' are, an inflated body and
//! tubes along the limbs' lines. But a grown outline has finer shapes, a
//! grown limb has a width of its own everywhere down its length, and its tip
//! is a point, a round end or a fork. The earlier versions must stay what
//! they are, so what that needs is here and not in the code they share.

use avatar_svg::wild::layout::{Limb, Side};
use avatar_svg::wild::{math, Generation, Layout};

use super::body::SEGMENTS;
use crate::inflated::front::Front;
use crate::inflated::islands::{islands, leave_out};
use crate::inflated::{
    inflate_body, joined, smoothstep, sweep_about, thin_spine, Body, BodySpec, Edges, Hinge,
    Silhouette, Sweep, Swept,
};
use crate::mesh::{Mesh, MeshError};

/// The grid cell a grown body is inflated on, in canvas units.
const GROWN_CELL: f64 = 4.0;

/// The most triangles a grown creature may have.
const MOST_TRIANGLES: usize = 12_000;

/// The triangles a creature that would have more than that is given: the
/// cells of its body are made as large as this number needs.
const FITTED_TRIANGLES: usize = 11_800;

/// The cell on which a body that may get too many triangles is inflated
/// first, only to count them. It takes about a third of the time.
const COARSE_CELL: f64 = 8.0;

/// The share of the triangles a body may have above which [`estimated`],
/// which is up to a quarter off, can't rule out that it gets too many.
const DOUBT: f64 = 0.8;

/// How many more triangles than expected a body may get. A body's triangles
/// times its cell's square stay the same to within this from one cell to
/// another, for nearly every body large enough to need it.
const RESERVE: f64 = 1.05;

/// How far, in canvas units, a limb's tube may stray from the line and the
/// widths of the 2D limb between its cross-sections.
const SLACK: f64 = 0.15;

/// The fewest stretches a limb's tube has down its length, so that it bends
/// smoothly between its bones.
const STRETCHES: usize = 8;

/// The cosine of the sharpest turn a limb's stem may make at its start.
const ELBOW: f64 = 0.4;

/// The least width of the stub that joins such a start to the root, as a
/// share of the limb's width there. The drawing's stub is the narrower, the
/// nearer to a right angle it meets the limb.
const SLIMMEST: f64 = 0.6;

/// How deep inside the outline a limb's middle must lie somewhere, over its
/// half-width there, for the body to hold it.
const HELD: f64 = 0.5;

/// The farthest from the outline, in canvas units, that a limb's root looks
/// for the body's depth.
const DEEP: f64 = 24.0;

/// The body of a grown creature whose limbs have `limbs` triangles.
///
/// A creature that fills the canvas gets larger cells, which on so large a
/// body show no more than small ones do elsewhere. How large, one inflation
/// tells, as the number of triangles goes with the inverse square of the
/// cell. Inflating is most of the time a creature takes to build, so a body
/// that may need it is counted on coarse cells first, and then inflated once.
pub(super) fn grown_body(
    silhouette: &Silhouette,
    spec: BodySpec,
    limbs: usize,
) -> Result<Body, MeshError> {
    let most = MOST_TRIANGLES.saturating_sub(limbs) as f64;
    let fitted = FITTED_TRIANGLES.saturating_sub(limbs).max(1) as f64;
    let untwisted = untwisted(silhouette.outline);
    let inflate = |cell: f64| {
        let outline = thickened(&untwisted, cell);
        let silhouette = Silhouette {
            outline: &outline,
            ..*silhouette
        };
        inflate_body(&silhouette, &BodySpec { cell, ..spec })
    };
    let count = |body: &Body| body.solid.mesh.triangles.len() as f64;
    // The smallest cell on which a body that has `count` triangles on cells
    // of `cell` keeps within the limit.
    let fitting =
        |count: f64, cell: f64| (cell * (RESERVE * count / fitted).sqrt()).max(GROWN_CELL);
    let mut cell = GROWN_CELL;
    if estimated(&untwisted, spec.cut) > DOUBT * fitted {
        cell = fitting(count(&inflate(COARSE_CELL)?), COARSE_CELL);
    }
    let mut made = inflate(cell)?;
    // Hardly ever, the estimate or the reserve was too small.
    if count(&made) > most {
        made = inflate(fitting(count(&made), cell))?;
    }
    // What lies apart is the very end of a tip, which would float over the
    // creature.
    let pieces = islands(&made.solid.mesh);
    leave_out(&mut made.solid, &pieces.iter().skip(1).collect::<Vec<_>>());
    Ok(made)
}

/// About how many triangles the body with the outline `ring`, cut flat at
/// the height `cut`, has on cells of [`GROWN_CELL`]: a line fitted to its
/// area and its edge's length over 300 random creatures.
fn estimated(ring: &[(f64, f64)], cut: f64) -> f64 {
    let (mut area, mut edge) = (0.0, 0.0);
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let (ay, by) = (a.1.min(cut), b.1.min(cut));
        area += 0.5 * (a.0 * by - b.0 * ay);
        edge += ((b.0 - a.0) * (b.0 - a.0) + (by - ay) * (by - ay)).sqrt();
    }
    9.44 * area.abs() / (GROWN_CELL * GROWN_CELL) - 2.81 * edge / GROWN_CELL + 516.0
}

/// A closed ring's area, positive for one that runs clockwise as the drawing
/// is seen (y down).
fn area(ring: &[(f64, f64)]) -> f64 {
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            0.5 * (a.0 * b.1 - a.1 * b.0)
        })
        .sum()
}

/// The unit direction out of the body at a point of its outline whose
/// neighbours are `before` and `after`: across the line between them, to the
/// side `turn` (the sign of the outline's [`area`]) says.
fn outward(before: (f64, f64), after: (f64, f64), turn: f64) -> (f64, f64) {
    let d = (after.0 - before.0, after.1 - before.1);
    let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-12);
    (turn * d.1 / l, -turn * d.0 / l)
}

/// The closed outline `ring` without the crossings at which it goes on to
/// run the other way round.
///
/// Where the neck of a fin is drawn thinner than nothing, the outline's two
/// sides cross there, and round the fin they have changed places. The fin is
/// filled all the same, but it hangs on a single point, and what is its
/// outside for the rest of the outline is its inside. Here the two sides
/// swap back: the fin is run through the other way, and its neck is a hair
/// wide, for [`thickened`] to widen as any other. A loop that runs the same
/// way round as the rest lies inside it, and stays.
fn untwisted(ring: &[(f64, f64)]) -> Vec<(f64, f64)> {
    /// The most crossings that are taken out.
    const MOST: usize = 32;
    /// How far each side of the neck is moved out from the crossing.
    const HAIR: f64 = 0.01;
    let mut ring = ring.to_vec();
    for _ in 0..MOST {
        let n = ring.len();
        let turn = area(&ring).signum();
        let crossing = (0..n).find_map(|i| {
            (i + 2..n).find_map(|j| {
                let at = crossed(ring[i], ring[i + 1], ring[j], ring[(j + 1) % n])?;
                let mut looped = vec![at];
                looped.extend(&ring[i + 1..=j]);
                (area(&looped) * turn < 0.0).then_some((i, j, at))
            })
        });
        let Some((i, j, at)) = crossing else {
            break;
        };
        let side = |before: (f64, f64), after: (f64, f64)| {
            let out = outward(before, after, turn);
            (at.0 + HAIR * out.0, at.1 + HAIR * out.1)
        };
        let mut next = ring[..=i].to_vec();
        next.push(side(ring[i], ring[j]));
        next.extend(ring[i + 1..=j].iter().rev());
        next.push(side(ring[i + 1], ring[(j + 1) % n]));
        next.extend(&ring[j + 1..]);
        ring = next;
    }
    ring
}

/// Where the line from `a` to `b` crosses the one from `c` to `d`, if it
/// does between the ends of both.
fn crossed(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> Option<(f64, f64)> {
    let (r, s) = ((b.0 - a.0, b.1 - a.1), (d.0 - c.0, d.1 - c.1));
    let den = r.0 * s.1 - r.1 * s.0;
    if den == 0.0 {
        return None;
    }
    let q = (c.0 - a.0, c.1 - a.1);
    let t = (q.0 * s.1 - q.1 * s.0) / den;
    let u = (q.0 * r.1 - q.1 * r.0) / den;
    let within = 0.0 < t && t < 1.0 && 0.0 < u && u < 1.0;
    within.then_some((a.0 + t * r.0, a.1 + t * r.1))
}

/// The closed outline `ring` with its thin stretches widened, both sides
/// alike, by what inflating them on cells of `cell` takes off.
///
/// The inflation smooths its field from node to node. Under that a strip
/// comes out thinner than it is, and one much thinner than two cells not at
/// all: a strip `w` wide to either side of its middle has its surface at
/// `√(w² − cell²/3)`. On a broad body that is nothing, but it takes the
/// whiskers and the ends of the horns off a creature. So a thin stretch is
/// made as much wider here.
///
/// A whisker that would still fall between the nodes gets a least width.
/// That is greater near a broad part of the body, at the whisker's foot or
/// across a notch from it: past an edge the field falls as steeply as it does
/// all round there, and beside a broad part that is steeply enough to cut the
/// whisker through.
pub(crate) fn thickened(ring: &[(f64, f64)], cell: f64) -> Vec<(f64, f64)> {
    /// The widest stretch that is widened, over the cell.
    const WIDEST: f64 = 4.0;
    /// The least half-width of a stretch, and that beside a broad part, over
    /// the cell.
    const LEAST: f64 = 0.8;
    const BESIDE: f64 = 1.15;
    /// Up to how far from a broad part a stretch counts as beside it, and
    /// from how far on not at all, over the cell.
    const NEAR: f64 = 2.5;
    const FAR: f64 = 4.5;
    let widest = WIDEST * cell;
    let n = ring.len();
    let edge = |i: usize| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (a, (b.0 - a.0, b.1 - a.1))
    };
    let turn = area(ring).signum();
    let normals: Vec<(f64, f64)> = (0..n)
        .map(|i| outward(ring[(i + n - 1) % n], ring[(i + 1) % n], turn))
        .collect();
    // Half of how far it is from each point straight through the body to the
    // other side, where that is thin.
    let halves: Vec<Option<f64>> = (0..n)
        .map(|i| {
            let (p, out) = (ring[i], normals[i]);
            let mut width = widest;
            for k in 0..n {
                let (a, d) = edge(k);
                let from = (a.0 - p.0, a.1 - p.1);
                let far = widest + d.0.abs().max(d.1.abs());
                if from.0.abs().max(from.1.abs()) > far || k == i || (k + 1) % n == i {
                    continue;
                }
                // Where the way p - out * t meets the edge a + d * s.
                let den = d.0 * out.1 - d.1 * out.0;
                if den.abs() < 1e-12 {
                    continue;
                }
                let t = (from.0 * d.1 - from.1 * d.0) / den;
                let s = (from.1 * out.0 - from.0 * out.1) / den;
                if t > 1e-6 && t < width && (0.0..=1.0).contains(&s) {
                    width = t;
                }
            }
            (width < widest).then_some(0.5 * width)
        })
        .collect();
    if halves.iter().all(Option::is_none) {
        return ring.to_vec();
    }
    let level = |push: &mut Vec<f64>, passes: usize| {
        for _ in 0..passes {
            let before = push.clone();
            for i in 0..n {
                push[i] = 0.5 * before[i] + 0.25 * (before[(i + n - 1) % n] + before[(i + 1) % n]);
            }
        }
    };
    // What the inflation takes off, levelled so that a widened stretch runs
    // smoothly into the rest.
    let mut push: Vec<f64> = halves
        .iter()
        .map(|half| half.map_or(0.0, |h| (h * h + cell * cell / 3.0).sqrt() - h))
        .collect();
    level(&mut push, 6);
    // A neck is often no longer than a point or two, and levelling would
    // take its width away again, so the least widths come after it.
    let broad: Vec<(f64, f64)> = ring
        .iter()
        .zip(&halves)
        .filter_map(|(p, half)| half.is_none().then_some(*p))
        .collect();
    for ((p, half), push) in ring.iter().zip(&halves).zip(&mut push) {
        if let Some(half) = half {
            let away = broad
                .iter()
                .map(|q| (q.0 - p.0) * (q.0 - p.0) + (q.1 - p.1) * (q.1 - p.1))
                .fold(f64::INFINITY, f64::min)
                .sqrt();
            let beside = 1.0 - smoothstep(NEAR * cell, FAR * cell, away);
            let least = LEAST + (BESIDE - LEAST) * beside;
            *push = push.max(least * cell - half);
        }
    }
    level(&mut push, 1);
    ring.iter()
        .zip(normals.iter().zip(&push))
        .map(|(p, (out, push))| (p.0 + out.0 * push, p.1 + out.1 * push))
        .collect()
}

/// A tube's middle line and the half-width at each of its points.
struct Line {
    spine: Vec<[f64; 2]>,
    half_widths: Vec<f64>,
}

impl Line {
    /// The line with only the points a tube needs, in at least `stretches`
    /// stretches.
    fn new(spine: &[[f64; 2]], half_widths: &[f64], stretches: usize) -> Self {
        let (spine, half_widths) = thin_spine(spine, half_widths, SLACK, stretches);
        Self { spine, half_widths }
    }
}

/// The layered limbs of a grown creature: of each pair the right one, whose
/// mirror image is the other.
pub(super) struct GrownLimbs {
    /// Each limb's index in the layout, and its tubes: its stem, a prong on
    /// either side when it is forked, and the stubs that join it to the body
    /// where its stem doesn't.
    limbs: Vec<(usize, Vec<Line>)>,
    /// The body's outline, for how deep a point lies inside it.
    outline: Edges,
}

impl GrownLimbs {
    /// The limbs of the creature `layout` describes, or `None` for a version
    /// whose parts don't grow.
    pub fn of(layout: &Layout) -> Option<Self> {
        if layout.generation() != Generation::V6 {
            return None;
        }
        let outline = Edges::new([layout.outline()], DEEP);
        let limbs = layout
            .limbs()
            .iter()
            .enumerate()
            .filter(|(_, l)| l.drawn && !l.welded && l.side == Side::Right)
            .map(|(index, limb)| (index, lines(limb, &outline)))
            .collect();
        Some(Self { limbs, outline })
    }

    /// How many triangles the limbs and their mirror images have.
    pub fn triangles(&self) -> usize {
        // Each ring of a tube has two triangles to a segment, its share of
        // the ends counted in. The rings are one at each point of its line,
        // a quarter turn's of them round its root, and as many round its
        // tip, unless the line has the tip's shape in it and ends in a
        // point, which is no ring.
        let quarter = SEGMENTS as usize / 4 - 1;
        let tube = |line: &Line| {
            let pointed = line.half_widths.last() == Some(&0.0);
            let tip = if pointed { 0 } else { quarter + 1 };
            2 * SEGMENTS as usize * (line.spine.len() - 1 + quarter + tip)
        };
        let lines = self.limbs.iter().flat_map(|(_, lines)| lines);
        2 * lines.map(tube).sum::<usize>()
    }

    /// The tubes of the limb `index` of the layout.
    fn lines(&self, index: usize) -> &[Line] {
        let found = self.limbs.iter().find(|(i, _)| *i == index);
        found.map_or(&[], |(_, lines)| lines)
    }

    /// The solid of the limb `index` of the layout, which `along` says how
    /// to sweep: all its tubes turned about the first point of its spine as
    /// one. `None` when nothing of it stands above the floor.
    ///
    /// What reaches back into the body behind that point doesn't turn with
    /// the rest ([`eased`]): a long root under a limb that leans far back
    /// would come out through the front.
    pub fn sweep(&self, index: usize, along: &Sweep) -> Result<Option<Swept>, MeshError> {
        let hinge = Hinge::of(along.spine);
        let mut tubes = Vec::new();
        for line in self.lines(index) {
            let line = Sweep {
                spine: &line.spine,
                half_widths: &line.half_widths,
                ..*along
            };
            tubes.extend(sweep_about(&line, &hinge)?);
        }
        let mut tubes = tubes.into_iter();
        let Some(stem) = tubes.next() else {
            return Ok(None);
        };
        let solids = std::iter::once(stem.solid).chain(tubes.map(|t| t.solid));
        let Some(mut solid) = joined(solids.collect()) else {
            return Ok(None);
        };
        let mesh = &mut solid.mesh;
        for (p, n) in mesh.positions.iter_mut().zip(&mut mesh.normals) {
            let on = hinge.along([p[0], p[1]]);
            let (to, slope) = eased(on, along.half_widths[0]);
            p[2] += stem.tilt * (to - on);
            // A shear along z by f turns a normal by f's slope the other
            // way.
            let turn = stem.tilt * (slope - 1.0) * n[2];
            let m = [
                n[0] - turn * hinge.direction[0],
                n[1] - turn * hinge.direction[1],
                n[2],
            ];
            let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
            *n = m.map(|v| v / l + 0.0);
        }
        Ok(Some(Swept { solid, ..stem }))
    }

    /// How much further back than its `root_z` the limb `along` sweeps must
    /// go, 0 or below, to pass behind the parts of the body that the drawing
    /// has in front of it.
    ///
    /// A broad body hides the limb anyway. But a spire or a horn is hardly
    /// thicker than a limb that crosses it, and would show as a patch on the
    /// tube. Every limb crosses a thin rim where it leaves the body, so only
    /// a thin part that goes along with the limb for a while counts.
    pub fn set_back(&self, index: usize, along: &Sweep, body: &Mesh) -> f64 {
        /// How far up the body's front the tube may reach where the body is
        /// in front of it.
        const SHARE: f64 = 0.4;
        /// How long the stretch over which it reaches further must be, over
        /// the limb's half-width.
        const LONG: f64 = 1.6;
        let hinge = Hinge::of(along.spine);
        let tilt = math::tan(along.angle);
        let Some(Line {
            spine,
            half_widths: widths,
        }) = self.lines(index).first()
        else {
            return 0.0;
        };
        let root_width = along.half_widths[0];
        let reach = widths.iter().copied().fold(0.0, f64::max);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in spine {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - reach);
                hi[k] = hi[k].max(p[k] + reach);
            }
        }
        let mut front = Front::new([lo[0], lo[1], hi[0], hi[1]]);
        front.add(body);
        let (mut long, mut back) = (0.0, 0.0_f64);
        for k in 1..spine.len() - 1 {
            let (a, p, b) = (spine[k - 1], spine[k], spine[k + 1]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-9);
            let half = widths[k] * along.thickness;
            // How deep the limb's middle may lie, by the body's front across
            // the limb where the body is.
            let mut room = f64::INFINITY;
            for side in [-0.8, -0.4, 0.0, 0.4, 0.8] {
                let off = side * widths[k];
                let q = [p[0] - d[1] / l * off, p[1] + d[0] / l * off];
                if self.outline.signed(q) <= 0.0 {
                    continue;
                }
                let z = front.at(q).unwrap_or(0.0).max(0.0);
                room = room.min(SHARE * z - half * (1.0 - side * side).sqrt());
            }
            let middle = along.root_z + tilt * eased(hinge.along(p), root_width).0;
            if room < middle {
                long += 0.5 * l;
                back = back.min(room - middle);
            }
        }
        if long < LONG * root_width {
            return 0.0;
        }
        back.max(-1.5 * root_width * along.thickness)
    }
}

/// How far along a limb's direction a point `on` it counts for how deep the
/// limb's tilt takes it, and how fast that grows there: not at all behind
/// the limb's first point, all of it beyond, eased over `ease` to either
/// side.
pub(super) fn eased(on: f64, ease: f64) -> (f64, f64) {
    if on <= -ease {
        (0.0, 0.0)
    } else if on >= ease {
        (on, 1.0)
    } else {
        (
            (on + ease) * (on + ease) / (4.0 * ease),
            (on + ease) / (2.0 * ease),
        )
    }
}

/// The lines of the tubes of `limb`, on a body with the outline `outline`:
/// its stem, from inside the body to the end of its tip, then the prongs of a
/// fork and the stubs that join it to the body.
fn lines(limb: &Limb, outline: &Edges) -> Vec<Line> {
    let points =
        |spine: &[(f64, f64)]| -> Vec<[f64; 2]> { spine.iter().map(|&(x, y)| [x, y]).collect() };
    let (all, widths) = (points(&limb.spine), &limb.half_widths);
    let (drawn, width) = limb
        .root
        .map_or((all[0], widths[0]), |((x, y), w)| ([x, y], w));
    // What the body hides to both sides of the limb has no shape of its own:
    // the stem starts at the last hidden point.
    let hidden = all
        .iter()
        .zip(widths)
        .take_while(|(p, w)| outline.signed(**p) >= **w)
        .count();
    let from = hidden.saturating_sub(1).min(all.len() - 2);
    let mut spine = all[from..].to_vec();
    let mut half_widths = widths[from..].to_vec();
    let mut stubs = Vec::new();
    // The drawing joins the limb's start to its root. Where that goes on
    // backwards from the limb, it is a longer stem. But a limb can start
    // beside the body or point back into it. A tube round so sharp an elbow
    // would cross itself, so there the way to the root is a tube of its own,
    // as wide as the drawing makes it. A limb whose start is hidden needs
    // none.
    if drawn != spine[0] {
        let ahead = turn(drawn, spine[0], spine[1]);
        if ahead > ELBOW {
            spine.insert(0, drawn);
            half_widths.insert(0, width);
        } else if hidden == 0 {
            stubs.push((drawn, width * ahead.abs().max(SLIMMEST)));
        }
    }
    // The drawing's root can lie outside the body. Where the limb passes
    // behind a part of the body all the same, that holds it. Else only its
    // width does, and it needs another stub that ends inside.
    let held = |(p, w): (&[f64; 2], &f64)| outline.signed(*p) >= HELD * w;
    if !outline.contains(drawn) && !all.iter().zip(widths).any(held) {
        stubs.push((deeper(all[0], width, outline), width));
    }
    let start = all[from];
    let stem = Line::new(&spine, &half_widths, STRETCHES);
    let prongs = limb
        .prongs
        .iter()
        .map(|prong| Line::new(&points(&prong.spine), &prong.half_widths, 1));
    let stubs = stubs
        .into_iter()
        .map(|(root, width)| Line::new(&[root, start], &[width, width], 1));
    std::iter::once(stem).chain(prongs).chain(stubs).collect()
}

/// The cosine of the angle by which the way from `a` to `b` turns on the way
/// on to `c`: 1 for straight on, 0 for a right angle.
fn turn(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    let (d, e) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
    let length = |d: [f64; 2]| (d[0] * d[0] + d[1] * d[1]).sqrt();
    (d[0] * e[0] + d[1] * e[1]) / (length(d) * length(e)).max(1e-12)
}

/// The point near `from` where a limb `width` wide to each side has the body
/// round it: the nearest one, but a deeper one before a shallow one.
fn deeper(from: [f64; 2], width: f64, outline: &Edges) -> [f64; 2] {
    const REACH: i32 = 24;
    const STEP: f64 = 2.0;
    let mut best = (f64::INFINITY, from);
    for j in -REACH..=REACH {
        for i in -REACH..=REACH {
            let d = [f64::from(i) * STEP, f64::from(j) * STEP];
            let p = [from[0] + d[0], from[1] + d[1]];
            let depth = outline.signed(p).min(width);
            let cost = (d[0] * d[0] + d[1] * d[1]).sqrt() - 2.0 * depth;
            if depth > 0.0 && cost < best.0 {
                best = (cost, p);
            }
        }
    }
    best.1
}
