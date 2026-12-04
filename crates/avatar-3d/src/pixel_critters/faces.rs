//! A Pixel critter's surface: its unit faces, the colour slots each takes,
//! and the flat quads greedy meshing merges them into.
//!
//! Each anatomical part is a closed solid of its own: its unit faces are
//! the faces of its voxels and its joint cap's that do not meet another
//! voxel of the part, so a part keeps its whole surface where it touches
//! another and nothing opens when a part turns.
//!
//! Only the frontmost front face of a column, where the part it belongs to
//! is the part the cell shows, takes the cell's front slot. Every other
//! face takes the base level of its own surface slot. A face turned to the
//! front — one behind another, of a hidden cell, of a bridge or a cap —
//! takes the ramp the part's grid mask gives the cell, so a patch the part
//! paints there (a belly, a chest or face patch) shows on its front. A
//! face turned any other way (sides, top, back, underside) takes the
//! part's own ramp, so no front patch shows through on the back or sides;
//! so does every face outside the part's mask. A coat marking (a spot or a
//! patch of the coat, [`avatar_pixel_critters::GridPart::coat`]) wraps
//! round: every face of its cell, whichever way it is turned, takes the
//! marking's ramp. On a face host's footprint the frontmost front faces
//! belong to the face, which a texture covers.
//!
//! Greedy meshing merges unit faces into quads only within one anatomical
//! part (or one face host's face), one front slot, one surface slot, one
//! rest direction and one plane, never by colour value, caps apart from the
//! rest. A quad's four edges are each a step along their whole length or
//! nowhere ([`crate::mesh::QuadCorner`]): merging stops wherever a
//! border's step status would change.

use std::collections::{BTreeMap, HashMap};

use avatar_pixel_critters::{Grid, GridPart, Level, Ramp, Slot};

use crate::mesh::{Direction, Mesh, QuadCorner};

use super::voxels::{cell, step, xy, Occupancy, AREA};

/// One unit face of a Pixel critter before merging, in the voxel space of
/// [`super::Shape`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnitFace {
    /// The anatomical part it belongs to, as an index in the grid's parts;
    /// a face on the face footprint is credited to its face host.
    pub part: usize,
    /// The voxel it bounds: column, row (down) and depth.
    pub voxel: [i32; 3],
    /// The way it faces at rest.
    pub direction: Direction,
    /// Its front slot: the colour its front direction shows.
    pub front: Slot,
    /// Its surface slot: the ramp its other directions are stepped from.
    pub surface: Ramp,
    /// Whether it bounds a joint cap voxel.
    pub cap: bool,
    /// Whether it belongs to the face part, which the face texture covers.
    pub face: bool,
}

/// The step from a voxel to the one a face of `direction` looks at, in the
/// voxel space (y down).
pub fn outward(direction: Direction) -> [i32; 3] {
    match direction {
        Direction::Front => [0, 0, 1],
        Direction::Back => [0, 0, -1],
        Direction::Right => [1, 0, 0],
        Direction::Left => [-1, 0, 0],
        Direction::Top => [0, -1, 0],
        Direction::Underside => [0, 1, 0],
    }
}

/// The voxel-space steps along a face's in-plane axes u and v, which run
/// along model axes: x and y for a front or back face, x and z for a top or
/// underside, z and y for a side.
fn in_plane(direction: Direction) -> [[i32; 3]; 2] {
    let (x, y, z) = ([1, 0, 0], [0, -1, 0], [0, 0, 1]);
    match direction {
        Direction::Front | Direction::Back => [x, y],
        Direction::Top | Direction::Underside => [x, z],
        Direction::Right | Direction::Left => [z, y],
    }
}

/// The base level of a ramp.
pub fn base(ramp: Ramp) -> Slot {
    Slot::Ramp {
        ramp,
        level: Level::Base,
    }
}

/// A slot as a number, for ordering.
fn slot_code(slot: Slot) -> u8 {
    match slot {
        Slot::Ramp { ramp, level } => ramp as u8 * 5 + level as u8,
        Slot::OutlineDark => 40,
        Slot::OutlineLit => 41,
        Slot::Seam => 42,
    }
}

