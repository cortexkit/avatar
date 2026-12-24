//! Bending a finished solid in the drawing's plane, for lopsided creatures.
//!
//! The 2D types never draw a lopsided shape. They build the creature even,
//! its own mirror image, with every part in place, and then send all of it
//! through one smooth bend of the plane. A 3D creature is made the same way:
//! its solids are built even, so that inflation about an axis, mirrored
//! pairs and rounds stay what they are, and are bent here when they are
//! finished.
//!
//! A type passes in its own 2D bend and nothing else ([`Bend`]). What the 2D
//! bends point by point goes through [`Bend::mesh`]: each vertex moves in x
//! and y as the bend moves the point of the drawing it lies on, whatever its
//! depth, so the back and the sides lean and swell with the front. What the
//! 2D moves as one piece, such as a ball grown on the skin, goes through
//! [`Carry::mesh`] with the shift and turn the 2D gives it, so it keeps its
//! shape. Joints, anchors and tips go through [`Bend::point`] or
//! [`Carry::point`] with the part they belong to, and skin weights are
//! worked out on the even creature, where the limbs still lie where the rig
//! expects them.
//!
//! All of this works in canvas units (x across, y down, z toward the
//! viewer), before the creature is leaned and moved to model space. Once it
//! is, [`mend`] takes out what folds the bend and the lean leave.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::mesh::Mesh;

/// How far apart, in canvas units, the points lie whose difference gives the
/// bend's slope at a vertex.
const STEP: f64 = 0.125;

/// A bend of the drawing's plane, as a type's 2D makes it. It must be
/// smooth, turn no part of the plane over, and leave the floor level.
#[derive(Clone, Copy)]
pub struct Bend<'a> {
    plane: &'a dyn Fn([f64; 2]) -> [f64; 2],
    scale: f64,
}

impl<'a> Bend<'a> {
    /// The bend that draws the point `p` of the even creature at `plane(p)`.
    /// `scale` is how much smaller the bend makes the creature as a whole,
    /// which `plane` has in it already, and by which the depth shrinks too:
    /// 1 for a bend that only bends.
    pub fn new(plane: &'a dyn Fn([f64; 2]) -> [f64; 2], scale: f64) -> Self {
        Self { plane, scale }
    }

    /// Where the bend takes the point `p` of the plane.
    pub fn plane(&self, p: [f64; 2]) -> [f64; 2] {
        (self.plane)(p)
    }

    /// Where the bend takes the point `p` of space.
    pub fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let [x, y] = self.plane([p[0], p[1]]);
        [x, y, p[2] * self.scale]
    }

    /// `mesh` bent vertex by vertex. A closed mesh stays closed, copies of a
    /// vertex along a crease stay together, and normals turn with the
    /// surface. The projection coordinates are the bent x and y, because the
    /// drawings a body wears are drawings of the bent creature.
    pub fn mesh(&self, mesh: &Mesh) -> Mesh {
        let mut out = mesh.clone();
        for (p, n) in out.positions.iter_mut().zip(&mut out.normals) {
            let [x, y, _] = *p;
            let at = |dx: f64, dy: f64| self.plane([x + dx, y + dy]);
            let (right, left) = (at(STEP, 0.0), at(-STEP, 0.0));
            let (down, up) = (at(0.0, STEP), at(0.0, -STEP));
            let slope = |a: f64, b: f64| (a - b) / (2.0 * STEP);
            // How the bent x and y change across and down the plane. A
            // normal turns by the inverse transpose of the bend's slope,
            // here without its determinant, as only its direction counts.
            let (xx, yx) = (slope(right[0], left[0]), slope(right[1], left[1]));
            let (xy, yy) = (slope(down[0], up[0]), slope(down[1], up[1]));
            *n = unit([
                self.scale * (yy * n[0] - yx * n[1]),
                self.scale * (xx * n[1] - xy * n[0]),
                (xx * yy - xy * yx) * n[2],
            ]);
            *p = self.point(*p);
        }
        moved(&mut out);
        out
    }
}

/// A part moved as one piece: turned about the place it grows from and set
/// where that place comes to lie. The part keeps its shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carry {
    /// The place on the even creature the part grows from.
    pub from: [f64; 2],
    /// Where the 2D draws that place.
    pub to: [f64; 2],
    /// The cosine and sine of the angle the 2D turns the part by, clockwise
    /// as the drawing is seen: `[1.0, 0.0]` for no turn.
    pub turn: [f64; 2],
}

