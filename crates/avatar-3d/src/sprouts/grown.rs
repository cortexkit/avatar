//! The body of a Sprout whose parts grew from its genome, as version 4 draws
//! it, and how a lopsided one is bent.
//!
//! The body is built even, its own mirror image, as the earlier versions'
//! are, and then bent as the 2D bends its drawing ([`Lopside`]). Nothing else
//! of a Sprout is built even: the 2D grows each shoot, root and coat site
//! again from the place the bend moved it to, the two of a pair each in its
//! own shape, and the layout gives them as drawn.

use avatar_sprouts::layout::{Bend, Disc, Layout, Lens};
use avatar_svg::wild::layout::Bounds;

use super::body::{convex_floor, lens_polygon, ring_of, Body, BAND_CELLS, CELL};
use super::depth::Depth;
use super::round::knob;
use super::solids::{clip, degenerate, grown};
use super::union::{union, wound};
use super::INK;
use crate::inflated::{inflate_body, inflate_uneven, islands, BodySpec, Silhouette};
use crate::mesh::{check, MeshError, Solid};
use crate::wild::grown::thickened;

/// Points each curve of a grown outline is traced with. It has twice as many
/// curves as an earlier version's, so half as many points on each.
const OUTLINE_POINTS: usize = 3;

/// How many triangles a grown body is meshed with, about, and the fewest it
/// makes do with on a creature whose plant takes most of the budget. A larger
/// body gets larger cells.
const TRIANGLES: f64 = 3700.0;
pub(super) const LEAST_TRIANGLES: usize = 2800;

/// How many triangles lie over each cell of the area inside its outline,
/// front and back, and over each cell's length of the outline. Over 300
/// random sprouts the count these give is within a tenth of the real one for
/// four in five, and never less than three quarters of it.
const AREA_TRIANGLES: f64 = 7.3;
const RIM_TRIANGLES: f64 = 19.5;

/// Whether the discs welded to the body are a berry's drupelets: too small
/// and too close together for the grid, which would leave a smooth edge.
/// Each is a solid of its own.
fn has_drupelets(layout: &Layout) -> bool {
    layout.body().kind == "berry"
}

/// A berry's drupelets as drawn: a round knob each, facing away from the
/// body, a little deeper than wide, so that they show from the side too.
pub(super) fn drupelets(layout: &Layout, ground: f64) -> Vec<Solid> {
    const DEEP: f64 = 1.5;
    if !has_drupelets(layout) {
        return Vec::new();
    }
    let ring = wound(&ring_of(&layout.drawn_body().outline, OUTLINE_POINTS));
    let discs = &layout.drawn_body().discs;
    let knobs = discs.iter().filter_map(|d| {
        let c = [d.centre.0, d.centre.1];
        knob(c, outward(&ring, c), d.radius + INK, DEEP)
    });
    knobs.filter_map(|k| clip(&k, ground)).collect()
}

/// The outward normal of the closed `ring`, wound with a positive signed
/// area, at the edge nearest to `p`.
fn outward(ring: &[[f64; 2]], p: [f64; 2]) -> [f64; 2] {
    let mut best = (f64::INFINITY, [0.0, -1.0]);
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if l == 0.0 {
            continue;
        }
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (l * l)).clamp(0.0, 1.0);
        let off = [p[0] - a[0] - t * d[0], p[1] - a[1] - t * d[1]];
        let far = off[0] * off[0] + off[1] * off[1];
        if far < best.0 {
            best = (far, [d[1] / l, -d[0] / l]);
        }
    }
    best.1
}

/// How much longer than drawn, in canvas units, a lobe is inflated, how
/// blunt at the least, and with how many points along each side.
const LOBE_END: f64 = 2.0;
const LOBE_BLUNT: f64 = 0.6;
const LOBE_POINTS: usize = 12;

