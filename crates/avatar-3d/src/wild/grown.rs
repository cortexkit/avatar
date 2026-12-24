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
use super::CELL;
use crate::inflated::front::Front;
use crate::inflated::islands::{islands, leave_out};
use crate::inflated::{
    inflate_body, joined, sweep_about, thin_spine, Body, BodySpec, Edges, Hinge, Silhouette, Sweep,
    Swept,
};
use crate::mesh::{Mesh, MeshError};

/// The grid cell a grown body is inflated on, in canvas units.
const GROWN_CELL: f64 = 4.0;

/// The most triangles a grown creature should have, a little less than the
/// 12,000 any creature may.
const MOST_TRIANGLES: usize = 11_800;

/// The fewest triangles of a piece of a grown body that is a part of the
/// creature rather than the last bit of a tip.
const SPECK: usize = 40;

/// How far, in canvas units, a limb's tube may stray from the line and the
/// widths of the 2D limb between its cross-sections.
const SLACK: f64 = 0.15;

/// The fewest stretches a limb's tube has down its length, so that it bends
/// smoothly between its bones.
const STRETCHES: usize = 8;

/// The farthest from the outline, in canvas units, that a limb's root looks
/// for the body's depth.
const DEEP: f64 = 24.0;

/// The body of a grown creature whose limbs have `limbs` triangles.
///
/// A creature that fills the canvas gets larger cells, which on so large a
/// body show no more than small ones do elsewhere. And where a thin neck
/// falls between the cells, so that the head on it comes apart from the
/// body, slightly smaller ones catch it.
pub(super) fn grown_body(
    silhouette: &Silhouette,
    spec: BodySpec,
    limbs: usize,
) -> Result<Body, MeshError> {
    let most = MOST_TRIANGLES.saturating_sub(limbs);
    let mut spec = BodySpec {
        cell: GROWN_CELL,
        ..spec
    };
    let inflate = |spec: &BodySpec| {
        let outline = thickened(silhouette.outline, spec.cell);
        let silhouette = Silhouette {
            outline: &outline,
            ..*silhouette
        };
        inflate_body(&silhouette, spec)
    };
    let mut made = inflate(&spec)?;
    while made.solid.mesh.triangles.len() > most && spec.cell < 2.0 * CELL {
        // The count goes with the square of the cell, nearly.
        let over = made.solid.mesh.triangles.len() as f64 / most.max(1) as f64;
        spec.cell *= 1.01 * over.sqrt();
        made = inflate(&spec)?;
    }
    let mut pieces = islands(&made.solid.mesh);
    for _ in 0..3 {
        if pieces.iter().skip(1).all(|p| p.len() < SPECK) {
            break;
        }
        spec.cell *= 0.93;
        let next = inflate(&spec)?;
        if next.solid.mesh.triangles.len() > most {
            break;
        }
        made = next;
        pieces = islands(&made.solid.mesh);
    }
    // What still lies apart is the very end of a tip, which would float over
    // the creature.
    leave_out(&mut made.solid, &pieces.iter().skip(1).collect::<Vec<_>>());
    Ok(made)
}

/// The closed outline `ring` with its thin stretches widened, both sides
/// alike, by what inflating them on cells of `cell` takes off.
///
/// The inflation smooths its field from node to node. Under that a strip
/// comes out thinner than it is, and one much thinner than two cells not at
/// all: a strip `w` wide to either side of its middle has its surface at
/// `√(w² − cell²/3)`. On a broad body that is nothing, but it takes the
/// whiskers and the ends of the horns off a creature. So a thin stretch is
/// made as much wider here. The thinnest whiskers get a little wider than
/// they are drawn, or they would fall between the nodes.
pub(crate) fn thickened(ring: &[(f64, f64)], cell: f64) -> Vec<(f64, f64)> {
    /// The widest stretch that is widened, and the least half-width one is
    /// given, over the cell.
    const WIDEST: f64 = 4.0;
    const LEAST: f64 = 0.8;
    let widest = WIDEST * cell;
    let n = ring.len();
    let edge = |i: usize| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (a, (b.0 - a.0, b.1 - a.1))
    };
    let area: f64 = (0..n)
        .map(|i| {
            let (a, d) = edge(i);
            a.0 * d.1 - a.1 * d.0
        })
        .sum();
    let turn = if area > 0.0 { 1.0 } else { -1.0 };
    // The outward normal at each point, across the line between its
    // neighbours.
    let normals: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let (a, b) = (ring[(i + n - 1) % n], ring[(i + 1) % n]);
            let d = (b.0 - a.0, b.1 - a.1);
            let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-12);
            (turn * d.1 / l, -turn * d.0 / l)
        })
        .collect();
    let mut push: Vec<f64> = (0..n)
        .map(|i| {
            // How far it is from this point straight through the body to the
            // other side, up to the width looked for.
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
            if width == widest {
                return 0.0;
            }
            let half = 0.5 * width;
            let wanted = (half * half + cell * cell / 3.0).sqrt();
            wanted.max(LEAST * cell) - half
        })
        .collect();
    if push.iter().all(|p| *p == 0.0) {
        return ring.to_vec();
    }
    // Neighbours move together, so that the widened stretch runs smoothly
    // into the rest.
    for _ in 0..6 {
        let before = push.clone();
        for i in 0..n {
            push[i] = 0.5 * before[i] + 0.25 * (before[(i + n - 1) % n] + before[(i + 1) % n]);
        }
    }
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
    /// Each limb's index in the layout, and its tubes: its stem, and a prong
    /// on either side when it is forked.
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
        // A ring of quads from each point of a line to the next, and the two
        // rounded ends.
        let tube = |line: &Line| 2 * SEGMENTS as usize * (line.spine.len() + 2);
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
/// its stem from the point its drawing reaches back to inside the body to
/// the end of its tip, then the prongs of a fork.
fn lines(limb: &Limb, outline: &Edges) -> Vec<Line> {
    let points =
        |spine: &[(f64, f64)]| -> Vec<[f64; 2]> { spine.iter().map(|&(x, y)| [x, y]).collect() };
    let (all, widths) = (points(&limb.spine), &limb.half_widths);
    let (mut root, width) = limb
        .root
        .map_or((all[0], widths[0]), |((x, y), w)| ([x, y], w));
    // Where the skin is a thin horn, the drawing's root can reach through it
    // and out again, held only by its width. A tube needs its end inside.
    if !outline.contains(root) {
        root = deeper(all[0], width, outline);
    }
    // What the body hides to both sides of the limb has no shape of its own:
    // the tube runs straight from the root to the last hidden point.
    let hidden = all
        .iter()
        .zip(widths)
        .take_while(|(p, w)| outline.signed(**p) >= **w)
        .count();
    let from = hidden.saturating_sub(1).min(all.len() - 2);
    let mut spine = all[from..].to_vec();
    let mut half_widths = widths[from..].to_vec();
    if root != spine[0] {
        spine.insert(0, root);
        half_widths.insert(0, width);
    }
    let stem = Line::new(&spine, &half_widths, STRETCHES);
    let prongs = limb
        .prongs
        .iter()
        .map(|prong| Line::new(&points(&prong.spine), &prong.half_widths, 1));
    std::iter::once(stem).chain(prongs).collect()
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
