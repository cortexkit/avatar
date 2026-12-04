//! The body and the layered limbs' tubes in canvas units, before the lean
//! and the move to model space.

use std::cell::OnceCell;
use std::collections::HashMap;

use avatar_svg::wild::layout::Side;
use avatar_svg::wild::{math, Layout};

use super::depth::Depth;
use super::edges::{segment_distance, Edges};
use super::ground::ground_cut;
use super::scale::Scale;
use super::{AXIS, CELL};
use crate::mesh::{
    inflate, mirror_pair, spine_tube, DepthScale, Inflation, Mesh, MeshError, Region, Solid,
    SpineTube,
};

/// Where the inflation grid's levels next to z = 0 lie, over the cell: a
/// tenth of a cell, so that the body keeps the thin spikes, horns and limb
/// tips a 2D outline often has, which at the grid's usual half a cell
/// would be too shallow to mesh and would drop out of the silhouette.
pub const LEVELS: f64 = 0.1;

/// Points round a layered limb's tube.
pub const SEGMENTS: u32 = 16;

/// How far behind the body's middle a layered limb's tube lies, in its
/// root half-widths: the 2D draws layered limbs behind the body.
pub const TUBE_BACK: f64 = 0.12;

/// How much of the body's front depth at a layered limb's root its tube may
/// reach there, so that the body's front hides the root as the 2D does.
pub const TUBE_TUCK: f64 = 0.85;

/// The least front depth over half the trunk's widest row above the ground
/// cut. The front depth otherwise follows the largest disc inside the
/// trunk, which leaves a wide, short body thin and pointed from the side;
/// this floor keeps every body at least this share of its half-width deep
/// in front. Bodies whose largest disc is already deep enough for their
/// width are drawn as before. A body the floor thickens keeps, near its
/// rim, the depth it would have without the floor, and swells to the
/// floor's depth toward its middle ([`crate::mesh::Inflation::swell`]).
///
/// 0.40 was chosen over 0.30 when the owner compared side views of the
/// corpus and probe bodies under both floors, as the one that makes wide,
/// short bodies clearly thicker; it thickens 27 of the 77 corpus and probe
/// bodies the Wild tests build, the most by 1.83 times.
pub const DEPTH_FLOOR: f64 = 0.40;

/// A Wild body's solids in canvas units (x across, y down, z toward the
/// viewer), as [`super::shape`] returns them.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Shape {
    /// The final outline as a region.
    pub region: Region,
    /// How the body was inflated, without its depth scale.
    pub spec: Inflation<'static>,
    /// The depth scale it was inflated with, if anything needed holding
    /// down or easing.
    pub scale: Option<Scale>,
    /// The canvas y of the ground cut.
    pub cut: f64,
    /// The radius of the largest disc inside the trunk above the cut, which
    /// the front depth is measured against.
    pub thickness: f64,
    /// Half the length of the trunk's widest row above the cut, which sets
    /// the front depth's floor ([`DEPTH_FLOOR`]).
    pub half_width: f64,
    /// The inflated body.
    pub body: Solid,
    /// The layered limbs' tubes, in layout order.
    pub tubes: Vec<Tube>,
}

impl Shape {
    /// The depth scale at `p`: 1 without one.
    pub fn scale_at(&self, p: [f64; 2]) -> f64 {
        self.scale.as_ref().map_or(1.0, |s| s.at(p))
    }
}

/// One layered limb's tube.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Tube {
    /// The limb's index in [`Layout::limbs`].
    pub limb: usize,
    /// The tube, set behind the body's middle, tilted, and cut at the
    /// floor where it reaches below it.
    pub solid: Solid,
    /// The limb's spine. The tube follows it stretched from the root by
    /// 1/cos of its tilt and then tilted, so that seen from the front it
    /// spans the spine; a limb reaching below the floor is cut flat there.
    pub spine: Vec<[f64; 2]>,
    /// The tube's depth along z at its root, before the tilt.
    pub root_z: f64,
    /// How far z grows per canvas unit along the limb, from the root toward
    /// the tip: the tangent of the pair's tilt.
    pub tilt: f64,
    /// The unit direction from the root to the tip in the plane.
    pub direction: [f64; 2],
}

