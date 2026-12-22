//! The grown face. Every amount version 3 reads in steps for the eyes,
//! brows, nose and mouth moves smoothly by a fine gene of its own (their
//! places are in [`super::fine`]), and the nose, the feature a cartoonist
//! varies most, grows within its kind: a longer or shorter bridge that may
//! bend, a wider or narrower body, a tip that drops or lifts and swells, and
//! nostrils that flare.

use super::Grow;
use crate::face::NoseMark;
use crate::genes::grown::FACE;
use crate::geom::{lerp, pt, step, Pt};

/// How a nose grows within its kind.
#[derive(Clone, Copy, Debug)]
pub struct NoseGrow {
    /// How much wider, as a factor.
    width: f64,
    /// How much longer the bridge above the base, as a factor.
    length: f64,
    /// How far the tip drops (positive) or lifts, in frame units.
    drop: f64,
    /// How much larger the round parts of the tip are, as a factor.
    tip: f64,
    /// How far the nostrils flare out, as a share of the nose's width.
    flare: f64,
    /// How far the bridge bends sideways per unit of its height.
    bend: f64,
}

impl NoseGrow {
    /// The nose genes of a head of size `sz`.
    pub fn read(gr: &Grow, sz: f64) -> Self {
        let o = FACE;
        Self {
            width: lerp(0.8, 1.22, gr.unit(o)),
            length: lerp(0.78, 1.26, gr.unit(o + 1)),
            drop: 2.2 * sz * gr.signed(o + 2),
            tip: lerp(0.82, 1.25, gr.unit(o + 3)),
            flare: 0.25 * gr.signed(o + 4),
            bend: 0.14 * gr.signed(o + 5),
        }
    }

    /// Where a point of a nose whose base is at height `yb` and which is `w`
    /// units wide moves to.
    fn warp(&self, p: Pt, yb: f64, w: f64) -> Pt {
        let up = (yb - p.y).max(0.0);
        let y = if p.y < yb { yb - up * self.length } else { p.y };
        // The tip and the nostrils are the parts near the base.
        let near = 1.0 - step(0.0, 9.0, (p.y - yb).abs());
        let side = if p.x < 0.0 { -1.0 } else { 1.0 };
        let x = p.x * self.width
            + side * self.flare * w * step(0.35 * w, 0.9 * w, p.x.abs()) * near
            + self.bend * up * self.length;
        pt(x, y + self.drop * near).with_sharp(p.sharp)
    }

    /// Grows the marks of a nose whose base is at height `yb` and which is
    /// `w` units wide.
    pub fn grow(&self, marks: Vec<NoseMark>, yb: f64, w: f64) -> Vec<NoseMark> {
        let warp = |p: Pt| self.warp(p, yb, w);
        marks
            .into_iter()
            .map(|m| match m {
                NoseMark::Stroke { pts, k, press } => NoseMark::Stroke {
                    pts: pts.into_iter().map(warp).collect(),
                    k,
                    press,
                },
                NoseMark::Blob { pts } => NoseMark::Blob {
                    pts: pts.into_iter().map(warp).collect(),
                },
                NoseMark::Dot { x, y, r, fine } => {
                    let q = warp(pt(x, y));
                    NoseMark::Dot {
                        x: q.x,
                        y: q.y,
                        r: r * self.tip,
                        fine,
                    }
                }
                NoseMark::Button { x, y, r } => {
                    let q = warp(pt(x, y));
                    NoseMark::Button {
                        x: q.x,
                        y: q.y,
                        r: r * self.tip,
                    }
                }
            })
            .collect()
    }
}