/// The surface of each anatomical part, unmerged.
pub(super) struct Surface<'a> {
    pub grid: &'a Grid,
    pub occ: &'a Occupancy,
    /// The part whose cap holds each voxel.
    pub caps: &'a Occupancy,
    /// The face host each footprint cell belongs to.
    pub face_of: &'a [Option<usize>],
    /// The frontmost voxel z of each column, caps aside.
    pub fronts: Vec<Option<i32>>,
}

impl Surface<'_> {
    /// Whether voxel `v` belongs to part `part`'s solid: its voxels and its
    /// cap.
    fn holds(&self, part: usize, v: [i32; 3]) -> bool {
        self.occ.get(v) == Some(part) || self.caps.get(v) == Some(part)
    }

    /// The unit faces of every part, part by part in grid order, each
    /// part's voxels in the order of the space and each voxel's faces in
    /// the order of [`Direction::ALL`].
    pub fn faces(&self) -> Vec<UnitFace> {
        let parts = self.grid.parts();
        let mut by_part: Vec<Vec<[i32; 3]>> = vec![Vec::new(); parts.len()];
        for (v, p) in self.occ.filled() {
            by_part[p].push(v);
        }
        for (v, p) in self.caps.filled() {
            by_part[p].push(v);
        }
        let mut out = Vec::new();
        for (a, voxels) in by_part.iter_mut().enumerate() {
            voxels.sort_by_key(|v| Occupancy::index(*v));
            for &v in voxels.iter() {
                for d in Direction::ALL {
                    if !self.holds(a, step(v, outward(d))) {
                        out.push(self.unit_face(&parts[a], a, v, d));
                    }
                }
            }
        }
        out
    }

    fn unit_face(&self, part: &GridPart, a: usize, v: [i32; 3], d: Direction) -> UnitFace {
        let c = cell(v[0], v[1]);
        let cap = self.occ.get(v) != Some(a);
        // A patch the sprite paints on the part's front (a belly, a chest
        // or face patch, the inside of an ear) shows only on faces turned to
        // the front; every other face takes the part's own ramp, so the
        // patch never shows through on the back or sides. A coat marking (a
        // spot or a patch of the coat) covers the part all round, so every
        // face of its cell takes the marking's ramp.
        let surface = if part.mask[c] && (d == Direction::Front || part.coat[c]) {
            part.surface[c].unwrap_or(part.ramp)
        } else {
            part.ramp
        };
        let frontmost = !cap && d == Direction::Front && self.fronts[c] == Some(v[2]);
        let shown = frontmost && self.grid.cells()[c].owner == Some(a);
        let front = if shown {
            self.grid.cells()[c].front.unwrap_or(base(surface))
        } else {
            base(surface)
        };
        UnitFace {
            part: a,
            voxel: v,
            direction: d,
            front,
            surface,
            cap,
            face: frontmost && self.face_of[c] == Some(a),
        }
    }

    /// Whether each edge of `f` is a step, in the order of
    /// [`QuadCorner::steps`]. A face the critter shows at rest meets
    /// another it shows in the same plane facing the same way, whichever
    /// part that belongs to, at no step; a face hidden at rest (against
    /// another part, or of a cap) is judged within its own part's solid.
    pub fn steps(&self, f: &UnitFace) -> [bool; 4] {
        let out = outward(f.direction);
        let shown = !f.cap && self.occ.get(step(f.voxel, out)).is_none();
        let [u, v] = in_plane(f.direction);
        let neg = |s: [i32; 3]| s.map(|a| -a);
        [neg(u), u, neg(v), v].map(|t| {
            let n = step(f.voxel, t);
            let flush = if shown {
                self.occ.get(n).is_some() && self.occ.get(step(n, out)).is_none()
            } else {
                self.holds(f.part, n) && !self.holds(f.part, step(n, out))
            };
            !flush
        })
    }
}

/// One merged quad: its direction, its plane and its extent in model-grid
/// units, and which of its edges are steps.
#[derive(Clone, Copy, Debug)]
struct Quad {
    direction: Direction,
    /// The plane's coordinate along the face's normal axis.
    w: i32,
    u: [i32; 2],
    v: [i32; 2],
    steps: [bool; 4],
}

/// Where merged quads go: an anatomical part's pair of slots, or a face
/// host's share of the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Target {
    Part { part: usize, front: u8, surface: u8 },
    Face { host: usize },
}