impl Tube {
    /// The tube's middle along z at plane point `p`.
    pub fn z_at(&self, p: [f64; 2]) -> f64 {
        let r = self.spine[0];
        self.root_z
            + self.tilt * ((p[0] - r[0]) * self.direction[0] + (p[1] - r[1]) * self.direction[1])
    }
}

/// The radius of the largest disc inside `ring` above `cut`, found on a
/// 4-unit grid and refined on a half-unit grid round the best node.
pub(super) fn thickness(ring: &[(f64, f64)], cut: f64) -> f64 {
    let edges = Edges::new([ring], 0.0);
    let segments: Vec<([f64; 2], [f64; 2])> = (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            ([a.0, a.1], [b.0, b.1])
        })
        .filter(|(a, b)| a != b)
        .collect();
    let (mut x0, mut y0, mut x1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for &(x, y) in ring {
        (x0, y0, x1) = (x0.min(x), y0.min(y), x1.max(x));
    }
    let depth = |p: [f64; 2]| {
        if p[1] <= cut && edges.contains(p) {
            segments
                .iter()
                .map(|(a, b)| segment_distance(p, *a, *b))
                .fold(f64::INFINITY, f64::min)
        } else {
            0.0
        }
    };
    let mut best = (0.0, [AXIS, y0]);
    let step = 4.0;
    let mut y = (y0 / step).floor() * step;
    while y <= cut {
        let mut x = (x0 / step).floor() * step;
        while x <= x1 {
            let d = depth([x, y]);
            if d > best.0 {
                best = (d, [x, y]);
            }
            x += step;
        }
        y += step;
    }
    let centre = best.1;
    for j in -8..=8 {
        for i in -8..=8 {
            let p = [
                centre[0] + f64::from(i) * 0.5,
                centre[1] + f64::from(j) * 0.5,
            ];
            let d = depth(p);
            if d > best.0 {
                best = (d, p);
            }
        }
    }
    best.0
}

/// Half the length of the longest row inside `ring` above `cut`: the longest
/// horizontal chord between a crossing of the ring and the next. Rows are
/// taken at each vertex's height and at the cut; between two such heights
/// each chord's length changes linearly, so the longest lies on one of them.
pub(super) fn half_width(ring: &[(f64, f64)], cut: f64) -> f64 {
    let mut rows: Vec<f64> = ring.iter().map(|p| p.1).filter(|y| *y <= cut).collect();
    rows.push(cut);
    let mut longest: f64 = 0.0;
    let mut crossings: Vec<f64> = Vec::new();
    for y in rows {
        crossings.clear();
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            // A vertex on the row counts as above it, so the ring crosses
            // the row once at a vertex it passes through, and twice at the
            // same x or not at all at a vertex where it only touches it.
            if (a.1 <= y) != (b.1 <= y) {
                crossings.push(a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1));
            }
        }
        crossings.sort_by(f64::total_cmp);
        for [left, right] in crossings.as_chunks::<2>().0 {
            longest = longest.max(right - left);
        }
    }
    0.5 * longest
}

/// The front depth of `mesh` along the line through plane point `p`: the
/// largest z where a triangle facing the front covers `p`.
pub(super) fn front_z(mesh: &Mesh, p: [f64; 2]) -> Option<f64> {
    let mut best: Option<f64> = None;
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
        let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
        let wc = 1.0 - wa - wb;
        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
            continue;
        }
        let z = wa * a[2] + wb * b[2] + wc * c[2];
        if best.is_none_or(|v| z > v) {
            best = Some(z);
        }
    }
    best
}

