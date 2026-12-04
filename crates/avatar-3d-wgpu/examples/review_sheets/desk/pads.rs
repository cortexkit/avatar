//! Keypads brought to the hands, for a robot whose hands cannot reach a
//! keyboard on the desk: a small pad of keys under each hand, near where the
//! working posture holds it, on a support from the station or the floor.
//! When the two hands' pads come close they become one tray.
//!
//! A pad's place is searched for, one hand at a time. Each try is a target
//! for the hand's centre on a grid round the shoulder, within the arm's
//! reach. The tries nearest the best place come first; the best place is
//! where the working posture holds the hand, brought out in front of the
//! trunk at that height. The arm is solved toward the target, and the try
//! is kept when all of these hold:
//!
//! - the hand is clear of the robot's trunk;
//! - a pad under the hand is clear of the trunk, the desk and the monitor;
//! - the arm is clear of the desk and the monitor;
//! - the pad can be held up: by a riser from the desk top when it lies over
//!   the desk, by a rod to the desk's front edge, or by a post from the
//!   floor, each clear of the trunk.
//!
//! The trunk is taken as each of its parts' bounding boxes, which errs on
//! the side of keeping the pads away.

use avatar_3d::model::Model;
use avatar_3d::motion::math::{add, distance, length, lerp3, normalize, V3};
use avatar_3d::motion::Pose;

use super::station::posed_some;
use super::typing::Rig;

/// An axis-aligned box.
#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub lo: V3,
    pub hi: V3,
}

impl Aabb {
    /// The box round some points.
    pub fn of<'p>(points: impl IntoIterator<Item = &'p V3>) -> Self {
        let mut b = Aabb {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        for p in points {
            for k in 0..3 {
                b.lo[k] = b.lo[k].min(p[k]);
                b.hi[k] = b.hi[k].max(p[k]);
            }
        }
        b
    }

    /// The box grown by `by` on every side (shrunk when `by` is negative).
    pub fn grown(self, by: f64) -> Self {
        Aabb {
            lo: self.lo.map(|v| v - by),
            hi: self.hi.map(|v| v + by),
        }
    }

    /// The box holding both.
    pub fn union(self, other: Aabb) -> Self {
        Aabb {
            lo: [0, 1, 2].map(|k| self.lo[k].min(other.lo[k])),
            hi: [0, 1, 2].map(|k| self.hi[k].max(other.hi[k])),
        }
    }

    pub fn overlaps(&self, other: &Aabb) -> bool {
        (0..3).all(|k| self.lo[k] < other.hi[k] && other.lo[k] < self.hi[k])
    }

    pub fn holds(&self, p: V3) -> bool {
        (0..3).all(|k| self.lo[k] < p[k] && p[k] < self.hi[k])
    }

    pub fn centre(&self) -> V3 {
        [0, 1, 2].map(|k| 0.5 * (self.lo[k] + self.hi[k]))
    }

    pub fn size(&self) -> V3 {
        [0, 1, 2].map(|k| self.hi[k] - self.lo[k])
    }
}

/// What holds a pad up.
#[derive(Clone, Copy, Debug)]
pub enum Support {
    /// A block from the desk top, at this height, up to the pad.
    Riser { from: f64 },
    /// A rod from under the pad to this point on the desk's front edge.
    Rod { to: V3 },
    /// A post from the floor up to the pad, on a foot.
    Post,
}

/// A pad of keys under one or two hands.
#[derive(Clone, Debug)]
pub struct Pad {
    /// The pad's box; its keys' tops are its top.
    pub bounds: Aabb,
    pub support: Support,
    /// The arms that type on it, as indices into the rig's arms, each with
    /// its hand centre's target.
    pub hands: Vec<(usize, V3)>,
}

/// The station a pad keeps clear of and may hang from.
pub struct Footing {
    /// The desk (or the stand's deck) as one box, down to the floor.
    pub desk: Aabb,
    /// The desk top's thickness.
    pub top_t: f64,
    /// The monitor's parts.
    pub monitor: Vec<Aabb>,
}

/// The sizes of a pad and its support.
#[derive(Clone, Copy, Debug)]
pub struct PadSize {
    /// How far the hand's points lie from its centre at most.
    pub hand_r: f64,
    /// A key cap's height.
    pub key_h: f64,
    /// The pad base's thickness.
    pub base_t: f64,
    /// A rod's or post's radius.
    pub rod_r: f64,
    /// The robot's height.
    pub height: f64,
}

impl PadSize {
    /// The pad's whole thickness, keys included.
    pub fn thickness(&self) -> f64 {
        self.base_t + self.key_h - 0.2 * self.key_h
    }
}