impl Carry {
    /// Where the part's point `p` goes.
    pub fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let [x, y] = self.turned([p[0] - self.from[0], p[1] - self.from[1]]);
        [self.to[0] + x, self.to[1] + y, p[2]]
    }

    /// The part `mesh`, moved; its projection coordinates move along.
    pub fn mesh(&self, mesh: &Mesh) -> Mesh {
        let mut out = mesh.clone();
        for p in &mut out.positions {
            *p = self.point(*p);
        }
        for n in &mut out.normals {
            let [x, y] = self.turned([n[0], n[1]]);
            *n = [x, y, n[2]];
        }
        moved(&mut out);
        out
    }

    fn turned(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [c, s] = self.turn;
        [x * c - y * s, x * s + y * c]
    }
}

/// Works out afresh what follows from a moved mesh's positions: its
/// projection coordinates and which triangles face the front.
fn moved(mesh: &mut Mesh) {
    for (q, p) in mesh.projection.iter_mut().zip(&mut mesh.positions) {
        *p = p.map(|v| v + 0.0);
        *q = [p[0], p[1]];
    }
    for k in 0..mesh.triangles.len() {
        mesh.textured_front[k] = face(mesh, mesh.triangles[k])[2] > 0.0;
    }
    for n in &mut mesh.normals {
        *n = n.map(|v| v + 0.0);
    }
}

/// Makes every vertex normal agree with the faces round it. A bend, a lean
/// and a limb whose width changes suddenly each leave a few that don't.
///
/// Where a surface folds back on itself round a vertex, as on the inside of
/// a sharp bend, no normal agrees with every face, and the fold would show
/// as a dark speck. Such a vertex moves towards the middle of its neighbours
/// until the fold is out. Where the neighbours themselves lie crosswise, as
/// they can in a crotch hardly wider than a cell, that doesn't help, and
/// after a few rounds they move as well. Projection coordinates stay, so
/// what is drawn on a vertex goes along with it.
pub fn mend(mesh: &mut Mesh) {
    /// The most times the folds are smoothed, and after how many the
    /// neighbours move too.
    const ROUNDS: usize = 40;
    const ALONE: usize = 12;
    let mut copied = None;
    for round in 0..=ROUNDS {
        let faces: Vec<[f64; 3]> = mesh.triangles.iter().map(|t| face(mesh, *t)).collect();
        // The triangles round each vertex whose normal turns away from one.
        let mut wrong: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (t, face) in mesh.triangles.iter().zip(&faces) {
            for &v in t {
                if dot(mesh.normals[v as usize], *face) <= 0.0 {
                    wrong.insert(v, Vec::new());
                }
            }
        }
        if wrong.is_empty() {
            break;
        }
        for (k, t) in mesh.triangles.iter().enumerate() {
            for v in t {
                if let Some(around) = wrong.get_mut(v) {
                    around.push(k);
                }
            }
        }
        let mut folded = BTreeSet::new();
        for (v, around) in wrong {
            let round_it: Vec<[f64; 3]> = around.iter().map(|&k| unit(faces[k])).collect();
            let normal = &mut mesh.normals[v as usize];
            *normal = agreeing(*normal, &round_it);
            if round_it.iter().any(|face| dot(*normal, *face) <= 0.0) {
                folded.insert(v);
                if round >= ALONE {
                    folded.extend(around.iter().flat_map(|&k| mesh.triangles[k]));
                }
            }
        }
        if round == ROUNDS || folded.is_empty() {
            break;
        }
        // Copies along a crease must stay where the others are.
        let copied = copied.get_or_insert_with(|| copies(mesh));
        folded.retain(|v| !copied[*v as usize]);
        // The middle of each one's neighbours. Every triangle names two.
        let mut middles: BTreeMap<u32, ([f64; 3], f64)> =
            folded.into_iter().map(|v| (v, ([0.0; 3], 0.0))).collect();
        for t in &mesh.triangles {
            for k in 0..3 {
                if let Some((sum, n)) = middles.get_mut(&t[k]) {
                    for q in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                        let q = mesh.positions[q as usize];
                        *sum = [sum[0] + q[0], sum[1] + q[1], sum[2] + q[2]];
                        *n += 1.0;
                    }
                }
            }
        }
        for (v, (sum, n)) in middles {
            let p = &mut mesh.positions[v as usize];
            *p = [0, 1, 2].map(|k| 0.5 * (p[k] + sum[k] / n) + 0.0);
        }
    }
}

