//! The body and the layered limbs' tubes in canvas units, before the lean
//! and the move to model space. A lopsided creature's are those of the even
//! creature it was bent from.

use avatar_svg::wild::layout::Side;
use avatar_svg::wild::Layout;

use super::depth::Depth;
use super::ground::ground_cut;
use super::grown::{eased, grown_body, GrownLimbs};
use super::{AXIS, CELL};
use crate::inflated::scale::Scale;
use crate::inflated::{
    front_z, inflate_body, sweep, Body, BodySpec, Silhouette, Sweep, Swept, Welded,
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
    /// Over how many canvas units to either side of the root the tilt sets
    /// in, on a limb that reaches further back into the body than its spine;
    /// `None` for a tube that is tilted as a whole.
    ease: Option<f64>,
}

impl Tube {
    /// The tube's middle along z at plane point `p`.
    pub fn z_at(&self, p: [f64; 2]) -> f64 {
        let r = self.spine[0];
        let on = (p[0] - r[0]) * self.direction[0] + (p[1] - r[1]) * self.direction[1];
        self.root_z + self.tilt * self.ease.map_or(on, |ease| eased(on, ease).0)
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
    let spec = BodySpec {
        cell: CELL,
        levels: LEVELS,
        front: depth.front,
        back: depth.back,
        floor: DEPTH_FLOOR,
        cut,
    };
    let grown = GrownLimbs::of(layout);
    let made = match &grown {
        Some(limbs) => grown_body(&silhouette, spec, limbs.triangles())?,
        None => inflate_body(&silhouette, &spec)?,
    };
    let Body {
        region,
        spec,
        scale,
        thickness,
        half_width,
        solid: body,
    } = made;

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
        let mut along = Sweep {
            spine: &spine,
            half_widths: &limb.half_widths,
            thickness: depth.thickness,
            segments: SEGMENTS,
            angle,
            root_z,
            floor: cut,
        };
        let swept = match &grown {
            None => sweep(&along)?,
            Some(limbs) => {
                along.root_z += limbs.set_back(index, &along, &body.mesh);
                limbs.sweep(index, &along)?
            }
        };
        let root_z = along.root_z;
        let ease = grown.is_some().then_some(limb.half_widths[0]);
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
            ease,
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
                ease,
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