/// The search's view of the robot and the station.
pub struct Search<'a> {
    pub robot: &'a Model,
    pub rig: &'a Rig,
    /// The working posture the hands type in.
    pub pose: &'a Pose,
    /// Each trunk part's box in `pose`.
    pub trunk: Vec<Aabb>,
    pub footing: Footing,
    pub size: PadSize,
}

impl Search<'_> {
    /// Pads for every arm that can have one, two close ones merged into a
    /// tray.
    pub fn pads(&self) -> Vec<Pad> {
        let mut pads: Vec<Pad> = Vec::new();
        for i in 0..self.rig.arms.len() {
            let Some(pad) = self.place(i, &pads) else {
                continue;
            };
            pads.push(pad);
        }
        if pads.len() == 2 {
            if let Some(tray) = self.merge(&pads[0], &pads[1]) {
                return vec![tray];
            }
        }
        pads
    }

    /// The nearest place for arm `i`'s pad that keeps clear of `others`.
    fn place(&self, i: usize, others: &[Pad]) -> Option<Pad> {
        let robot = self.robot;
        let rig = self.rig;
        let arm = &rig.arms[i];
        let h = self.size.height;
        let s = rig.shoulder(self.pose, arm);
        let len = rig.length(robot, self.pose, arm);
        // Where the hand would best type: where the working posture holds
        // it, brought out in front of the trunk at that height.
        let held = rig.centre(robot, self.pose, arm);
        let front = self
            .trunk
            .iter()
            .filter(|b| b.lo[1] <= held[1] && held[1] <= b.hi[1])
            .map(|b| b.hi[2])
            .fold(f64::NEG_INFINITY, f64::max);
        let best = [held[0], held[1], held[2].max(front + self.size.hand_r)];
        // Tries over a grid round the shoulder, a twelfth of the arm apart,
        // within the arm's reach (on it, for an arm without an elbow),
        // nearest the best place first.
        let step = len / 12.0;
        let mut tries: Vec<(f64, V3)> = Vec::new();
        for ix in -5..=12 {
            for iy in -13..=4 {
                for iz in -5..=13 {
                    let v = [
                        arm.side * f64::from(ix) * step,
                        f64::from(iy) * step,
                        f64::from(iz) * step,
                    ];
                    let reach = length(v);
                    let target = if arm.elbow {
                        if reach > 0.97 * len || reach < 0.3 * len {
                            continue;
                        }
                        add(s, v)
                    } else {
                        if reach == 0.0 {
                            continue;
                        }
                        add(s, scale_to(v, len))
                    };
                    tries.push((distance(target, best), target));
                }
            }
        }
        tries.sort_by(|a, b| a.0.total_cmp(&b.0));
        tries.dedup_by(|a, b| distance(a.1, b.1) < 1e-9);
        let tight: Vec<Aabb> = self.trunk.iter().map(|b| b.grown(-0.005 * h)).collect();
        let station = self.station_boxes();
        for (_, target) in tries {
            let mut trial = self.pose.clone();
            rig.solve(robot, &mut trial, arm, target, 1.0);
            let grip = rig.grip(robot, &trial, arm);
            if grip.iter().any(|p| tight.iter().any(|b| b.holds(*p))) {
                continue;
            }
            let bounds = self.pad_under(&grip);
            if !self.clear(&bounds) || others.iter().any(|o| o.bounds.overlaps(&bounds)) {
                continue;
            }
            if posed_some(robot, &trial, rig.arm_parts(arm))
                .iter()
                .any(|p| station.iter().any(|b| b.holds(*p)))
            {
                continue;
            }
            let Some(support) = self.support(&bounds) else {
                continue;
            };
            return Some(Pad {
                bounds,
                support,
                hands: vec![(i, rig.centre(robot, &trial, arm))],
            });
        }
        None
    }

    /// The desk and the monitor's parts.
    fn station_boxes(&self) -> Vec<Aabb> {
        let mut boxes = vec![self.footing.desk];
        boxes.extend(self.footing.monitor.iter().copied());
        boxes
    }

    /// The pad under a hand whose points are `grip`: a little wider and
    /// deeper than the hand, and at least 15% of the robot's height wide
    /// and 10% deep so it reads at a glance, its keys' tops at the hand's
    /// lowest point.
    fn pad_under(&self, grip: &[V3]) -> Aabb {
        let hand = Aabb::of(grip);
        let r = self.size.hand_r;
        let h = self.size.height;
        let margin = 0.2 * r;
        let mut lo = [hand.lo[0] - margin, 0.0, hand.lo[2] - margin];
        let mut hi = [hand.hi[0] + margin, hand.lo[1], hand.hi[2] + margin];
        for (k, least) in [(0, (2.6 * r).max(0.15 * h)), (2, (1.8 * r).max(0.1 * h))] {
            let short = least - (hi[k] - lo[k]);
            if short > 0.0 {
                lo[k] -= 0.5 * short;
                hi[k] += 0.5 * short;
            }
        }
        lo[1] = hi[1] - self.size.thickness();
        Aabb { lo, hi }
    }

    /// Whether a box keeps clear of the trunk, the desk and the monitor.
    fn clear(&self, b: &Aabb) -> bool {
        let gap = 0.01 * self.size.height;
        self.trunk.iter().all(|t| !t.grown(gap).overlaps(b))
            && self.station_boxes().iter().all(|s| !s.overlaps(b))
    }

    /// Whether a rod of radius `r` from `a` to `b` keeps clear, tested at
    /// 17 points along its centre line. Each point stays outside the
    /// trunk's boxes grown by the rod's radius and a small gap. Each point
    /// but those on the last tenth of the rod, where it meets the station,
    /// also stays outside the desk's and the monitor's boxes; there only
    /// the centre line is tested, so the rod's skin may graze the station
    /// as it slants in to meet the desk's edge.
    fn rod_clear(&self, a: V3, b: V3, r: f64) -> bool {
        let gap = 0.01 * self.size.height + r;
        let trunk: Vec<Aabb> = self.trunk.iter().map(|t| t.grown(gap)).collect();
        let station = self.station_boxes();
        (0..=16).all(|k| {
            let f = f64::from(k) / 16.0;
            let p = lerp3(a, b, f);
            trunk.iter().all(|t| !t.holds(p)) && (f > 0.9 || station.iter().all(|s| !s.holds(p)))
        })
    }

    /// How a pad can be held up, if at all: a riser when it lies over the
    /// desk, else a rod forward to the desk's front edge, else a post from
    /// the floor.
    fn support(&self, pad: &Aabb) -> Option<Support> {
        let desk = &self.footing.desk;
        let c = pad.centre();
        let bottom = pad.lo[1];
        let r = self.size.rod_r;
        let over_desk =
            desk.lo[0] < c[0] && c[0] < desk.hi[0] && desk.lo[2] < c[2] && c[2] < desk.hi[2];
        if over_desk {
            if bottom < desk.hi[1] {
                return None;
            }
            let riser = Aabb {
                lo: [
                    c[0] - 0.3 * pad.size()[0],
                    desk.hi[1],
                    c[2] - 0.3 * pad.size()[2],
                ],
                hi: [
                    c[0] + 0.3 * pad.size()[0],
                    bottom,
                    c[2] + 0.3 * pad.size()[2],
                ],
            };
            let gap = 0.01 * self.size.height;
            return self
                .trunk
                .iter()
                .all(|t| !t.grown(gap).overlaps(&riser))
                .then_some(Support::Riser { from: desk.hi[1] });
        }
        let under = [c[0], bottom - r, c[2]];
        let to = [
            c[0].clamp(desk.lo[0] + 2.0 * r, desk.hi[0] - 2.0 * r),
            desk.hi[1] - 0.5 * self.footing.top_t,
            desk.lo[2] + r,
        ];
        if to[2] > under[2] + r
            && distance(under, to) < 0.7 * self.size.height
            && self.rod_clear(under, to, r)
        {
            return Some(Support::Rod { to });
        }
        let floor = [c[0], 0.0, c[2]];
        let foot = Aabb {
            lo: [c[0] - 3.0 * r, 0.0, c[2] - 2.5 * r],
            hi: [c[0] + 3.0 * r, 0.8 * r, c[2] + 2.5 * r],
        };
        (self.rod_clear(under, floor, r) && self.clear(&foot)).then_some(Support::Post)
    }

    /// The two pads as one tray, when they lie close enough and the tray
    /// keeps clear and can be held up.
    fn merge(&self, a: &Pad, b: &Pad) -> Option<Pad> {
        let r = self.size.hand_r;
        let h = self.size.height;
        let gap_x = (b.bounds.lo[0] - a.bounds.hi[0]).max(a.bounds.lo[0] - b.bounds.hi[0]);
        let gap_z = (b.bounds.lo[2] - a.bounds.hi[2]).max(a.bounds.lo[2] - b.bounds.hi[2]);
        let step = (a.bounds.hi[1] - b.bounds.hi[1]).abs();
        if gap_x > 0.3 * h || gap_z > 0.6 * r || step > 0.05 * h {
            return None;
        }
        let mut bounds = a.bounds.union(b.bounds);
        bounds.lo[1] = bounds.hi[1] - self.size.thickness();
        if !self.clear(&bounds) {
            return None;
        }
        let support = self.support(&bounds)?;
        let mut hands = a.hands.clone();
        hands.extend(b.hands.iter().copied());
        Some(Pad {
            bounds,
            support,
            hands,
        })
    }
}

/// `v` scaled to length `len`.
fn scale_to(v: V3, len: f64) -> V3 {
    let u = normalize(v);
    [u[0] * len, u[1] * len, u[2] * len]
}
