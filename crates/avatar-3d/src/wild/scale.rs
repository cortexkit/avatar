//! The depth scale that holds welded limbs to their width and eases the
//! face's rim. The spec's height cap is realised as this scale: a smooth
//! factor on the field's depth ([`crate::mesh::Inflation::scale`]) rather
//! than a cap the surface would crease against.
//!
//! The body's height field makes a strip deeper, for its width, than a
//! round body of the same depth setting, so a welded limb comes out deeper
//! front to back than it is wide: up to about twice as deep over the Wild
//! corpus (`vectors/wild/corpus.tsv`) and probe genomes 0 to 63.
//! For each welded limb whose spine leaves the trunk, the scale takes the
//! smallest factor that brings the field's depth front to back down to
//! [`TARGET`] times the limb's full width at the spine points of the
//! middle half of its length that lie at least half a half-width outside
//! the trunk and inside the outline, but no smaller than [`LEAST_FACTOR`].
//! That factor applies in full from
//! [`BLEND`] half-widths outside the trunk and across the limb to
//! [`SIDE_IN`] half-widths from its spine, fading by a smooth step to 1 at
//! the trunk's outline and at [`SIDE_OUT`] half-widths; where limbs'
//! reaches overlap, their factors combine so that the depth is never
//! scaled below [`LEAST_FACTOR`] by limbs.
//!
//! On a body the depth floor thickens ([`super::DEPTH_FLOOR`]), the
//! field's depth is the swelled one ([`crate::mesh::Inflation::swell`]),
//! deeper than without the floor by `1 + (growth − 1)·h/h_max`, where
//! `growth` is the floor's growth of the front depth. A welded limb's
//! factor is measured against that depth, and its blend widens to
//! [`BLEND`] times the cube of that ratio at the limb's root, its last
//! spine point inside the trunk: the thicker trunk steps down to the limb
//! over a longer reach, without the creases a steeper step leaves where
//! the limb meets the trunk.
//!
//! Under the face box, the field turns near-vertical within a few units of
//! the outline, where face ink would be seen edge-on. There the scale
//! flattens the depth to [`FACE_SCALE`] from the outline to [`FACE_FLAT`]
//! units inside it, across the steep band, and rises by a smooth step to 1
//! at [`FACE_BAND`] units inside it, where the surface is gentle enough to
//! take the climb; it fades to 1 by a smooth step over [`FACE_MARGIN`]
//! units outside the face box, times the floor's growth on a body the floor
//! thickens, up to [`MARGIN_GROWTH`] times.
//!
//! Everywhere else, over the rest of the trunk included, the scale is
//! exactly 1. It is built from the layout alone (the outline, the trunk,
//! the welded limbs' spines and half-widths and the face box) and the
//! field the layout's outline gives, never from a texture or a texture
//! edge. It is worked out at the nodes of a [`STEP`]-unit grid on the right
//! half of the canvas, mirrored to the left, and smoothed between nodes by
//! a uniform cubic B-spline, so it is smooth and exactly mirror symmetric.

use avatar_svg::wild::layout::Bounds;
use avatar_svg::wild::Layout;

use super::edges::Edges;
use super::AXIS;

/// The scale grid's step, in canvas units.
pub const STEP: f64 = 2.0;

/// A scaled welded limb's depth front to back at its spine, over its full
/// width. It is under the 1.1 the limb may reach, which leaves room for
/// the grid's smoothing.
pub const TARGET: f64 = 0.95;

/// How far outside the trunk a welded limb's factor takes full effect, in
/// the limb's half-widths at the nearest spine point, on a body the depth
/// floor leaves alone.
pub const BLEND: f64 = 1.0;

/// How far across a welded limb its factor keeps full effect, in its
/// half-widths at the nearest spine point.
pub const SIDE_IN: f64 = 1.5;

/// How far across a welded limb its factor reaches at all, in its
/// half-widths at the nearest spine point.
pub const SIDE_OUT: f64 = 2.5;

