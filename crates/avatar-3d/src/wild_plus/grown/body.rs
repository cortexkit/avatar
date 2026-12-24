//! The body of a grown creature: its bare skin inflated on a grid fine enough
//! for the thin tips it grew.

use avatar_svg::wild::layout::Bounds;
use avatar_wild_plus::Layout;

use crate::inflated::islands::islands;
use crate::inflated::{inflate_body, Body, BodySpec, Edges, Silhouette, Welded};
use crate::mesh::{check, MeshError};
use crate::wild_plus::body::{AREA_TRIANGLES, BAND_CELLS, RIM_TRIANGLES};

/// The fewest and the most triangles a body is given.
const BODY_TRIANGLES: [f64; 2] = [3_800.0, 6_000.0];

/// How many more triangles than planned a body may come out with.
const SPARE: f64 = 300.0;

/// The finest grid a body is inflated on, in canvas units.
const FINEST: f64 = 3.2;

/// How much coarser the second grid is after the outline passed too near a
/// node of the first for a sound mesh.
const OTHER: f64 = 1.05;

/// The least half-width a thin stretch of the outline is given on the first
/// and on the second grid, over the cell. On the first a stretch that runs
/// between two rows of nodes may still break; the second must hold it.
const LEAST: [f64; 2] = [0.7, 0.9];

/// The fewest triangles of a piece of a body that is a part of the creature
/// rather than the last bit of a tip.
const SPECK: usize = 40;

/// What the body of a creature is inflated from, beside its outline.
pub(in crate::wild_plus) struct Inside<'a> {
    pub trunk: &'a [(f64, f64)],
    pub welded: &'a [Welded<'a>],
    /// How many triangles there are for it.
    pub triangles: usize,
}

/// The body of the grown creature `layout` describes, whose outline is
/// `outline`, inflated as `spec` says but on cells of its own, and the band
/// in which it was flattened for the face.
///
/// It is inflated at most twice, because that takes most of the time a
/// creature takes to build. The first grid is chosen from the size of the
/// outline, so that body and parts together keep within the triangles a
/// creature may have. A second one follows only where the first came out so
/// much larger that they don't, or where a piece came off.
pub(in crate::wild_plus) fn body(
    layout: &Layout,
    outline: &[(f64, f64)],
    inside: &Inside,
    spec: BodySpec,
) -> Result<(Body, Option<Bounds>), MeshError> {
    let left = inside.triangles as f64;
    let wanted = left.clamp(BODY_TRIANGLES[0], BODY_TRIANGLES[1]);
    let most = (left + SPARE).max(1.04 * wanted);
    let inflate = |cell: f64, least: f64| -> Result<(Body, Option<Bounds>), MeshError> {
        let band = layout.face_ground().map(|b| {
            let m = BAND_CELLS * cell;
            Bounds {
                left: b.left - m,
                top: b.top - m,
                right: b.right + m,
                bottom: b.bottom + m,
            }
        });
        let outline = widened(outline, cell, least);
        let silhouette = Silhouette {
            outline: &outline,
            trunk: inside.trunk,
            welded: inside.welded,
            band,
            axis: layout.axis_x(),
        };
        Ok((inflate_body(&silhouette, &BodySpec { cell, ..spec })?, band))
    };
    let cell = cell_for(outline, wanted);
    let first = inflate(cell, LEAST[0])?;
    let triangles = first.0.solid.mesh.triangles.len() as f64;
    let again = if triangles > most {
        cell * 1.02 * (triangles / wanted).sqrt()
    } else if pieces(&first.0) > 1 {
        // The wider stretches alone hold it together.
        cell
    } else if !sound(&first.0) {
        cell * OTHER
    } else {
        return Ok(first);
    };
    let second = inflate(again, LEAST[1])?;
    let better = pieces(&second.0) <= pieces(&first.0) || triangles > most;
    Ok(if better { second } else { first })
}

/// How many pieces of a body are more than specks.
fn pieces(body: &Body) -> usize {
    let islands = islands(&body.solid.mesh);
    islands.iter().filter(|i| i.len() >= SPECK).count()
}

fn sound(body: &Body) -> bool {
    let mesh = &body.solid.mesh;
    check::watertight(mesh).is_ok() && !crate::wild_plus::shapes::degenerate(mesh)
}

/// The grid cell on which a body with the outline `outline` comes to about
/// `most` triangles, but no finer than the finest there is.
fn cell_for(outline: &[(f64, f64)], most: f64) -> f64 {
    let (mut twice, mut round) = (0.0, 0.0);
    for (i, a) in outline.iter().enumerate() {
        let b = outline[(i + 1) % outline.len()];
        twice += a.0 * b.1 - b.0 * a.1;
        round += ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
    }
    // The triangles come to a / cell² + p / cell; solved for 1 / cell.
    let (a, p) = (AREA_TRIANGLES * 0.5 * twice.abs(), RIM_TRIANGLES * round);
    let u = (-p + (p * p + 4.0 * a * most).sqrt()) / (2.0 * a);
    (1.0 / u).max(FINEST)
}

/// The closed outline `ring` with its thin stretches widened, both sides
/// alike, by what inflating them on cells of `cell` takes off.
///
/// The inflation smooths its field from node to node. Under that a strip
/// comes out thinner than it is, and one much thinner than two cells not at
/// all: a strip `w` wide to either side of its middle has its surface at
/// `√(w² − cell²/3)`. On a broad body that is nothing, but it takes the tips
/// of the tentacles and the tufts of the coat off a creature. So a thin
/// stretch is made as much wider here, and the thinnest a little wider than
/// they are drawn, or they would fall between the nodes: at least `least`
/// cells to either side of the middle.
fn widened(ring: &[(f64, f64)], cell: f64, least: f64) -> Vec<(f64, f64)> {
    /// The widest stretch that is widened, over the cell.
    const WIDEST: f64 = 2.0;
    let n = ring.len();
    let edges = Edges::new([ring], WIDEST * cell);
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let turn = twice.signum();
    // The outward normal at each point, square to the line between its
    // neighbours.
    let normals: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let (a, b) = (ring[(i + n - 1) % n], ring[(i + 1) % n]);
            let d = (b.0 - a.0, b.1 - a.1);
            let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-12);
            (turn * d.1 / l, -turn * d.0 / l)
        })
        .collect();
    let mut push: Vec<f64> = ring
        .iter()
        .zip(&normals)
        .map(|(p, out)| {
            // Going straight in, the outline gets farther away until the
            // middle of the stretch: as far as it is wide there.
            let mut half = 0.0_f64;
            for k in 1..=8 {
                let t = WIDEST * cell * f64::from(k) / 8.0;
                let d = edges.signed([p.0 - out.0 * t, p.1 - out.1 * t]);
                if d < half {
                    break;
                }
                half = d;
            }
            if half >= 0.98 * WIDEST * cell {
                return 0.0;
            }
            let wanted = (half * half + cell * cell / 3.0).sqrt();
            wanted.max(least * cell) - half
        })
        .collect();
    if push.iter().all(|p| *p == 0.0) {
        return ring.to_vec();
    }
    // Neighbours move together, so that the widened stretch runs smoothly
    // into the rest.
    for _ in 0..2 {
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
