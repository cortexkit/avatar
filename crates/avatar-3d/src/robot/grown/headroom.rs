//! Where a hand has room beside the head.
//!
//! The drawing raises an arm in front of the head. In 3D the head is as deep
//! as it is wide, and a hand raised straight up beside a narrow body would go
//! into it. An arm that would is turned outward until its hand is clear, at
//! first at the shoulder alone, so that the forearm still points up.

use crate::mesh::Mesh;
use crate::motion::math::{lerp3, normalize, scale, V3};
use crate::motion::ArmRig;
use crate::robot::UNIT;

/// How many heights the head is measured at.
const SLICES: usize = 32;
/// How far a hand keeps from the head, for the head's own small turns.
const MARGIN: f64 = 3.0 * UNIT;
/// How many steps an arm is turned outward in.
const STEPS: u32 = 12;

/// How far the head reaches to each side and to the front and back at each
/// height, in model units at rest.
#[derive(Clone, Debug)]
pub struct Headroom {
    slices: Vec<(f64, [f64; 2], [f64; 2])>,
    round: bool,
    /// How much lower the head may come than at rest.
    drop: f64,
}

/// An arm's pose: the ways its upper arm and forearm point and how far its
/// shoulder slides up. `bent` when only the upper arm was turned outward.
#[derive(Clone, Copy, Debug)]
pub struct Raised {
    pub upper: V3,
    pub fore: V3,
    pub lift: f64,
    pub bent: bool,
}

impl Headroom {
    /// Measures the head's mesh. `round` is whether its cross sections are
    /// ellipses rather than boxes, `drop` how much lower a mood holds the
    /// head than at rest, and `tilt` how much of its half-width its side
    /// comes down by when it tilts toward a raised hand.
    pub fn new(head: &Mesh, round: bool, drop: f64, tilt: f64) -> Self {
        let (lo, hi) = head
            .positions
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[1]), hi.max(p[1]))
            });
        let step = (hi - lo) / SLICES as f64;
        let height = |i: usize| lo + step * (i as f64 + 0.5);
        let mut reach = [[[f64::INFINITY, f64::NEG_INFINITY]; 2]; SLICES];
        for t in &head.triangles {
            for k in 0..3 {
                let [a, b] = [t[k], t[(k + 1) % 3]].map(|v| head.positions[v as usize]);
                // Each edge is in two triangles, once each way.
                if a[1] >= b[1] {
                    continue;
                }
                let first = ((a[1] - lo) / step - 0.5).ceil().max(0.0) as usize;
                for (i, slice) in reach.iter_mut().enumerate().skip(first) {
                    let y = height(i);
                    if y > b[1] {
                        break;
                    }
                    let p = lerp3(a, b, (y - a[1]) / (b[1] - a[1]));
                    for (r, v) in slice.iter_mut().zip([p[0], p[2]]) {
                        *r = [r[0].min(v), r[1].max(v)];
                    }
                }
            }
        }
        let slices: Vec<_> = reach
            .iter()
            .enumerate()
            .map(|(i, r)| (height(i), r[0], r[1]))
            .collect();
        let wide = slices
            .iter()
            .map(|(_, x, _)| 0.5 * (x[1] - x[0]))
            .fold(0.0, f64::max);
        Self {
            slices,
            round,
            drop: drop.max(0.0) + tilt * wide,
        }
    }

    /// Whether a ball of radius `r` about `p` comes near the head.
    fn near(&self, p: V3, r: f64) -> bool {
        let r = r + MARGIN;
        self.slices.iter().any(|(y, x, z)| {
            if p[1] > y + r || p[1] < y - r - self.drop {
                return false;
            }
            let off = |span: &[f64; 2], v: f64| {
                let half = 0.5 * (span[1] - span[0]) + r;
                (v - 0.5 * (span[0] + span[1])).abs() / half
            };
            let (a, b) = (off(x, p[0]), off(z, p[2]));
            if self.round {
                a * a + b * b < 1.0
            } else {
                a < 1.0 && b < 1.0
            }
        })
    }

    /// Whether the arm in this pose, `hand` its hand's size unit, has room.
    fn clear(&self, arm: &ArmRig, pose: &Raised, hand: f64) -> bool {
        let [s, e, w] = arm.joints;
        let long = |a: V3, b: V3| {
            let d = [0, 1, 2].map(|k| b[k] - a[k]);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        };
        let on = |p: V3, d: V3, l: f64| {
            let d = scale(d, l);
            [0, 1, 2].map(|k| p[k] + d[k])
        };
        let shoulder = [s[0], s[1] + pose.lift, s[2]];
        let elbow = on(shoulder, pose.upper, long(s, e));
        let wrist = on(elbow, pose.fore, long(e, w));
        let palm = on(wrist, pose.fore, 9.0 * hand);
        let tip = on(wrist, pose.fore, 17.0 * hand);
        !(self.near(wrist, 2.0 * UNIT) || self.near(palm, 6.0 * hand) || self.near(tip, 4.0 * hand))
    }

    /// `pose`, turned outward as little as gives the hand room, whether the
    /// arm is held there or turned by `swing` between its two ends.
    pub fn outward(
        &self,
        arm: &ArmRig,
        pose: Raised,
        hand: f64,
        swing: &impl Fn(&Raised, f64) -> Raised,
        ends: &[f64],
    ) -> Raised {
        let out = normalize([arm.side, 0.1, 0.25]);
        let toward = |d: V3, t: f64| normalize(lerp3(d, out, t));
        let mut last = pose;
        for i in 0..=STEPS {
            let t = f64::from(i) / f64::from(STEPS);
            for bent in [true, false] {
                if (bent && !arm.elbow) || (i == 0 && bent) {
                    continue;
                }
                last = Raised {
                    upper: toward(pose.upper, t),
                    fore: if bent {
                        pose.fore
                    } else {
                        toward(pose.fore, t)
                    },
                    lift: pose.lift * (1.0 - t),
                    bent,
                };
                if i == 0 {
                    last = pose;
                }
                if ends
                    .iter()
                    .all(|e| self.clear(arm, &swing(&last, *e), hand))
                {
                    return last;
                }
            }
        }
        last
    }
}
