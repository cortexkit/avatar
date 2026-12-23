//! The body and the layered limbs' tubes in canvas units, before the lean
//! and the move to model space. A lopsided creature's are those of the even
//! creature it was bent from.

use std::cell::OnceCell;

use avatar_svg::wild::layout::{Limb, Side};
use avatar_svg::wild::{Generation, Layout};

use super::depth::Depth;
use super::ground::ground_cut;
use super::{AXIS, CELL};
use crate::inflated::islands::{islands, leave_out};
use crate::inflated::scale::Scale;
use crate::inflated::{
    front_z, inflate_body, joined, sweep, sweep_about, thin_spine, BodySpec, Edges, Hinge,
    Silhouette, Sweep, Swept, Welded,
};
use crate::mesh::{mirror_pair, Inflation, MeshError, Region, Solid};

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

/// How far, in canvas units, a grown limb's tube may stray from the line and
/// widths of the 2D limb between its cross-sections.
const LIMB_SLACK: f64 = 0.4;

/// The most triangles a grown creature should have: less than the 12,000 any
/// creature may, as the limbs' share is only estimated.
const MOST_TRIANGLES: usize = 11_800;

/// About how many triangles a grown limb's tube has at most.
const TUBE_TRIANGLES: usize = 640;

/// The farthest from the outline, in canvas units, a grown limb's root looks
/// for the body's depth.
const DEEP: f64 = 24.0;

/// The fewest stretches a grown limb's tube has down its length, so that it
/// bends smoothly between its bones.
const LIMB_STRETCHES: usize = 8;

/// The least front depth over half the trunk's widest row above the ground
/// cut. The front depth otherwise follows the largest disc inside the
/// trunk, which leaves a wide, short body thin and pointed from the side;
/// this floor keeps every body at least this share of its half-width deep
/// in front. Bodies whose largest disc is already deep enough for their
/// width are drawn as before. A body the floor thickens keeps, near its
/// rim, the depth it would have without the floor, and swells to the
/// floor's depth toward its middle ([`crate::mesh::Inflation::swell`]).
///
/// 0.40 was chosen over 0.30 by comparing side views of the corpus and
/// probe bodies under both floors: it is the one that makes wide, short
/// bodies clearly thicker. It thickens 27 of the 77 corpus and probe bodies
/// the Wild tests build, the most by 1.83 times.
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