/// Tilts a tube rigidly by `angle` radians toward the viewer about the line
/// through `root` across `direction` in the plane, then sets it `root_z`
/// deep: a point `along` units along the limb from the root and z deep
/// moves to `along·cos − z·sin` along it and `along·sin + z·cos` deep. Its
/// normals turn with it.
fn tilt(mesh: &mut Mesh, root: [f64; 2], direction: [f64; 2], angle: f64, root_z: f64) {
    let (s, c) = (math::sin(angle), math::cos(angle));
    for p in &mut mesh.positions {
        let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
        let (a, z) = (along * c - p[2] * s, along * s + p[2] * c);
        *p = [
            p[0] + direction[0] * (a - along),
            p[1] + direction[1] * (a - along),
            z + root_z,
        ]
        .map(|v| v + 0.0);
    }
    for n in &mut mesh.normals {
        let along = n[0] * direction[0] + n[1] * direction[1];
        let (a, z) = (along * c - n[2] * s, along * s + n[2] * c);
        *n = [
            n[0] + direction[0] * (a - along),
            n[1] + direction[1] * (a - along),
            z,
        ]
        .map(|v| v + 0.0);
    }
    for (q, p) in mesh.projection.iter_mut().zip(&mesh.positions) {
        *q = [p[0], p[1]];
    }
}