/// One model part's merged surface.
#[derive(Clone, Debug)]
pub(super) struct Merged {
    /// The anatomical part, or `None` for the face.
    pub part: Option<usize>,
    /// Its front and surface slots (the face's are its host's base).
    pub front: Slot,
    pub surface: Ramp,
    pub mesh: Mesh,
}

/// Where the voxel space lies in model space.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    /// Model units per voxel.
    pub voxel: f64,
    /// The column line, in cells, at model x = 0.
    pub axis: f64,
    /// The row line at model y = 0: one below the lowest voxel.
    pub bottom: i32,
}

impl Frame {
    /// Model-grid coordinates (x right, y up from the floor, z toward the
    /// viewer) of the low corner of voxel `v`.
    fn model(&self, v: [i32; 3]) -> [i32; 3] {
        [v[0], self.bottom - 1 - v[1], v[2]]
    }
}

/// The plane and in-plane place of a unit face, in model-grid units.
fn place_of(frame: &Frame, f: &UnitFace) -> (i32, i32, i32) {
    let [x, y, z] = frame.model(f.voxel);
    match f.direction {
        Direction::Front => (z + 1, x, y),
        Direction::Back => (z, x, y),
        Direction::Top => (y + 1, x, z),
        Direction::Underside => (y, x, z),
        Direction::Right => (x + 1, z, y),
        Direction::Left => (x, z, y),
    }
}

/// The model-grid point at (u, v) on plane w of a face of `direction`.
fn point(direction: Direction, u: i32, v: i32, w: i32) -> [i32; 3] {
    match direction {
        Direction::Front | Direction::Back => [u, v, w],
        Direction::Top | Direction::Underside => [u, w, v],
        Direction::Right | Direction::Left => [w, v, u],
    }
}

/// Unit faces grouped for merging by where they go, their direction,
/// whether they bound a cap and their plane, each as its place (v, u) in
/// the plane and its index among the faces.
type Groups = BTreeMap<(Target, usize, bool, i32), Vec<(i32, i32, usize)>>;

/// Merges `faces` and builds the model parts' meshes: each anatomical
/// part's pairs of slots in the order they first appear among its faces,
/// then the face, when any face lies on the footprint.
pub(super) fn merge(surface: &Surface, faces: &[UnitFace], frame: &Frame) -> Vec<Merged> {
    let mut groups: Groups = BTreeMap::new();
    let mut pairs: Vec<(usize, Slot, Ramp)> = Vec::new();
    let mut face_hosts: Vec<usize> = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        let target = if f.face {
            if !face_hosts.contains(&f.part) {
                face_hosts.push(f.part);
            }
            Target::Face { host: f.part }
        } else {
            if !pairs.contains(&(f.part, f.front, f.surface)) {
                pairs.push((f.part, f.front, f.surface));
            }
            Target::Part {
                part: f.part,
                front: slot_code(f.front),
                surface: slot_code(base(f.surface)),
            }
        };
        let (w, u, v) = place_of(frame, f);
        groups
            .entry((target, f.direction.index(), f.cap, w))
            .or_default()
            .push((v, u, i));
    }
    let mut quads: HashMap<Target, Vec<Quad>> = HashMap::new();
    for ((target, d, _, w), mut cells) in groups {
        cells.sort_unstable();
        let direction = Direction::ALL[d];
        let at: HashMap<(i32, i32), usize> = cells
            .iter()
            .enumerate()
            .map(|(k, &(v, u, _))| ((u, v), k))
            .collect();
        let steps: Vec<[bool; 4]> = cells
            .iter()
            .map(|&(_, _, i)| surface.steps(&faces[i]))
            .collect();
        let mut used = vec![false; cells.len()];
        let free = |u: i32, v: i32, used: &[bool]| at.get(&(u, v)).copied().filter(|&k| !used[k]);
        for k in 0..cells.len() {
            if used[k] {
                continue;
            }
            let (v0, u0, _) = cells[k];
            let s = steps[k];
            let mut u1 = u0;
            while let Some(n) = free(u1 + 1, v0, &used) {
                let last = steps[at[&(u1, v0)]];
                if steps[n][2] != s[2] || steps[n][3] != s[3] || last[1] || steps[n][0] {
                    break;
                }
                u1 += 1;
            }
            let (ul, uh) = (s[0], steps[at[&(u1, v0)]][1]);
            let mut vh = s[3];
            let mut v1 = v0;
            'rows: loop {
                let row = v1 + 1;
                let mut top: Option<bool> = None;
                for u in u0..=u1 {
                    let Some(n) = free(u, row, &used) else {
                        break 'rows;
                    };
                    let below = steps[at[&(u, v1)]];
                    let t = steps[n];
                    if t[2] || below[3] {
                        break 'rows;
                    }
                    if (u == u0 && t[0] != ul) || (u == u1 && t[1] != uh) {
                        break 'rows;
                    }
                    if u > u0 && (t[0] || steps[at[&(u - 1, row)]][1]) {
                        break 'rows;
                    }
                    if top.is_some_and(|h| h != t[3]) {
                        break 'rows;
                    }
                    top = Some(t[3]);
                }
                v1 = row;
                vh = top.unwrap_or(vh);
            }
            for v in v0..=v1 {
                for u in u0..=u1 {
                    used[at[&(u, v)]] = true;
                }
            }
            quads.entry(target).or_default().push(Quad {
                direction,
                w,
                u: [u0, u1 + 1],
                v: [v0, v1 + 1],
                steps: [ul, uh, s[2], vh],
            });
        }
    }
    let mut out = Vec::new();
    for (part, front, surf) in pairs {
        let target = Target::Part {
            part,
            front: slot_code(front),
            surface: slot_code(base(surf)),
        };
        out.push(Merged {
            part: Some(part),
            front,
            surface: surf,
            mesh: mesh(&quads[&target], frame, false),
        });
    }
    if !face_hosts.is_empty() {
        let all: Vec<Quad> = face_hosts
            .iter()
            .flat_map(|&host| quads[&Target::Face { host }].iter().copied())
            .collect();
        let host = &surface.grid.parts()[surface.grid.face_host()];
        out.push(Merged {
            part: None,
            front: base(host.ramp),
            surface: host.ramp,
            mesh: mesh(&all, frame, true),
        });
    }
    out
}