/// The body of the creature `layout` describes with depth traits `depth`,
/// before the bend, standing on canvas height `ground`, with the front
/// flattened under the face canvas `face`, in at most `room` triangles.
pub(super) fn body(
    layout: &Layout,
    depth: &Depth,
    ground: f64,
    face: Option<Bounds>,
    room: usize,
) -> Result<Body, MeshError> {
    let axis = layout.axis_x();
    let trunk = wound(&grown(
        &wound(&ring_of(&layout.body().outline, OUTLINE_POINTS)),
        INK,
    ));
    // The lobes of a rosette each have a shape of their own on either side of
    // the axis, before any bend.
    let whole = layout.body().lobes.is_some();
    let rings = rings(layout, &trunk, whole);
    let (outline, joined) = if has_drupelets(layout) {
        (trunk.clone(), true)
    } else {
        union(&rings).map_or((trunk.clone(), false), |ring| (ring, true))
    };
    let tuples =
        |ring: &[[f64; 2]]| -> Vec<(f64, f64)> { ring.iter().map(|p| (p[0], p[1])).collect() };
    let floor = convex_floor(&outline, &tuples(&trunk), axis, ground, depth.front);
    let mut spec = BodySpec {
        cell: cell_for(&outline, TRIANGLES.min(0.9 * room as f64)),
        levels: crate::wild::LEVELS,
        front: depth.front,
        back: depth.back,
        floor,
        cut: ground,
    };
    let inflate = |spec: &BodySpec| {
        let silhouette = Silhouette {
            // So that the grid keeps the ends of lobes and of a taproot.
            outline: &thickened(&tuples(&outline), spec.cell),
            trunk: &tuples(&trunk),
            welded: &[],
            band: face.map(|b| face_band(layout, b, BAND_CELLS * spec.cell)),
            axis,
        };
        let made = if whole {
            inflate_uneven(&silhouette, spec)
        } else {
            inflate_body(&silhouette, spec)
        };
        made.map(|b| b.solid)
    };
    let mut solid = inflate(&spec)?;
    // Where an outline runs badly for the grid, a slightly different one
    // meshes it better.
    let triangles = solid.mesh.triangles.len();
    let sound = check::outward(&solid.mesh).is_ok() && !degenerate(&solid.mesh);
    if triangles > room || !sound {
        // The count goes with the square of the cell, nearly.
        let over = triangles as f64 / room as f64;
        spec.cell *= (1.03 * over.sqrt()).max(1.05);
        solid = inflate(&spec)?;
    }
    let found = islands::islands(&solid.mesh);
    let apart: Vec<&Vec<usize>> = found.iter().skip(1).collect();
    islands::leave_out(&mut solid, &apart);
    Ok(Body {
        solid,
        extent: rings
            .iter()
            .flatten()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |e, p| {
                [e[0].min(p[1]), e[1].max(p[1])]
            }),
        joined,
    })
}

/// The grid cell that meshes the body with the outline `ring` with about
/// `triangles` triangles, or [`CELL`] for a body that takes fewer.
fn cell_for(ring: &[[f64; 2]], triangles: f64) -> f64 {
    let (mut twice, mut length) = (0.0, 0.0);
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        twice += a[0] * b[1] - b[0] * a[1];
        length += ((b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1])).sqrt();
    }
    // How many cells to a canvas unit give the count.
    let (a, p) = (AREA_TRIANGLES * 0.5 * twice.abs(), RIM_TRIANGLES * length);
    let u = (-p + (p * p + 4.0 * a * triangles).sqrt()) / (2.0 * a);
    (1.0 / u).max(CELL)
}

/// The outlines the even body is made of: the outline `trunk`, the weld
/// discs and the lobes. Unless the `whole` body is built from its outline,
/// only what reaches the right of the axis counts, because it is built from
/// its right half.
fn rings(layout: &Layout, trunk: &[[f64; 2]], whole: bool) -> Vec<Vec<[f64; 2]>> {
    let b = layout.body();
    let axis = layout.axis_x();
    let mut rings = vec![trunk.to_vec()];
    for d in b.discs.iter().filter(|d| d.centre.0 >= axis - 1e-6) {
        rings.push(super::body::disc_ring(d));
    }
    for lens in b.lobes.iter().flat_map(|l| &l.lobes) {
        // The grid rounds the end of a lobe off, so it is given a longer and
        // a blunter one to round.
        let lens = Lens {
            length: lens.length + LOBE_END,
            roundness: lens.roundness.max(LOBE_BLUNT),
            ..*lens
        };
        let ring = wound(&lens_polygon(&lens, LOBE_POINTS));
        let centre = ring.iter().map(|p| p[0]).sum::<f64>() / ring.len() as f64;
        // One on the axis may lie a rounding error to either side of it.
        if whole || centre >= axis - 1e-6 {
            rings.push(wound(&grown(&ring, INK)));
        }
    }
    rings
}

/// The part of the even body whose front is flattened for the face that is
/// drawn in the box `b`, `margin` wider on every side. The face of a lopsided
/// body slides sideways and is not bent, while the front under it is, so this
/// covers the face before and after the slide. The body is the same on both
/// sides of its axis, so this is too.
fn face_band(layout: &Layout, b: Bounds, margin: f64) -> Bounds {
    let axis = layout.axis_x();
    let slide = layout.face_x() - axis;
    let reach = [b.left, b.right, b.left - slide, b.right - slide]
        .iter()
        .map(|x| (x - axis).abs())
        .fold(0.0, f64::max);
    Bounds {
        left: axis - reach - margin,
        top: b.top - margin,
        right: axis + reach + margin,
        bottom: b.bottom + margin,
    }
}

