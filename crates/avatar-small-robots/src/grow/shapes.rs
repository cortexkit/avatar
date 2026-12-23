//! The finished geometry of a grown robot's parts.
//!
//! Version 4 works each shape out once, from its genes, in the functions
//! beside the drawing code. The drawing strokes and fills what they return,
//! and [`crate::layout::Layout::grown`] hands the same geometry out, so that
//! whatever builds the robot in another way (in 3D, say) never repeats a
//! formula that turns a gene into a shape.
//!
//! All of it is in pre-fit robot units, x to the right and y down, and
//! without the ink line the drawing adds round a part. A closed outline is
//! its points in order, without a repeated closing point.

use crate::geom::{place, poly_sample, unit_of, Cp};
use crate::grow::limbs::BoltHead;
use crate::kit::{mix, P2};
use crate::layout::HULL_CORNER_STEPS;

/// A line with a half-width at each of its points: a limb, a finger, a mast
/// or a cable. Its ends are round.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Stem {
    /// The points of the centre line, from the root to the tip.
    pub points: Vec<[f64; 2]>,
    /// The half-width across the line at each point.
    pub half_widths: Vec<f64>,
}

impl Stem {
    /// A line of one width all along.
    pub(crate) fn even(points: &[P2], width: f64) -> Self {
        Self {
            points: points.to_vec(),
            half_widths: vec![width / 2.0; points.len()],
        }
    }
}

/// A disc: a ball, a round boss or a wheel seen on its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Disc {
    /// The middle.
    pub centre: [f64; 2],
    /// The radius.
    pub radius: f64,
}

impl Disc {
    pub(crate) fn new((centre, radius): (P2, f64)) -> Self {
        Self { centre, radius }
    }
}

/// A bolt head at a joint.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Bolt {
    /// The middle.
    pub centre: [f64; 2],
    /// Half the width of the head.
    pub radius: f64,
    /// The head's closed outline, from a rounded square to a disc.
    pub outline: Vec<[f64; 2]>,
    /// The radius of the sunk hub in its middle.
    pub hub: f64,
}

impl Bolt {
    pub(crate) fn new(b: &BoltHead) -> Self {
        Self {
            centre: b.centre,
            radius: b.r,
            outline: outline(&b.pts()),
            hub: b.hub,
        }
    }
}

/// A turned part: a solid of revolution seen from the side.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Turned {
    /// Where the axis starts.
    pub base: [f64; 2],
    /// The unit direction of the axis.
    pub axis: [f64; 2],
    /// The profile along the axis, each point the distance from the base
    /// along the axis and the half-width there, from the first end to the
    /// last. Neither end is closed to the axis.
    pub profile: Vec<[f64; 2]>,
}

impl Turned {
    /// The turned part whose outline is `corners`, a closed outline that is
    /// its own mirror image about the line from `base` along the unit
    /// vector `axis`.
    pub(crate) fn of(base: P2, axis: P2, corners: &[Cp]) -> Self {
        let local: Vec<P2> = poly_sample(corners, HULL_CORNER_STEPS)
            .iter()
            .map(|p| {
                let d = [p[0] - base[0], p[1] - base[1]];
                [
                    d[0] * axis[0] + d[1] * axis[1],
                    d[1] * axis[0] - d[0] * axis[1],
                ]
            })
            .collect();
        // The run of points on one side of the axis, in outline order.
        let n = local.len();
        let on = |i: usize| local[i % n][1] > 1e-6;
        let start = (0..n).find(|&i| on(i) && !on(i + n - 1)).unwrap_or(0);
        let mut profile: Vec<P2> = (start..start + n)
            .take_while(|&i| on(i))
            .map(|i| local[i % n])
            .collect();
        if profile
            .first()
            .zip(profile.last())
            .is_some_and(|(a, b)| a[0] > b[0])
        {
            profile.reverse();
        }
        profile.dedup();
        Self {
            base,
            axis,
            profile,
        }
    }
}

/// A coil spring, or a rod bent in a zigzag, between two points.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Spring {
    /// Where it starts and ends.
    pub ends: [[f64; 2]; 2],
    /// How far the wire's middle swings to each side.
    pub swing: f64,
    /// How many runs from side to side it takes; two make one turn.
    pub runs: u32,
    /// Half the thickness of the wire.
    pub half_width: f64,
}

impl Spring {
    /// The zigzag's own points, end to end.
    pub fn zigzag(&self) -> Vec<[f64; 2]> {
        let [a, b] = self.ends;
        let u = unit_of(a, b);
        let len = crate::kit::hyp(b[0] - a[0], b[1] - a[1]);
        let mut pts = vec![a];
        for i in 1..self.runs {
            pts.push(place(
                a,
                u,
                if i % 2 == 1 { self.swing } else { -self.swing },
                len * f64::from(i) / f64::from(self.runs),
            ));
        }
        pts.push(b);
        pts
    }
}

/// A closed outline as points, its rounded corners sampled.
pub(crate) fn outline(corners: &[Cp]) -> Vec<P2> {
    let mut points = poly_sample(corners, HULL_CORNER_STEPS);
    points.dedup();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    points
}

/// A straight part that tapers: from `a` to `b`, `w` wide at its start, its
/// middle and its end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Taper {
    pub(crate) a: P2,
    pub(crate) b: P2,
    pub(crate) w: [f64; 3],
}

impl Taper {
    /// The part as a line with half-widths.
    pub(crate) fn stem(&self) -> Stem {
        Stem {
            points: vec![self.a, mix(self.a, self.b, 0.5), self.b],
            half_widths: self.w.map(|w| w / 2.0).to_vec(),
        }
    }
}

/// The quadratic from `a` to `b` that bends towards `c` as a line of one
/// width in `n` pieces.
pub(crate) fn curve(a: P2, c: P2, b: P2, width: f64, n: u32) -> Stem {
    let points: Vec<P2> = (0..=n)
        .map(|i| crate::geom::quad_at(a, c, b, f64::from(i) / f64::from(n)))
        .collect();
    Stem::even(&points, width)
}