/// The smallest factor a welded limb's depth is scaled by: the field makes
/// a limb at most about twice as deep as wide over the Wild corpus and probe
/// genomes, which needs
/// about 0.48, and a stronger squeeze would fold the surface where the
/// limb meets the trunk.
pub const LEAST_FACTOR: f64 = 0.4;

/// The depth's scale near the outline under the face box. A stronger
/// flattening keeps more face ink on surface turned toward the viewer, but
/// adds slope where the scale climbs back to 1; at 0.8 most faces keep
/// nine tenths of their ink on surface turned at least 65 degrees toward
/// the viewer, and the rest are listed in the Wild tests.
pub const FACE_SCALE: f64 = 0.8;

/// How far inside the outline, in canvas units, the face's flattening
/// holds in full: across the band where the field turns steep.
pub const FACE_FLAT: f64 = 4.0;

/// How far inside the outline, in canvas units, the face's flattening
/// has faded out.
pub const FACE_BAND: f64 = 16.0;

/// How far outside the face box, in canvas units, the face's flattening
/// fades out.
pub const FACE_MARGIN: f64 = 4.0;

/// The most the face's fade outside the face box widens on a body the depth
/// floor thickens, as a multiple of [`FACE_MARGIN`]. The fade widens with
/// the floor's growth, so that the deeper body's flattening eases out as
/// gently as before at the face box's edges; at twice, the flattening still
/// ends within [`FACE_MARGIN`] and four grid steps of the face box once the
/// grid's smoothing is counted.
pub const MARGIN_GROWTH: f64 = 2.0;

/// The smooth step from 0 at `e0` to 1 at `e1`.
pub(super) fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// One welded limb as the scale sees it.
struct Strip {
    spine: Vec<[f64; 2]>,
    half_widths: Vec<f64>,
    /// The factor that holds it to its width.
    factor: f64,
    /// The box beyond which the limb's factor has no effect.
    bounds: [f64; 4],
    /// How far outside the trunk its factor takes full effect, in its
    /// half-widths at the nearest spine point: [`BLEND`], widened on a
    /// body the depth floor thickens.
    blend: f64,
}

impl Strip {
    /// The distance from `p` to the spine and the half-width at the
    /// nearest spine point.
    fn nearest(&self, p: [f64; 2]) -> (f64, f64) {
        let mut best = (f64::INFINITY, 0.0);
        for k in 0..self.spine.len() - 1 {
            let (a, b) = (self.spine[k], self.spine[k + 1]);
            let ab = [b[0] - a[0], b[1] - a[1]];
            let ap = [p[0] - a[0], p[1] - a[1]];
            let l = ab[0] * ab[0] + ab[1] * ab[1];
            let u = if l > 0.0 {
                ((ap[0] * ab[0] + ap[1] * ab[1]) / l).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = [ap[0] - u * ab[0], ap[1] - u * ab[1]];
            let d = (d[0] * d[0] + d[1] * d[1]).sqrt();
            if d < best.0 {
                let w = self.half_widths[k] + u * (self.half_widths[k + 1] - self.half_widths[k]);
                best = (d, w);
            }
        }
        best
    }
}

/// The distance from `p` to the box `b`, 0 inside it.
fn box_distance(p: [f64; 2], b: Bounds) -> f64 {
    let dx = (b.left - p[0]).max(p[0] - b.right).max(0.0);
    let dy = (b.top - p[1]).max(p[1] - b.bottom).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// A Wild body's depth scale; see the module documentation.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    y0: f64,
    nx: usize,
    ny: usize,
    /// The scale at each node, row by row from `y0` down, each row from the
    /// axis right.
    nodes: Vec<f64>,
}

impl Scale {
    /// Whether the creature `layout` describes needs a scale at all: it has
    /// a face, or a welded limb whose spine leaves its trunk.
    pub fn needed(layout: &Layout) -> bool {
        let trunk = Edges::new([layout.trunk()], 0.0);
        layout.face_box().is_some()
            || layout
                .drawn_limbs()
                .any(|l| l.welded && l.spine.iter().any(|&(x, y)| !trunk.contains([x, y])))
    }