/// How a lopsided body is bent: as the 2D bends its outline, except that
/// each lump and lobe inflated with it moves as one piece and gets a size of
/// its own, as the 2D draws it.
#[derive(Clone, Debug)]
pub(super) struct Lopside<'a> {
    bend: &'a Bend,
    lumps: Vec<Lump>,
}

/// A lump or a lobe, which the drawing moves as one piece.
#[derive(Clone, Copy, Debug)]
struct Lump {
    /// Its middle on the even body, the unit direction it lies along, and
    /// how far it reaches from its middle along that and across it.
    middle: [f64; 2],
    along: [f64; 2],
    reach: [f64; 2],
    /// Where the drawing has its middle, and how much larger it draws the
    /// lump along and across.
    to: [f64; 2],
    grow: [f64; 2],
}

/// How far a lump's own move reaches beyond it, over its own reach.
const LUMP_REACH: f64 = 1.6;

/// How much the body's bend counts against the lumps' moves, 1 at their
/// middles. With less, a lump comes closer to where it is drawn, but its move
/// ends so suddenly beside it that the surface folds over there.
const BODY_SHARE: f64 = 0.1;

impl Lump {
    fn disc(even: &Disc, drawn: &Disc) -> Self {
        Self {
            middle: [even.centre.0, even.centre.1],
            along: [1.0, 0.0],
            reach: [even.radius; 2],
            to: [drawn.centre.0, drawn.centre.1],
            grow: [drawn.radius / even.radius; 2],
        }
    }

    fn lobe(even: &Lens, drawn: &Lens) -> Self {
        /// Where along a lobe its middle is.
        const MIDDLE: f64 = 0.55;
        let on = |lens: &Lens| {
            [
                lens.base.0 + lens.direction.0 * MIDDLE * lens.length,
                lens.base.1 + lens.direction.1 * MIDDLE * lens.length,
            ]
        };
        Self {
            middle: on(even),
            along: [even.direction.0, even.direction.1],
            reach: [MIDDLE * even.length, even.half_width],
            to: on(drawn),
            grow: [
                drawn.length / even.length,
                drawn.half_width / even.half_width,
            ],
        }
    }

    /// The place of `p` relative to the middle: along the lump and across it.
    fn local(&self, p: [f64; 2]) -> [f64; 2] {
        let d = [p[0] - self.middle[0], p[1] - self.middle[1]];
        let a = self.along;
        [d[0] * a[0] + d[1] * a[1], d[1] * a[0] - d[0] * a[1]]
    }

    /// How much the lump's own move counts at the local place `l`: 1 at its
    /// middle, falling smoothly to 0.
    fn share(&self, l: [f64; 2]) -> f64 {
        let r = [0, 1].map(|k| l[k] / (LUMP_REACH * self.reach[k]));
        let out = 1.0 - r[0] * r[0] - r[1] * r[1];
        out.max(0.0) * out.max(0.0)
    }

    /// Where the lump's own move takes the local place `l`.
    fn at(&self, l: [f64; 2]) -> [f64; 2] {
        let (a, u, v) = (self.along, l[0] * self.grow[0], l[1] * self.grow[1]);
        [
            self.to[0] + a[0] * u - a[1] * v,
            self.to[1] + a[1] * u + a[0] * v,
        ]
    }

    /// The point that the lump's own move takes to `q`.
    fn back(&self, q: [f64; 2]) -> [f64; 2] {
        let (a, d) = (self.along, [q[0] - self.to[0], q[1] - self.to[1]]);
        let u = (d[0] * a[0] + d[1] * a[1]) / self.grow[0];
        let v = (d[1] * a[0] - d[0] * a[1]) / self.grow[1];
        [
            self.middle[0] + a[0] * u - a[1] * v,
            self.middle[1] + a[1] * u + a[0] * v,
        ]
    }
}

impl<'a> Lopside<'a> {
    /// How the creature `layout` describes is bent, or `None` for an even
    /// one.
    pub fn of(layout: &'a Layout) -> Option<Self> {
        let bend = layout.bend()?;
        let (even, drawn) = (layout.body(), layout.drawn_body());
        let discs = even.discs.iter().zip(&drawn.discs);
        // A berry's drupelets are built where they are drawn.
        let discs = discs.filter(|_| !has_drupelets(layout));
        let lobes = |b: &'a avatar_sprouts::layout::Body| b.lobes.iter().flat_map(|l| &l.lobes);
        let lumps = discs
            .map(|(e, d)| Lump::disc(e, d))
            .chain(lobes(even).zip(lobes(drawn)).map(|(e, d)| Lump::lobe(e, d)))
            .collect();
        Some(Self { bend, lumps })
    }