/// The body and tubes; see [`super::shape`]. The body is the outline
/// inflated about the trunk by the shared inflation
/// ([`crate::inflated::inflate_body`]), with the welded limbs held to their
/// width and the band under the face box flattened; each layered limb pair
/// is the right limb's tube swept and tilted
/// ([`crate::inflated::sweep`]), and its mirror image.
pub(super) fn shape(layout: &Layout, depth: &Depth) -> Result<Shape, MeshError> {
    let welded: Vec<Welded> = layout
        .drawn_limbs()
        .filter(|l| l.welded)
        .map(|l| Welded {
            spine: &l.spine,
            half_widths: &l.half_widths,
        })
        .collect();
    let silhouette = Silhouette {
        outline: layout.outline(),
        trunk: layout.trunk(),
        welded: &welded,
        band: layout.face_band(),
        axis: AXIS,
    };
    let cut = ground_cut(layout);
    let mut spec = BodySpec {
        cell: CELL,
        levels: LEVELS,
        front: depth.front,
        back: depth.back,
        floor: DEPTH_FLOOR,
        cut,
    };
    let mut made = inflate_body(&silhouette, &spec)?;
    if layout.generation() == Generation::V6 {
        // A creature that fills the canvas is meshed on larger cells, which
        // on so large a body show no more than small ones do elsewhere.
        // Earlier versions keep their cells, as they must stay what they
        // are.
        let tubes = layout.drawn_limbs().filter(|l| !l.welded).count();
        let most = MOST_TRIANGLES.saturating_sub(tubes * TUBE_TRIANGLES);
        while made.solid.mesh.triangles.len() > most && spec.cell < 2.0 * CELL {
            spec.cell *= 1.1;
            made = inflate_body(&silhouette, &spec)?;
        }
        // The very end of a tip thinner than a cell can come apart from the
        // rest of it and would float over the creature.
        let islands = islands(&made.solid.mesh);
        leave_out(&mut made.solid, &islands.iter().skip(1).collect::<Vec<_>>());
    }
    let crate::inflated::Body {
        region,
        spec,
        scale,
        thickness,
        half_width,
        solid: body,
    } = made;

    // How deep inside the outline a point lies, for rooting grown limbs.
    let inside = OnceCell::new();
    let inside = |p: [f64; 2]| {
        inside
            .get_or_init(|| Edges::new([layout.outline()], DEEP))
            .signed(p)
    };
    let mut tubes = Vec::new();
    for (index, limb) in layout.limbs().iter().enumerate() {
        if !limb.drawn || limb.welded || limb.side != Side::Right {
            continue;
        }
        let spine: Vec<[f64; 2]> = limb.spine.iter().map(|&(x, y)| [x, y]).collect();
        let root = spine[0];
        let angle = depth.tilt(limb.pair) * std::f64::consts::PI / 180.0;
        let half_depth = limb.half_widths[0] * depth.thickness;
        let body_z = front_z(&body.mesh, root).unwrap_or(0.0).max(0.0);
        let root_z = (TUBE_TUCK * body_z - half_depth).min(0.0) - TUBE_BACK * limb.half_widths[0];
        // A limb reaching below the floor is cut flat there, as the body is.
        let along = Sweep {
            spine: &spine,
            half_widths: &limb.half_widths,
            thickness: depth.thickness,
            segments: SEGMENTS,
            angle,
            root_z,
            floor: cut,
        };
        let swept = match limb.root {
            None => sweep(&along)?,
            Some(root) => grown_limb(limb, root, &along, &inside)?,
        };
        let Some(Swept {
            solid,
            direction,
            tilt,
        }) = swept
        else {
            continue;
        };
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

/// The tube of a limb grown to a form of its own, which `along` says how to
/// sweep: from the point `root` its drawing reaches back to inside the body
/// to the end of its tip, and a tube for each prong of a fork, all turned
/// about the limb's first spine point as one. `inside` says how deep a point
/// lies inside the body's outline.
fn grown_limb(
    limb: &Limb,
    ((x, y), width): ((f64, f64), f64),
    along: &Sweep,
    inside: &dyn Fn([f64; 2]) -> f64,
) -> Result<Option<Swept>, MeshError> {
    let hinge = Hinge::of(along.spine);
    let sweep_line = |spine: &[[f64; 2]], half_widths: &[f64], stretches| {
        let (spine, half_widths) = thin_spine(spine, half_widths, LIMB_SLACK, stretches);
        let line = Sweep {
            spine: &spine,
            half_widths: &half_widths,
            ..*along
        };
        sweep_about(&line, &hinge)
    };
    // Where the skin is a thin horn, the drawing's root can reach through it
    // and out again, held only by its width. A tube needs its end inside.
    let mut root = [x, y];
    if inside(root) <= 0.0 {
        root = deeper(along.spine[0], width, inside);
    }
    // What the body hides to both sides of the limb has no shape of its own:
    // the tube runs straight from the root to the last hidden point.
    let hidden = along
        .spine
        .iter()
        .zip(along.half_widths)
        .take_while(|(p, w)| inside(**p) >= **w)
        .count();
    let from = hidden.saturating_sub(1).min(along.spine.len() - 2);
    let mut spine = vec![root];
    spine.extend(&along.spine[from..]);
    let mut half_widths = vec![width];
    half_widths.extend(&along.half_widths[from..]);
    let mut tubes = vec![sweep_line(&spine, &half_widths, LIMB_STRETCHES)?];
    for prong in &limb.prongs {
        let spine: Vec<[f64; 2]> = prong.spine.iter().map(|&(x, y)| [x, y]).collect();
        tubes.push(sweep_line(&spine, &prong.half_widths, 1)?);
    }
    let mut tubes = tubes.into_iter().flatten();
    let Some(stem) = tubes.next() else {
        return Ok(None);
    };
    let solids = std::iter::once(stem.solid).chain(tubes.map(|t| t.solid));
    Ok(joined(solids.collect()).map(|solid| Swept { solid, ..stem }))
}

/// The point near `from` where a limb `width` wide to each side has the body
/// round it: the nearest one, but a deeper one before a shallow one.
fn deeper(from: [f64; 2], width: f64, inside: &dyn Fn([f64; 2]) -> f64) -> [f64; 2] {
    const REACH: i32 = 24;
    const STEP: f64 = 2.0;
    let mut best = (f64::INFINITY, from);
    for j in -REACH..=REACH {
        for i in -REACH..=REACH {
            let d = [f64::from(i) * STEP, f64::from(j) * STEP];
            let p = [from[0] + d[0], from[1] + d[1]];
            let depth = inside(p).min(width);
            let cost = (d[0] * d[0] + d[1] * d[1]).sqrt() - 2.0 * depth;
            if depth > 0.0 && cost < best.0 {
                best = (cost, p);
            }
        }
    }
    best.1
}