/// The outward normal of a triangle, twice its area long.
fn face(mesh: &Mesh, triangle: [u32; 3]) -> [f64; 3] {
    let [a, b, c] = triangle.map(|i| mesh.positions[i as usize]);
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

/// Whether each vertex of `mesh` has another at its very position.
fn copies(mesh: &Mesh) -> Vec<bool> {
    let mut seen: HashMap<[u64; 3], usize> = HashMap::new();
    let key = |p: &[f64; 3]| p.map(|v| (v + 0.0).to_bits());
    for p in &mesh.positions {
        *seen.entry(key(p)).or_default() += 1;
    }
    mesh.positions.iter().map(|p| seen[&key(p)] > 1).collect()
}

/// The normal nearest to `normal`, about, that every one of the unit faces
/// `around` it agrees with. It is turned towards the face it disagrees with
/// most, less and less each time, because two faces across a sharp ridge
/// leave little between them; round a point no normal fits, as where a
/// surface folds back on itself, it ends near the middle of the faces.
fn agreeing(normal: [f64; 3], around: &[[f64; 3]]) -> [f64; 3] {
    /// The least a face must agree.
    const AGREE: f64 = 1e-3;
    let mut n = normal;
    for turn in 0..400 {
        let worst = around.iter().min_by(|a, b| {
            let (a, b) = (dot(n, **a), dot(n, **b));
            a.total_cmp(&b)
        });
        match worst {
            Some(face) if dot(n, *face) < AGREE => {
                let far = 2.0 / (4.0 + f64::from(turn));
                n = unit([
                    n[0] + far * face[0],
                    n[1] + far * face[1],
                    n[2] + far * face[2],
                ]);
            }
            _ => break,
        }
    }
    n.map(|v| v + 0.0)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    a.map(|v| v / l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{check, sphere};

    /// A ball of radius 40 standing on y = 200, twice as wide as deep.
    fn ball() -> Mesh {
        let mut mesh = sphere(40.0, 24, 12).expect("a ball");
        for p in &mut mesh.positions {
            *p = [120.0 + p[0], 160.0 + p[1], 0.5 * p[2]];
        }
        for n in &mut mesh.normals {
            *n = unit([n[0], n[1], 2.0 * n[2]]);
        }
        mesh
    }

    /// The greatest angle's cosine between a vertex normal and the mean of
    /// the faces round it.
    fn worst(mesh: &Mesh) -> f64 {
        let mut sums = vec![[0.0; 3]; mesh.positions.len()];
        for t in &mesh.triangles {
            for &i in t {
                for (s, f) in sums[i as usize].iter_mut().zip(face(mesh, *t)) {
                    *s += f;
                }
            }
        }
        let agree = |(s, n): (&[f64; 3], &[f64; 3])| dot(unit(*s), *n);
        sums.iter()
            .zip(&mesh.normals)
            .map(agree)
            .fold(1.0, f64::min)
    }

    /// A bent ball is closed and faces outward, leans at the back as at the
    /// front, and its normals follow its new surface.
    #[test]
    fn a_bent_ball_leans_all_the_way_round() {
        let even = ball();
        let lean = |[x, y]: [f64; 2]| {
            let t = (200.0 - y) / 80.0;
            [x + 24.0 * t * t, y - 6.0 * t * ((x - 120.0) / 40.0)]
        };
        let mut bent = Bend::new(&lean, 1.0).mesh(&even);
        check::watertight(&bent).expect("closed");
        check::outward(&bent).expect("outward");
        assert!(worst(&bent) > worst(&even) - 0.02, "{}", worst(&bent));
        for (p, q) in even.positions.iter().zip(&bent.positions) {
            assert_eq!([q[0], q[1]], lean([p[0], p[1]]));
            assert_eq!(p[2], q[2]);
        }
        // It has no fold to mend.
        let before = bent.clone();
        mend(&mut bent);
        assert_eq!(before, bent);
    }

    /// A vertex pushed through the surface is brought back, and its normal
    /// agrees with the faces round it again.
    #[test]
    fn a_fold_is_mended() {
        let mut mesh = ball();
        let inwards = |p: [f64; 3]| [120.0 + 0.2 * (p[0] - 120.0), p[1], 0.2 * p[2]];
        mesh.positions[100] = inwards(mesh.positions[100]);
        check::outward(&mesh).expect_err("folded");
        mend(&mut mesh);
        check::watertight(&mesh).expect("closed");
        check::outward(&mesh).expect("outward");
    }

    /// A part carried as one piece keeps every distance within it and goes
    /// where the place it grows from goes.
    #[test]
    fn a_carried_part_keeps_its_shape() {
        let even = ball();
        let carry = Carry {
            from: [120.0, 200.0],
            to: [130.0, 190.0],
            turn: [0.8, 0.6],
        };
        assert_eq!(carry.point([120.0, 200.0, 3.0]), [130.0, 190.0, 3.0]);
        let moved = carry.mesh(&even);
        check::watertight(&moved).expect("closed");
        check::outward(&moved).expect("outward");
        let apart = |m: &Mesh, i: usize| {
            let (p, q) = (m.positions[i], m.positions[0]);
            let d = [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
            dot(d, d).sqrt()
        };
        for i in 0..even.positions.len() {
            assert!((apart(&even, i) - apart(&moved, i)).abs() < 1e-9);
        }
    }
}