    /// Where the drawing has the point `p` of the even body.
    pub fn at(&self, p: [f64; 2]) -> [f64; 2] {
        let q = self.bend.at((p[0], p[1]));
        let (mut all, mut off) = (BODY_SHARE, [0.0, 0.0]);
        for lump in &self.lumps {
            let l = lump.local(p);
            let share = lump.share(l);
            if share > 0.0 {
                let to = lump.at(l);
                off = [
                    off[0] + share * (to[0] - q.0),
                    off[1] + share * (to[1] - q.1),
                ];
                all += share;
            }
        }
        [q.0 + off[0] / all, q.1 + off[1] / all]
    }

    /// The point of the even body the drawing has at `q`.
    pub fn even(&self, q: [f64; 2]) -> [f64; 2] {
        /// How far apart the points lie whose difference gives the slope.
        const STEP: f64 = 0.25;
        const STEPS: usize = 40;
        let miss_at = |p: [f64; 2]| {
            let at = self.at(p);
            let miss = [q[0] - at[0], q[1] - at[1]];
            (miss, miss[0] * miss[0] + miss[1] * miss[1])
        };
        // From the place itself or from where one lump's own move would have
        // it, whichever is closest.
        let starts = std::iter::once(q).chain(self.lumps.iter().map(|lump| lump.back(q)));
        let (mut p, (mut miss, mut far)) = starts
            .map(|p| (p, miss_at(p)))
            .min_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
            .expect("there is the place itself");
        for _ in 0..STEPS {
            if far < 1e-12 {
                break;
            }
            let (at, x, y) = (
                self.at(p),
                self.at([p[0] + STEP, p[1]]),
                self.at([p[0], p[1] + STEP]),
            );
            let (a, c) = ((x[0] - at[0]) / STEP, (x[1] - at[1]) / STEP);
            let (b, d) = ((y[0] - at[0]) / STEP, (y[1] - at[1]) / STEP);
            let det = (a * d - b * c).max(0.2);
            let step = [
                (d * miss[0] - b * miss[1]) / det,
                (a * miss[1] - c * miss[0]) / det,
            ];
            // Between two lumps the slope changes fast, and a whole step may
            // lead away: it is halved until it leads closer.
            let closer = (0..12).find_map(|k| {
                let share = 1.0 / f64::from(1 << k);
                let to = [p[0] + share * step[0], p[1] + share * step[1]];
                let (miss, near) = miss_at(to);
                (near < far).then_some((to, miss, near))
            });
            let Some(next) = closer else {
                break;
            };
            (p, miss, far) = next;
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_sprouts::layout::Version;
    use avatar_svg::wild::probe_genome;

    fn crooked(seed: u64) -> Layout {
        let mut genome = Box::new(probe_genome(seed));
        // The two bytes that say how lopsided a sprout is.
        (genome[2048], genome[2051]) = (255, 255);
        Layout::from_genome(&genome, Version::V4)
    }

    /// The bend moves a lump to about where the 2D draws it, folds nowhere
    /// along the outline and has an inverse there. Only lumps that overlap,
    /// and that the drawing moves apart, end up between their places.
    #[test]
    fn a_lump_goes_where_it_is_drawn() {
        let (mut lumps, mut off_all) = (0, 0.0);
        for seed in 0..120 {
            let layout = crooked(seed);
            let lopside = Lopside::of(&layout).expect("lopsided");
            for lump in &lopside.lumps {
                let to = lopside.at(lump.middle);
                let off = [to[0] - lump.to[0], to[1] - lump.to[1]];
                let far = (off[0] * off[0] + off[1] * off[1]).sqrt();
                assert!(far < 4.0, "seed {seed}: a lump {far} off");
                lumps += 1;
                off_all += far;
            }
            for p in ring_of(&layout.body().outline, 2) {
                let to = lopside.at(p);
                let [x, y] = [[0.1, 0.0], [0.0, 0.1]]
                    .map(|d| lopside.at([p[0] + d[0], p[1] + d[1]]))
                    .map(|q| [q[0] - to[0], q[1] - to[1]]);
                let slope = (x[0] * y[1] - x[1] * y[0]) / 0.01;
                assert!(slope > 0.1, "seed {seed}: folded at {p:?}, {slope}");
                let back = lopside.even(to);
                let off = (back[0] - p[0]).abs().max((back[1] - p[1]).abs());
                assert!(off < 1e-4, "seed {seed}: {p:?} comes back {off} off");
            }
        }
        assert!(lumps > 100, "{lumps} lumps");
        let mean = off_all / f64::from(lumps);
        assert!(mean < 0.5, "lumps are {mean} off on average");
    }
}