/// The body and tubes; see [`super::shape`].
pub(super) fn shape(layout: &Layout, depth: &Depth) -> Result<Shape, MeshError> {
    let ring: Vec<[f64; 2]> = layout.outline().iter().map(|&(x, y)| [x, y]).collect();
    let region = Region::new(&[ring])?;
    let cut = ground_cut(layout);
    let thickness = thickness(layout.trunk(), cut);
    let half_width = half_width(layout.trunk(), cut);
    let unfloored = depth.front * thickness;
    let front = unfloored.max(DEPTH_FLOOR * half_width);
    let back = depth.back * front;
    // A body the floor thickens keeps, near its rim, the depth it would have
    // without the floor, and swells to the floor's depth toward its middle:
    // the face's rim stays turned toward the viewer as before.
    let swell = (front > unfloored).then(|| 1.0 - unfloored / front);
    let spec = Inflation {
        cell: CELL,
        front,
        back,
        base: Some(cut),
        axis: Some(AXIS),
        cap: None,
        scale: None,
        levels: Some(LEVELS),
        swell,
    };
    // The scale is built once the field is solved; a copy is kept for the
    // shape.
    let made = OnceCell::new();
    let builder = |height: &dyn Fn([f64; 2]) -> f64| -> Box<dyn Fn([f64; 2]) -> f64> {
        let scale = Scale::new(layout, front, back, cut, swell, height);
        let _ = made.set(scale.clone());
        Box::new(move |p: [f64; 2]| scale.at(p))
    };
    let body = inflate(
        &region,
        &Inflation {
            scale: Scale::needed(layout).then_some(&builder as &DepthScale),
            ..spec
        },
    )?;
    let scale = made.into_inner();

    let mut tubes = Vec::new();
    for (index, limb) in layout.limbs().iter().enumerate() {
        if !limb.drawn || limb.welded || limb.side != Side::Right {
            continue;
        }
        let spine: Vec<[f64; 2]> = limb.spine.iter().map(|&(x, y)| [x, y]).collect();
        let root = spine[0];
        let tip = spine[spine.len() - 1];
        let d = [tip[0] - root[0], tip[1] - root[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let direction = if l > 0.0 {
            [d[0] / l, d[1] / l]
        } else {
            [0.0, 1.0]
        };
        let angle = depth.tilt(limb.pair) * std::f64::consts::PI / 180.0;
        // The tube is swept along the spine stretched from the root by
        // 1/cos of the tilt, so that tilted it spans the 2D limb's length
        // seen from the front.
        let stretch = 1.0 / math::cos(angle);
        let stretched: Vec<[f64; 2]> = spine
            .iter()
            .map(|p| {
                let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
                let extra = along * (stretch - 1.0);
                [p[0] + direction[0] * extra, p[1] + direction[1] * extra]
            })
            .collect();
        let mut solid = spine_tube(&SpineTube {
            spine: &stretched,
            half_widths: &limb.half_widths,
            thickness: depth.thickness,
            segments: SEGMENTS,
        })?;
        let half_depth = limb.half_widths[0] * depth.thickness;
        let body_z = front_z(&body.mesh, root).unwrap_or(0.0).max(0.0);
        let root_z = (TUBE_TUCK * body_z - half_depth).min(0.0) - TUBE_BACK * limb.half_widths[0];
        tilt(&mut solid.mesh, root, direction, angle, root_z);
        // A limb reaching below the floor is cut flat there, as the body is.
        let Some(solid) = clip_floor(&solid, cut) else {
            continue;
        };
        let tilt = math::tan(angle);
        let [right, left] = mirror_pair(&solid.mesh, AXIS)?;
        let mirror = |p: [f64; 2]| [2.0 * AXIS - p[0], p[1]];
        // The mirror image belongs to the pair's other limb.
        let twin = layout
            .limbs()
            .iter()
            .position(|o| o.pair == limb.pair && o.side == Side::Left && o.drawn && !o.welded);
        let made = Tube {
            limb: index,
            solid: Solid {
                mesh: right,
                rough: solid.rough.clone(),
            },
            spine: spine.clone(),
            root_z,
            tilt,
            direction,
        };
        tubes.push(made);
        if let Some(twin) = twin {
            tubes.push(Tube {
                limb: twin,
                solid: Solid {
                    mesh: left,
                    rough: solid.rough,
                },
                spine: spine.iter().map(|p| mirror(*p)).collect(),
                root_z,
                tilt,
                direction: [-direction[0], direction[1]],
            });
        }
    }
    tubes.sort_by_key(|t| t.limb);
    Ok(Shape {
        region,
        spec,
        scale,
        cut,
        thickness,
        half_width,
        body,
        tubes,
    })
}

/// `solid` with everything below the floor at canvas height `cut` (y
/// greater than it) cut away and the opening closed by a flat cap facing
/// down, +y on the canvas, as a body's base is; `None` when nothing of it
/// stands above the floor. The new vertices along the cut and the cap's are
/// flagged rough, as a seam the smoothness checks leave out.
pub(super) fn clip_floor(solid: &Solid, cut: f64) -> Option<Solid> {
    let m = &solid.mesh;
    if m.positions.iter().all(|p| p[1] <= cut) {
        return Some(solid.clone());
    }
    if m.positions.iter().all(|p| p[1] >= cut) {
        return None;
    }
    let mut out = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        projection: Vec::new(),
        triangles: Vec::new(),
        textured_front: Vec::new(),
    };
    let mut rough = Vec::new();
    let push = |out: &mut Mesh, rough: &mut Vec<bool>, p: [f64; 3], n: [f64; 3], r: bool| {
        out.positions.push(p);
        out.normals.push(n);
        out.projection.push([p[0], p[1]]);
        rough.push(r);
        (out.positions.len() - 1) as u32
    };
    // A vertex within a hair of the floor is moved onto it, so that no cut
    // falls so close to a vertex that it leaves a sliver.
    let on_floor = |y: f64| (y - cut).abs() < FLOOR_SNAP;
    let kept: Vec<Option<u32>> = (0..m.positions.len())
        .map(|i| {
            let p = m.positions[i];
            (p[1] <= cut || on_floor(p[1])).then(|| {
                let y = if on_floor(p[1]) { cut } else { p[1] };
                let r = solid.rough[i] || on_floor(p[1]);
                push(&mut out, &mut rough, [p[0], y, p[2]], m.normals[i], r)
            })
        })
        .collect();
    // The vertex where edge (inside a, outside b) meets the floor, one per
    // edge so that both its triangles share it; a vertex already on the
    // floor is its own.
    let mut cuts: HashMap<(u32, u32), u32> = HashMap::new();
    let mut crossing = |out: &mut Mesh, rough: &mut Vec<bool>, a: u32, b: u32| -> u32 {
        if let Some(v) = kept[a as usize].filter(|v| out.positions[*v as usize][1] == cut) {
            return v;
        }
        let key = (a.min(b), a.max(b));
        if let Some(v) = cuts.get(&key) {
            return *v;
        }
        let (pa, pb) = (m.positions[a as usize], m.positions[b as usize]);
        let (na, nb) = (m.normals[a as usize], m.normals[b as usize]);
        let t = (cut - pa[1]) / (pb[1] - pa[1]);
        let p = [
            pa[0] + t * (pb[0] - pa[0]),
            cut,
            pa[2] + t * (pb[2] - pa[2]),
        ];
        let n = [0, 1, 2].map(|k| na[k] + t * (nb[k] - na[k]));
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let v = push(out, rough, p.map(|v| v + 0.0), n.map(|v| v / l + 0.0), true);
        cuts.insert(key, v);
        v
    };
    // A triangle two of whose corners became one point on the floor is
    // dropped: its neighbours close round it.
    let keep = |out: &mut Mesh, t: [u32; 3]| {
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            out.triangles.push(t);
        }
    };
    // Each clipped triangle's edge along the floor, in its winding.
    let mut rim: Vec<(u32, u32)> = Vec::new();
    for t in &m.triangles {
        let inside = t.map(|v| kept[v as usize].is_some());
        let kept_at = |v: u32| kept[v as usize].expect("an inside vertex is kept");
        match inside.iter().filter(|i| **i).count() {
            3 => keep(&mut out, t.map(kept_at)),
            1 => {
                let k = inside
                    .iter()
                    .position(|i| *i)
                    .expect("one corner is inside");
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let ab = crossing(&mut out, &mut rough, a, b);
                let ac = crossing(&mut out, &mut rough, a, c);
                keep(&mut out, [kept_at(a), ab, ac]);
                if ab != ac {
                    rim.push((ab, ac));
                }
            }
            2 => {
                let k = inside
                    .iter()
                    .position(|i| !*i)
                    .expect("one corner is outside");
                let (c, a, b) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let bc = crossing(&mut out, &mut rough, b, c);
                let ca = crossing(&mut out, &mut rough, a, c);
                keep(&mut out, [kept_at(a), kept_at(b), bc]);
                keep(&mut out, [kept_at(a), bc, ca]);
                if bc != ca {
                    rim.push((bc, ca));
                }
            }
            _ => {}
        }
    }
    // Close each loop of the rim by a fan from its centre, each rim vertex
    // copied to face down.
    let down = [0.0, 1.0, 0.0];
    let mut next: HashMap<u32, u32> = rim.iter().copied().collect();
    let mut starts: Vec<u32> = rim.iter().map(|e| e.0).collect();
    starts.sort_unstable();
    for start in starts {
        if !next.contains_key(&start) {
            continue;
        }
        let mut ring = vec![start];
        let mut v = start;
        while let Some(w) = next.remove(&v) {
            if w == start {
                break;
            }
            ring.push(w);
            v = w;
        }
        let n = ring.len() as f64;
        let mut centre = [0.0, cut, 0.0];
        for v in &ring {
            let p = out.positions[*v as usize];
            centre[0] += p[0] / n;
            centre[2] += p[2] / n;
        }
        let middle = push(&mut out, &mut rough, centre.map(|v| v + 0.0), down, true);
        let copies: Vec<u32> = ring
            .iter()
            .map(|v| {
                let p = out.positions[*v as usize];
                push(&mut out, &mut rough, p, down, true)
            })
            .collect();
        for k in 0..copies.len() {
            let (u, w) = (copies[k], copies[(k + 1) % copies.len()]);
            out.triangles.push([middle, w, u]);
        }
    }
    out.textured_front = out
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| out.positions[v as usize]);
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0
        })
        .collect();
    Some(Solid { mesh: out, rough })
}

/// How near the floor, in canvas units, a tube's vertex is moved onto it
/// when the tube is cut there.
const FLOOR_SNAP: f64 = 0.05;
