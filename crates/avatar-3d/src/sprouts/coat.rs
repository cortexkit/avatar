//! The coat: at each site on the body's rim, every element the layout
//! lists along its own direction (thorns and spines as cones, bracts as
//! thin sheets, fuzz as short thin tubes), behind the body's middle plane
//! as the 2D draws the coat behind the stems, each site on a bone of its
//! own.

use avatar_sprouts::layout::{Coat, Lens};

use super::materials::Look;
use super::plan::{Class, Piece, Plan, Weights};
use super::round::spike;
use super::shoots::Ctx;
use super::solids::{clip, cone, joined, lens_sheet, shift_z, tube, z_range};
use super::{Source, GAP};
use crate::mesh::Solid;

/// A cone's depth over its width.
const CONE_DEPTH: f64 = 0.9;

/// The share of its root's width a strand of fuzz keeps at its tip.
const FUZZ_TIP: f64 = 0.7;

/// Builds the coat into `plan`; returns each site's bone request and its
/// elements' tips (canvas x, y, z), in layout order.
pub(super) fn coat(cx: &Ctx, plan: &mut Plan, coat: &Coat) -> Vec<(usize, Vec<[f64; 3]>)> {
    let (density, ground) = (cx.density, cx.ground);
    let colour = coat.fill.unwrap_or(cx.layout.colours().thorn);
    let line = 0.5 * coat.line_width;
    let mut out = Vec::new();
    for (i, site) in coat.sites.iter().enumerate() {
        let mut solids: Vec<Solid> = Vec::new();
        for e in &site.elements {
            let root = [e.root.0, e.root.1];
            let tip = [e.tip.0, e.tip.1];
            let solid = match coat.kind {
                "bracts" => {
                    let length = ((tip[0] - root[0]) * (tip[0] - root[0])
                        + (tip[1] - root[1]) * (tip[1] - root[1]))
                        .sqrt();
                    lens_sheet(
                        &Lens {
                            base: e.root,
                            direction: e.direction,
                            length,
                            half_width: e.half_width,
                            roundness: 0.3,
                        },
                        line,
                        cx.depth.sheet,
                        0.0,
                        density,
                    )
                }
                "fuzz" => tube(&[root, tip], &[line, FUZZ_TIP * line], 1.0, density),
                _ => {
                    let half = e.half_width.max(0.0) + line;
                    if density.grown() {
                        let foot =
                            |k: f64| [root[0] - k * e.direction.1, root[1] + k * e.direction.0];
                        spike(foot(-half), tip, foot(half), CONE_DEPTH, density)
                    } else {
                        cone(root, tip, half, CONE_DEPTH)
                    }
                }
            };
            solids.extend(solid);
        }
        let hi = solids
            .iter()
            .map(|s| z_range(s)[1])
            .fold(f64::NEG_INFINITY, f64::max);
        let c = -GAP - hi;
        let placed: Vec<Solid> = solids
            .iter()
            .filter_map(|s| {
                let mut s = s.clone();
                shift_z(&mut s, c);
                clip(&s, ground)
            })
            .collect();
        let bone = plan.req(
            format!("coat.{i}"),
            cx.trunk([site.point.0, site.point.1]),
            [site.point.0, site.point.1, c],
            Class::Coat { site: i },
        );
        let tips = site
            .elements
            .iter()
            .map(|e| [e.tip.0, e.tip.1, c])
            .collect();
        if let Some(solid) = joined(&placed) {
            plan.pieces.push(Piece {
                name: format!("coat.{i}"),
                colour,
                look: Look::Vinyl,
                solid,
                weights: Weights::Rigid(bone),
                source: Source::Coat { site: i },
            });
        }
        out.push((bone, tips));
    }
    out
}