/// The mesh of `quads`: four vertices and two triangles each, wound
/// counter-clockwise seen from outside, with the pixel finish's data.
fn mesh(quads: &[Quad], frame: &Frame, textured: bool) -> Mesh {
    let mut out = Mesh {
        positions: Vec::with_capacity(4 * quads.len()),
        normals: Vec::with_capacity(4 * quads.len()),
        projection: Vec::with_capacity(4 * quads.len()),
        triangles: Vec::with_capacity(2 * quads.len()),
        textured_front: Vec::with_capacity(2 * quads.len()),
        pixel_finish: Some(Vec::with_capacity(4 * quads.len())),
        knit: None,
    };
    let corners = out.pixel_finish.as_mut().expect("set above");
    for q in quads {
        let base = out.positions.len() as u32;
        let extent = [(q.u[1] - q.u[0]) as u32, (q.v[1] - q.v[0]) as u32];
        for (du, dv) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
            let (u, v) = (q.u[du], q.v[dv]);
            let [x, y, z] = point(q.direction, u, v, q.w);
            out.positions.push([
                frame.voxel * (f64::from(x) - frame.axis) + 0.0,
                frame.voxel * f64::from(y) + 0.0,
                frame.voxel * f64::from(z) + 0.0,
            ]);
            out.normals.push(q.direction.normal());
            out.projection
                .push([f64::from(x), f64::from(frame.bottom - y)]);
            corners.push(QuadCorner {
                direction: q.direction,
                at: [(u - q.u[0]) as u32, (v - q.v[0]) as u32],
                extent,
                steps: q.steps,
            });
        }
        // The in-plane axes turn counter-clockwise about the normal for a
        // front, an underside and a left face, and clockwise for the rest.
        let forward = matches!(
            q.direction,
            Direction::Front | Direction::Underside | Direction::Left
        );
        if forward {
            out.triangles.push([base, base + 1, base + 2]);
            out.triangles.push([base, base + 2, base + 3]);
        } else {
            out.triangles.push([base, base + 2, base + 1]);
            out.triangles.push([base, base + 3, base + 2]);
        }
        out.textured_front.push(textured);
        out.textured_front.push(textured);
    }
    out
}

/// The frontmost voxel z of every column of `occ`.
pub(super) fn fronts(occ: &Occupancy) -> Vec<Option<i32>> {
    (0..AREA)
        .map(|c| {
            let (x, y) = xy(c);
            occ.front(x, y)
        })
        .collect()
}
