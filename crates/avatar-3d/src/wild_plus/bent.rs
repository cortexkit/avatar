//! Where the drawing has the solids of a lopsided creature.
//!
//! The creature is built even, its own mirror image, and each finished
//! solid is then moved as the 2D drawing moves the shape it was built from
//! ([`avatar_wild_plus::layout::Bend`]): the body and what lies on its skin
//! point by point, and a limb that grows out of the body as one piece, so
//! that a ball stays round. All of it is in canvas units, before the lean.
//! A creature that isn't lopsided stays as it is.

use avatar_wild_plus::layout::{Geometry, PartBend};
use avatar_wild_plus::Layout;

use super::shapes::Eyeball;
use crate::inflated::{Bend, Carry};
use crate::mesh::Mesh;

/// The drawing's bend, as the solids of the even creature take it.
pub(super) struct Bent<'a> {
    layout: &'a Layout,
}

impl<'a> Bent<'a> {
    pub fn new(layout: &'a Layout) -> Self {
        Self { layout }
    }

    /// Where the drawing has the point `p` of the body.
    pub fn skin(&self, p: [f64; 3]) -> [f64; 3] {
        let Some(bend) = self.layout.bend() else {
            return p;
        };
        let (x, y) = bend.at((p[0], p[1]));
        [x, y, p[2]]
    }

    /// Where the drawing has the point `p` of the anatomy part `part`.
    pub fn part(&self, part: usize, p: [f64; 3]) -> [f64; 3] {
        let Some(bend) = self.layout.bend() else {
            return p;
        };
        let (x, y) = bend.part_at(part, (p[0], p[1]));
        [x, y, p[2]]
    }

    /// The body where the drawing has it.
    pub fn body(&self, mesh: &Mesh) -> Mesh {
        let Some(bend) = self.layout.bend() else {
            return mesh.clone();
        };
        Bend::new(&|p| pair(bend.at((p[0], p[1]))), 1.0).mesh(mesh)
    }

    /// The solid `mesh` of the shape `shape` of the anatomy part `part`,
    /// where the drawing has it.
    pub fn piece(&self, part: usize, shape: usize, mesh: &Mesh) -> Mesh {
        let Some(bend) = self.layout.bend() else {
            return mesh.clone();
        };
        let plane = |p: [f64; 2]| pair(bend.part_at(part, (p[0], p[1])));
        let geometry = &self.layout.parts()[part].shapes[shape].geometry;
        match (bend.part(part), geometry) {
            (PartBend::Whole { from, to, turn }, _) => Carry {
                from: pair(from),
                to: pair(to),
                turn: pair(turn),
            }
            .mesh(mesh),
            // The drawing moves a disc by its centre and keeps it round.
            (_, &Geometry::Disc { centre, .. }) => Carry {
                from: pair(centre),
                to: plane(pair(centre)),
                turn: [1.0, 0.0],
            }
            .mesh(mesh),
            _ => Bend::new(&plane, 1.0).mesh(mesh),
        }
    }

    /// The ball of `eye` where the drawing has it. Its projection
    /// coordinates move along, so that the eye's drawing stays centred on
    /// it.
    pub fn eye(&self, eye: &Eyeball) -> Mesh {
        let mut mesh = eye.solid.mesh.clone();
        let drawn = pair(self.layout.stalk_eyes()[eye.stalk_eye].drawn);
        let by = [drawn[0] - eye.centre[0], drawn[1] - eye.centre[1]];
        if by == [0.0; 2] {
            return mesh;
        }
        for p in &mut mesh.positions {
            *p = [p[0] + by[0], p[1] + by[1], p[2]];
        }
        for q in &mut mesh.projection {
            *q = [q[0] + by[0], q[1] + by[1]];
        }
        mesh
    }
}

fn pair(p: (f64, f64)) -> [f64; 2] {
    [p.0, p.1]
}