    /// The scale of the creature `layout` describes, inflated `front` deep
    /// in front and `back` behind at its deepest, swelled by `swell` (see
    /// [`crate::mesh::Inflation::swell`]) and cut at canvas height `cut`,
    /// whose field's relative height (`√(h/h_max)`) is `height`.
    pub fn new(
        layout: &Layout,
        front: f64,
        back: f64,
        cut: f64,
        swell: Option<f64>,
        height: &dyn Fn([f64; 2]) -> f64,
    ) -> Self {
        // How much deeper the body is at a point than it would be without
        // the depth floor: the floor's growth of the front depth times the
        // swell's factor there, `1 + (growth − 1)·h/h_max`. It is exactly 1
        // everywhere on a body the floor leaves alone.
        let growth = swell.map_or(1.0, |s| 1.0 / (1.0 - s));
        let deeper = |p: [f64; 2]| -> f64 {
            let r = height(p);
            1.0 + (growth - 1.0) * r * r
        };
        let face_margin = FACE_MARGIN * growth.min(MARGIN_GROWTH);
        let inside = Edges::new([layout.trunk()], 0.0);
        let widest = layout
            .drawn_limbs()
            .filter(|l| l.welded)
            .flat_map(|l| l.half_widths.iter().copied())
            .fold(0.0, f64::max);
        // No limb's blend is wider than at the body's deepest.
        let farthest = BLEND * growth * growth * growth;
        let trunk = Edges::new([layout.trunk()], farthest * widest + STEP);
        let outline = Edges::new([layout.outline()], FACE_BAND + STEP);
        let strips: Vec<Strip> = layout
            .drawn_limbs()
            .filter(|l| l.welded)
            .filter_map(|limb| {
                let spine: Vec<[f64; 2]> = limb.spine.iter().map(|&(x, y)| [x, y]).collect();
                // A limb that never leaves the trunk needs no holding down.
                let leaves = spine.iter().position(|p| !inside.contains(*p))?;
                // The limb's root: its last spine point inside the trunk.
                let root = deeper(spine[leaves.saturating_sub(1)]);
                let blend = BLEND * root * root * root;
                let mut factor: f64 = 1.0;
                let n = spine.len();
                for (k, (p, w)) in spine.iter().zip(&limb.half_widths).enumerate() {
                    // The middle half of the spine, clear of the trunk and
                    // inside the outline: near the root the body's field
                    // swells the limb, and near the tip the outline's
                    // rounding leaves a half-width that says nothing of the
                    // depth the field gives there.
                    let middle = 4 * k >= n && 4 * k <= 3 * n;
                    if !middle || -trunk.signed(*p) < 0.5 * w || outline.signed(*p) < 0.5 * w {
                        continue;
                    }
                    // The swell's factor on the depth there.
                    let swelled = deeper(*p) / growth;
                    let depth = (front + back) * height(*p) * swelled;
                    if depth > 0.0 {
                        factor = factor.min(TARGET * 2.0 * w / depth);
                    }
                }
                let factor = factor.max(LEAST_FACTOR);
                let widest = limb.half_widths.iter().copied().fold(0.0, f64::max);
                let reach = SIDE_OUT * widest + STEP;
                let mut bounds = [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ];
                for p in &spine {
                    bounds = [
                        bounds[0].min(p[0] - reach),
                        bounds[1].min(p[1] - reach),
                        bounds[2].max(p[0] + reach),
                        bounds[3].max(p[1] + reach),
                    ];
                }
                (factor < 1.0).then(|| Strip {
                    spine,
                    half_widths: limb.half_widths.clone(),
                    factor,
                    bounds,
                    blend,
                })
            })
            .collect();
        let face = layout.face_box();

        let (mut x1, mut y0, mut y1) = (AXIS, f64::INFINITY, cut);
        for &(x, y) in layout.outline() {
            x1 = x1.max(x).max(2.0 * AXIS - x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        let nx = ((x1 - AXIS) / STEP).ceil() as usize + 4;
        let y0 = (y0 / STEP).floor() * STEP - 3.0 * STEP;
        let ny = ((y1 - y0) / STEP).ceil() as usize + 4;
        let mut nodes = Vec::with_capacity(nx * ny);
        for j in 0..ny {
            for i in 0..nx {
                let p = [AXIS + i as f64 * STEP, y0 + j as f64 * STEP];
                let mut scale = 1.0;
                // How far outside the trunk the node lies; inside it, no
                // limb's factor applies.
                let outside = -trunk.signed(p);
                if outside > 0.0 {
                    // Where limbs' reaches overlap their factors combine so
                    // that the result never falls below LEAST_FACTOR: each
                    // limb's term, between its factor and 1, is mapped from
                    // [LEAST_FACTOR, 1] onto [0, 1], the mapped terms
                    // multiply, and the product is mapped back. One limb
                    // alone keeps its own term. Multiplying the terms
                    // directly let three overlapping horns squeeze the depth
                    // to a twentieth, which folded the surface there.
                    let mut product = 1.0;
                    let mut touched = false;
                    for strip in &strips {
                        let b = strip.bounds;
                        if p[0] < b[0] || p[1] < b[1] || p[0] > b[2] || p[1] > b[3] {
                            continue;
                        }
                        let (d, w) = strip.nearest(p);
                        let weight = smoothstep(0.0, strip.blend * w, outside)
                            * (1.0 - smoothstep(SIDE_IN, SIDE_OUT, d / w));
                        if weight > 0.0 {
                            let term = 1.0 - weight * (1.0 - strip.factor);
                            product *= (term - LEAST_FACTOR) / (1.0 - LEAST_FACTOR);
                            touched = true;
                        }
                    }
                    if touched {
                        scale = LEAST_FACTOR + (1.0 - LEAST_FACTOR) * product;
                    }
                }
                if let Some(face) = face {
                    let near = 1.0 - smoothstep(0.0, face_margin, box_distance(p, face));
                    if near > 0.0 {
                        let rim = 1.0 - smoothstep(FACE_FLAT, FACE_BAND, outline.signed(p));
                        scale *= 1.0 - near * rim * (1.0 - FACE_SCALE);
                    }
                }
                nodes.push(scale);
            }
        }
        Self { y0, nx, ny, nodes }
    }

    /// The scale at `p`.
    pub fn at(&self, p: [f64; 2]) -> f64 {
        let u = (p[0] - AXIS).abs() / STEP;
        let v = (p[1] - self.y0) / STEP;
        let (i, j) = (u.floor(), v.floor());
        let (wu, wv) = (b_spline(u - i), b_spline(v - j));
        let mut out = 0.0;
        let mut unscaled = true;
        for (b, wv) in wv.iter().enumerate() {
            let nj = (j as isize - 1 + b as isize).clamp(0, self.ny as isize - 1) as usize;
            for (a, wu) in wu.iter().enumerate() {
                // Column −1 is column 1's mirror image.
                let ni = (i as isize - 1 + a as isize)
                    .unsigned_abs()
                    .min(self.nx - 1);
                let node = self.nodes[nj * self.nx + ni];
                unscaled &= node == 1.0;
                out += wu * wv * node;
            }
        }
        // Where every node round the point is 1, the scale is exactly 1,
        // whatever the weights' rounding.
        if unscaled {
            1.0
        } else {
            out
        }
    }
}

/// The uniform cubic B-spline's weights of the four nodes round a point a
/// fraction `s` of the way from the second to the third.
fn b_spline(s: f64) -> [f64; 4] {
    let r = 1.0 - s;
    let (s2, s3) = (s * s, s * s * s);
    [
        r * r * r / 6.0,
        (3.0 * s3 - 6.0 * s2 + 4.0) / 6.0,
        (-3.0 * s3 + 3.0 * s2 + 3.0 * s + 1.0) / 6.0,
        s3 / 6.0,
    ]
}
