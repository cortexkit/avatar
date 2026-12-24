//! The solids grown shapes are made of, about z = 0 in canvas units.
//!
//! Version 3 inflates every filled outline on a grid. A grown creature has
//! more, thinner and rounder pieces than such a grid can hold, but the
//! drawing says how each outline runs ([`Run`]), so each piece is made
//! directly from its own points: a limb is spanned between its two sides,
//! and an egg or a ball from its middle to its outline. That keeps the whole
//! outline, thin ends included, and takes fewer triangles.

use avatar_svg::wild::math;
use avatar_wild_plus::layout::Run;

use crate::inflated::joined;
use crate::mesh::{check, Mesh, Region, Solid};

/// How far, in canvas units, a side of a limb may stray from the drawing's
/// between two of its cross-sections.
const SLACK: f64 = 0.2;

/// The least half-width of a cross-section between a limb's two ends.
const NARROWEST: f64 = 0.25;

/// The least half-depth of a solid, in canvas units: a leaf thinner than
/// this is a hard edge from the side.
const THINNEST: f64 = 0.9;

/// How finely the solids of a creature are made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Detail(f64);

impl Detail {
    /// As fine as a creature with few parts can be.
    pub const FULL: Detail = Detail(1.0);
    /// The coarsest a creature with very many parts is made. Its parts are
    /// smaller too, so they show no more corners than other creatures' do.
    const LEAST: f64 = 0.5;

    /// As fine as makes solids that have `triangles` triangles at
    /// [`Self::FULL`] have about `most`, but no coarser than the coarsest.
    pub fn within(triangles: usize, most: f64) -> Self {
        let k = (most / triangles.max(1) as f64).sqrt();
        Self(k.clamp(Self::LEAST, 1.0))
    }

    /// The points round a round thing of radius `r`: 32 where it shows large
    /// and fewer where it is small, so that at the size of a phone's screen
    /// no corner of it stands out by more than about a third of a pixel.
    pub fn round(self, r: f64) -> u32 {
        let n = 7.5 * r.max(0.0).sqrt() * self.0;
        (2 * (n / 2.0).ceil() as u32).clamp(8, 32)
    }

    /// The points round a limb whose greatest half-width is `w` and which is
    /// `thickness` times as deep. Seen from the front it has its outline
    /// however few they are, and a flat one shows nothing of its corners
    /// from anywhere.
    fn limb(self, w: f64, thickness: f64) -> usize {
        let deep = w * thickness * self.0 * self.0;
        if deep < 0.8 {
            4
        } else if deep < 3.0 {
            8
        } else if deep < 7.0 {
            12
        } else {
            16
        }
    }

    /// How long a stretch of something may be that is `length` long at
    /// [`Self::FULL`].
    pub fn stretch(self, length: f64) -> f64 {
        length / self.0
    }
}

/// One cross-section of a limb: its middle, and the way from there to its
/// left side in the drawing's plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub middle: [f64; 2],
    pub half: [f64; 2],
}

impl Section {
    /// The section between the points `a` and `b`, `reach` wider at both.
    /// `None` where the two are one point.
    fn between(a: [f64; 2], b: [f64; 2], reach: f64) -> Option<Self> {
        let half = [0.5 * (a[0] - b[0]), 0.5 * (a[1] - b[1])];
        let w = size(half);
        (w > 1e-3).then(|| Self {
            middle: [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
            half: half.map(|v| v * (w + reach).max(NARROWEST) / w),
        })
    }

    pub fn width(&self) -> f64 {
        size(self.half)
    }

    fn side(&self, sign: f64) -> [f64; 2] {
        [
            self.middle[0] + sign * self.half[0],
            self.middle[1] + sign * self.half[1],
        ]
    }

    /// The section moved by `by` and `k` times as wide.
    fn moved(&self, by: [f64; 2], k: f64) -> Self {
        Self {
            middle: [self.middle[0] + by[0], self.middle[1] + by[1]],
            half: self.half.map(|v| v * k),
        }
    }
}

/// A limb as the drawing has it: its cross-sections from its root to where
/// its end begins, and the very end.
#[derive(Clone, Debug, PartialEq)]
pub struct Limb {
    pub sections: Vec<Section>,
    pub end: [f64; 2],
    /// Whether its end is round, or else a point.
    pub blunt: bool,
}

/// How many steps round off the end of a limb.
const END_STEPS: u32 = 3;

impl Limb {
    /// The limb with the outline `ring`, which runs down one side of it and
    /// back up the other, `reach` wider on every side than the drawing has
    /// it. A `blunt` end is made round. `None` for a ring without length.
    pub fn of(ring: &[[f64; 2]], blunt: bool, reach: f64) -> Option<Self> {
        let n = ring.len();
        let mut pairs = n / 2;
        // The points of a blunt end but its tip lie on the round end drawn
        // with as few points as read as round on paper; it is made round
        // here.
        if blunt && n % 2 == 1 && pairs > 2 {
            pairs -= 1;
        }
        let mut sections: Vec<Section> = Vec::with_capacity(pairs);
        for i in 0..pairs {
            let (a, b) = (ring[i], ring[n - 1 - i]);
            // Where the two sides meet, as at the end of a leaf, the section
            // lies as the one before it does.
            let section = Section::between(a, b, reach).or_else(|| {
                let last = sections.last()?;
                let k = reach.max(NARROWEST) / last.width().max(1e-9);
                Some(Section {
                    middle: a,
                    half: last.half.map(|v| v * k),
                })
            });
            let Some(section) = section else {
                continue;
            };
            let near = |s: &Section| apart(s.middle, section.middle) < 0.05;
            if !sections.last().is_some_and(near) {
                sections.push(section);
            }
        }
        let last = *sections.last()?;
        let tip = match n % 2 {
            1 => ring[n / 2],
            _ => last.middle,
        };
        let far = apart(last.middle, tip);
        // Which way the limb ends: towards its tip, or on as it came. The
        // drawing's points are rounded, so a tip hardly beyond the last pair
        // says nothing.
        let way = if far > 0.4 {
            [tip[0] - last.middle[0], tip[1] - last.middle[1]]
        } else {
            let before = sections.get(sections.len().checked_sub(2)?)?.middle;
            [last.middle[0] - before[0], last.middle[1] - before[1]]
        };
        let out = (far + reach.max(0.25 * last.width())) / size(way).max(1e-9);
        let end = [last.middle[0] + way[0] * out, last.middle[1] + way[1] * out];
        Some(Self {
            sections,
            end,
            blunt,
        })
    }

    /// The limb along `path`, `radius` wide to each side. Its ends reach
    /// `radius` past the path's. The path is given by points that differ and
    /// turns nowhere by more than a right angle.
    pub fn along(path: &[[f64; 2]], radius: f64) -> Option<Self> {
        let n = path.len();
        if n < 2 || radius <= 0.0 {
            return None;
        }
        let step = |k: usize| {
            let d = [path[k + 1][0] - path[k][0], path[k + 1][1] - path[k][1]];
            let l = size(d).max(1e-9);
            [d[0] / l, d[1] / l]
        };
        let sections = (0..n)
            .map(|k| {
                let (a, b) = (step(k.saturating_sub(1)), step(k.min(n - 2)));
                let d = [a[0] + b[0], a[1] + b[1]];
                // Where the path turns, a section halfway between its two
                // directions is as much wider as keeps both sides `radius`
                // away.
                let l = size(d).max(1e-9);
                let w = radius * 2.0 / l;
                Section {
                    middle: path[k],
                    half: [-d[1] / l * w, d[0] / l * w],
                }
            })
            .collect();
        let d = step(n - 2);
        let end = [
            path[n - 1][0] + d[0] * radius,
            path[n - 1][1] + d[1] * radius,
        ];
        Some(Self {
            sections,
            end,
            blunt: true,
        })
    }

    /// The limb with its root drawn out by `by` into what it grows from.
    pub fn rooted(mut self, by: f64) -> Self {
        if let [first, second, ..] = self.sections[..] {
            let way = [
                first.middle[0] - second.middle[0],
                first.middle[1] - second.middle[1],
            ];
            let l = size(way).max(1e-9);
            self.sections
                .insert(0, first.moved(way.map(|v| v / l * by), 0.8));
        }
        self
    }

    /// The limb with a ball of radius `r` at its end, whose middle is where
    /// the limb's last cross-section is: one solid, without the crease a
    /// ball stuck on it would have.
    pub fn with_ball(mut self, r: f64) -> Self {
        let last = self.sections[self.sections.len() - 1];
        let way = [self.end[0] - last.middle[0], self.end[1] - last.middle[1]];
        let l = size(way).max(1e-9);
        let way = [way[0] / l, way[1] / l];
        let across = [-way[1], way[0]];
        let ball = |s: f64| (r * r - s * s).max(0.0).sqrt();
        self.sections
            .retain(|s| apart(s.middle, last.middle) > 0.75 * r);
        for k in [-0.7, -0.35, 0.0, 0.35, 0.6] {
            let s = k * r;
            let w = ball(s).max(if k < 0.0 { last.width() } else { 0.0 });
            // Which side of the section the drawing calls the left.
            let sign = (last.half[0] * across[0] + last.half[1] * across[1]).signum();
            self.sections.push(Section {
                middle: [last.middle[0] + way[0] * s, last.middle[1] + way[1] * s],
                half: [sign * across[0] * w, sign * across[1] * w],
            });
        }
        self.end = [last.middle[0] + way[0] * r, last.middle[1] + way[1] * r];
        self.blunt = true;
        self
    }

    pub fn widest(&self) -> f64 {
        self.sections.iter().map(Section::width).fold(0.0, f64::max)
    }

    /// The limb with cross-sections added so that no stretch between two is
    /// longer than `longest`.
    pub fn closer(&self, longest: f64) -> Self {
        let mut sections = vec![self.sections[0]];
        for w in self.sections.windows(2) {
            let pieces = (apart(w[0].middle, w[1].middle) / longest).ceil().max(1.0) as usize;
            for k in 1..=pieces {
                let t = k as f64 / pieces as f64;
                let mix = |a: [f64; 2], b: [f64; 2]| [0, 1].map(|i| a[i] + t * (b[i] - a[i]));
                sections.push(Section {
                    middle: mix(w[0].middle, w[1].middle),
                    half: mix(w[0].half, w[1].half),
                });
            }
        }
        Self {
            sections,
            end: self.end,
            blunt: self.blunt,
        }
    }

    /// The limb with only the cross-sections it needs: the fewest between
    /// which its sides run straight within `slack`, but no two farther
    /// apart than the `stretches`th part of its length, so that it bends
    /// smoothly between its bones.
    fn thinned(&self, slack: f64, stretches: usize) -> Self {
        let s = &self.sections;
        let n = s.len();
        let mut along = vec![0.0];
        for w in s.windows(2) {
            along.push(along[along.len() - 1] + apart(w[0].middle, w[1].middle));
        }
        let longest = 1.01 * along[n - 1] / stretches.max(1) as f64;
        let mut keep = vec![false; n];
        (keep[0], keep[n - 1]) = (true, true);
        let mut open = vec![(0, n - 1)];
        while let Some((a, b)) = open.pop() {
            if b - a < 2 {
                continue;
            }
            let stray = |k: usize| {
                let off =
                    |sign: f64| from_segment(s[k].side(sign), s[a].side(sign), s[b].side(sign));
                off(1.0).max(off(-1.0))
            };
            let middle = 0.5 * (along[a] + along[b]);
            let worst = (a + 1..b).max_by(|&i, &j| stray(i).total_cmp(&stray(j)));
            let nearest = (a + 1..b).min_by(|&i, &j| {
                let off = |k: usize| (along[k] - middle).abs();
                off(i).total_cmp(&off(j))
            });
            let split = match worst {
                Some(k) if stray(k) > slack => Some(k),
                _ if along[b] - along[a] > longest => nearest,
                _ => None,
            };
            if let Some(k) = split {
                keep[k] = true;
                open.extend([(a, k), (k, b)]);
            }
        }
        let kept = s.iter().zip(keep).filter(|(_, keep)| *keep);
        Self {
            sections: kept.map(|(s, _)| *s).collect(),
            end: self.end,
            blunt: self.blunt,
        }
    }

    /// The limb with the inside of its sharp bends given way where one
    /// cross-section would cross the one before it: there each side goes on
    /// at least the share `least` of the way the middle does.
    fn unfolded(mut self, least: f64) -> Self {
        for k in 1..self.sections.len() {
            let (a, b) = (self.sections[k - 1], self.sections[k]);
            let way = [b.middle[0] - a.middle[0], b.middle[1] - a.middle[1]];
            let far = way[0] * way[0] + way[1] * way[1];
            let sides = [1.0, -1.0].map(|sign| {
                let (from, to) = (a.side(sign), b.side(sign));
                let on = (to[0] - from[0]) * way[0] + (to[1] - from[1]) * way[1];
                if on >= least * far {
                    return to;
                }
                let more = least - on / far.max(1e-12);
                [to[0] + more * way[0], to[1] + more * way[1]]
            });
            let [l, r] = sides;
            self.sections[k] = Section {
                middle: [0.5 * (l[0] + r[0]), 0.5 * (l[1] + r[1])],
                half: [0.5 * (l[0] - r[0]), 0.5 * (l[1] - r[1])],
            };
        }
        self
    }

    /// How many times as deep as wide the limb is made that is to be `ratio`
    /// times as deep: a little deeper where it would be too thin.
    pub fn thickness(&self, ratio: f64) -> f64 {
        ratio.max((THINNEST / self.widest().max(1e-6)).min(1.0))
    }

    /// How the limb is round when it is made `thickness` times as deep as
    /// wide.
    pub fn round(&self, detail: Detail, thickness: f64) -> Round {
        Round {
            segments: detail.limb(self.widest(), thickness),
            thickness,
        }
    }

    /// The closed solid of the limb, at each cross-section `thickness` times
    /// as deep as it is wide, in at least `stretches` stretches.
    pub fn solid(&self, detail: Detail, thickness: f64, stretches: usize) -> Solid {
        // Many cross-sections round a sharp bend of a wide limb fold into
        // each other. With fewer, that keep farther apart, it is smooth.
        let ways = [(SLACK, 0.15), (4.0 * SLACK, 0.15), (4.0 * SLACK, 0.4)];
        let made = |(slack, least): (f64, f64)| {
            let limb = self.thinned(slack, stretches).unfolded(least);
            self.spanned(&limb, detail, thickness)
        };
        let smooth = |solid: &Solid| check::outward(&solid.mesh).is_ok();
        let found = ways.into_iter().map(made).find(smooth);
        found.unwrap_or_else(|| made(ways[0]))
    }

    /// The solid through the cross-sections of `limb`, which are some of this
    /// limb's.
    fn spanned(&self, limb: &Limb, detail: Detail, thickness: f64) -> Solid {
        let first = limb.sections[0];
        let last = limb.sections[limb.sections.len() - 1];
        // The root is closed by a low dome: it mostly lies inside what the
        // limb grows from.
        let next = limb.sections.get(1).map_or(limb.end, |s| s.middle);
        let back = [first.middle[0] - next[0], first.middle[1] - next[1]];
        let l = size(back).max(1e-9);
        let dome = 0.45 * first.width() / l;
        let back = back.map(|v| v * dome);
        let mut sections = Vec::with_capacity(limb.sections.len() + 4);
        if first.width() > 2.0 {
            sections.push(first.moved(back.map(|v| 0.7 * v), 0.71));
        }
        sections.extend_from_slice(&limb.sections);
        let out = [limb.end[0] - last.middle[0], limb.end[1] - last.middle[1]];
        // A point gets no shoulders unless it is one only by its ink.
        let steps = match last.width() {
            w if w <= 1.2 => 2,
            _ if limb.blunt => END_STEPS,
            _ => 1,
        };
        for k in 1..steps {
            let (s, c) = quarter(k, steps);
            sections.push(last.moved(out.map(|v| v * s), c));
        }
        let round = self.round(detail, thickness);
        let ring = |section: &Section| round.about(section, 0.0);
        let all: Vec<_> = sections.iter().map(ring).collect();
        rings(
            [first.middle[0] + back[0], first.middle[1] + back[1], 0.0],
            &all,
            [limb.end[0], limb.end[1], 0.0],
        )
    }
}

/// How a limb is round: how many points there are round each of its
/// cross-sections, and how many times as deep as wide it is.
#[derive(Clone, Copy, Debug)]
pub struct Round {
    pub segments: usize,
    pub thickness: f64,
}

impl Round {
    /// The points round `section`, `out` farther out than the limb's own.
    fn about(&self, section: &Section, out: f64) -> Vec<[f64; 3]> {
        let w = section.width().max(1e-6);
        let wide = ((w + out) / w).max(0.3);
        let deep = (w * self.thickness + out).max(0.3 * w * self.thickness);
        (0..self.segments)
            .map(|k| {
                // Points whose surface turns by equal steps, so that a flat
                // limb has most of them at its edges.
                let a = std::f64::consts::TAU * k as f64 / self.segments as f64;
                let (s, c) = (math::sin(a), math::cos(a));
                let t = self.thickness;
                let l = (c * c + t * t * s * s).sqrt();
                let across = wide * c / l;
                [
                    section.middle[0] + across * section.half[0],
                    section.middle[1] + across * section.half[1],
                    deep * t * s / l,
                ]
            })
            .collect()
    }
}

/// A patch that lies on something round, about z = 0: `depths[0]` out of it
/// and `depths[1]` into it, with points no farther apart than about `step` in
/// every direction, so that it can follow what it lies on.
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    pub depths: [f64; 2],
    pub step: f64,
}

impl Patch {
    /// How far out of the middle plane the patch lies at the share `u` of the
    /// way from its middle to its rim, in front and behind.
    fn at(&self, u: f64) -> [f64; 2] {
        let round = (1.0 - u * u).max(0.0).sqrt();
        self.depths.map(|d| d * round)
    }

    /// The patch of a limb's shape.
    pub fn limb(&self, limb: &Limb) -> Solid {
        let limb = limb.closer(self.step);
        let across = (2.0 * limb.widest() / self.step).ceil().clamp(2.0, 12.0) as usize;
        let ring = |section: &Section| -> Vec<[f64; 3]> {
            let point = |k: usize, side: usize| {
                let u = 2.0 * k as f64 / across as f64 - 1.0;
                let z = self.at(u)[side] * if side == 0 { 1.0 } else { -1.0 };
                [
                    section.middle[0] + u * section.half[0],
                    section.middle[1] + u * section.half[1],
                    z,
                ]
            };
            let front = (0..across).map(|k| point(k, 0));
            let back = (1..=across).rev().map(|k| point(k, 1));
            front.chain(back).collect()
        };
        // The very end is a point. The root is rounded off: a straight edge
        // would have a fold where it crosses something round.
        let first = limb.sections[0];
        let next = limb.sections.get(1).map_or(limb.end, |s| s.middle);
        let way = [first.middle[0] - next[0], first.middle[1] - next[1]];
        let l = size(way).max(1e-9);
        let out = way.map(|v| v / l * (0.35 * first.width()).clamp(0.4, 2.0));
        let mut sections = vec![first.moved(out.map(|v| 0.65 * v), 0.6)];
        sections.extend_from_slice(&limb.sections);
        let root = [0, 1].map(|k| first.middle[k] + out[k]);
        rings(
            [root[0], root[1], 0.0],
            &sections.iter().map(ring).collect::<Vec<_>>(),
            [limb.end[0], limb.end[1], 0.0],
        )
    }

    /// The patch of an outline that can be seen from one place inside it, its
    /// corners rounded off if `smoothed`, grown by `reach`. `None` for an
    /// outline no one place sees all of.
    pub fn outline(&self, ring: &[[f64; 2]], smoothed: bool, reach: f64) -> Option<Solid> {
        let ring = turned(ring);
        let c = seat(&ring)?;
        let ring = wider(&ring, c, reach);
        let r = ring.iter().map(|p| apart(*p, c)).fold(0.0, f64::max);
        let round = (std::f64::consts::TAU * r / self.step)
            .ceil()
            .clamp(8.0, 28.0) as usize;
        let ring = if smoothed {
            smooth(&ring, round)
        } else {
            split(&ring, self.step)
        };
        let steps = (r / self.step).ceil().clamp(1.0, 6.0) as usize;
        let at = |u: f64, side: usize| -> Vec<[f64; 3]> {
            let z = self.at(u)[side] * if side == 0 { 1.0 } else { -1.0 };
            let to = |p: &[f64; 2]| [c[0] + u * (p[0] - c[0]), c[1] + u * (p[1] - c[1]), z];
            ring.iter().map(to).collect()
        };
        let share = |k: usize| k as f64 / steps as f64;
        let mut all: Vec<_> = (1..=steps).map(|k| at(share(k), 0)).collect();
        all.extend((1..steps).rev().map(|k| at(share(k), 1)));
        Some(rings(
            [c[0], c[1], self.depths[0]],
            &all,
            [c[0], c[1], -self.depths[1]],
        ))
    }

    /// A round patch of radius `r` about `c`.
    pub fn disc(&self, c: [f64; 2], r: f64) -> Option<Solid> {
        let ring: Vec<[f64; 2]> = (0..12)
            .map(|k| {
                let a = std::f64::consts::TAU * f64::from(k) / 12.0;
                [c[0] + r * math::cos(a), c[1] + r * math::sin(a)]
            })
            .collect();
        (r > 0.0).then(|| self.outline(&ring, true, 0.0))?
    }
}

/// The solids of a line `radius` thick to each side along `path`, in one: a
/// line that turns back on itself, as a vein does at a leaf's rib, is made of
/// a stretch before and one after. `depth` is its depth over its width, and
/// no stretch between two of its points is longer than `longest`.
pub fn wire(
    detail: Detail,
    path: &[[f64; 2]],
    radius: f64,
    depth: f64,
    longest: f64,
    stretches: usize,
) -> Option<Solid> {
    /// The cosine of the sharpest turn a line goes round without a break.
    const SHARP: f64 = 0.4;
    let mut lines: Vec<Vec<[f64; 2]>> = vec![Vec::new()];
    for p in path {
        let line = lines.last_mut().expect("one line at least");
        if let [.., a, b] = line[..] {
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - b[0], p[1] - b[1]]);
            let turn = (u[0] * v[0] + u[1] * v[1]) / (size(u) * size(v)).max(1e-9);
            if size(v) > 1e-3 && turn < SHARP {
                lines.push(vec![b, *p]);
                continue;
            }
        }
        if line.last().is_none_or(|q| apart(*q, *p) > 1e-3) {
            line.push(*p);
        }
    }
    let solids = lines
        .iter()
        .filter_map(|line| Limb::along(line, radius))
        .map(|limb| limb.closer(longest).solid(detail, depth, stretches));
    joined(solids.collect())
}

fn size(v: [f64; 2]) -> f64 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

/// How far `p` lies from the segment from `a` to `b`.
fn from_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let l = d[0] * d[0] + d[1] * d[1];
    let t = if l > 0.0 {
        ((q[0] * d[0] + q[1] * d[1]) / l).clamp(0.0, 1.0)
    } else {
        0.0
    };
    size([q[0] - t * d[0], q[1] - t * d[1]])
}

/// The sine and cosine of `k` of `of` equal steps of a quarter turn.
fn quarter(k: u32, of: u32) -> (f64, f64) {
    let a = std::f64::consts::FRAC_PI_2 * f64::from(k) / f64::from(of);
    (math::sin(a), math::cos(a))
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1]];
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

/// A solid of rings of points between two poles, each ring joined to the
/// next. The rings have equally many points, in the same order.
fn rings(first: [f64; 3], rings: &[Vec<[f64; 3]>], last: [f64; 3]) -> Solid {
    let n = rings[0].len() as u32;
    let mut positions = vec![first];
    for ring in rings {
        positions.extend_from_slice(ring);
    }
    let pole = positions.len() as u32;
    positions.push(last);
    let mut triangles = Vec::new();
    let at = |r: usize, k: u32| 1 + r as u32 * n + k % n;
    for k in 0..n {
        triangles.push([0, at(0, k), at(0, k + 1)]);
        for r in 1..rings.len() {
            let (a, b) = (at(r - 1, k), at(r - 1, k + 1));
            let (c, d) = (at(r, k), at(r, k + 1));
            triangles.push([a, c, d]);
            triangles.push([a, d, b]);
        }
        triangles.push([at(rings.len() - 1, k + 1), at(rings.len() - 1, k), pole]);
    }
    let count = positions.len();
    let mut mesh = Mesh {
        projection: vec![[0.0; 2]; count],
        normals: vec![[0.0; 3]; count],
        positions,
        textured_front: vec![false; triangles.len()],
        triangles,
        pixel_finish: None,
        knit: None,
    };
    if check::signed_volume(&mesh) < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
    settle(&mut mesh);
    Solid {
        mesh,
        rough: vec![false; count],
    }
}

/// A band on a limb that is `round`, between the cross-sections `from` and
/// `to`, standing `out` out of it on every side. It has its corners where the
/// limb has them: with fewer it would sink into the limb between them.
pub fn band(round: Round, from: Section, to: Section, out: f64) -> Option<Solid> {
    /// How deep into the limb the ends of the band reach.
    const IN: f64 = 0.6;
    let widest = from.width().max(to.width());
    if widest < 1e-3 || apart(from.middle, to.middle) < 1e-3 {
        return None;
    }
    let ring = |section: Section, by: f64| round.about(&section, by);
    Some(rings(
        [from.middle[0], from.middle[1], 0.0],
        &[
            ring(from, -IN),
            ring(from, out),
            ring(to, out),
            ring(to, -IN),
        ],
        [to.middle[0], to.middle[1], 0.0],
    ))
}

/// Works out what follows from the positions of a mesh without creases: its
/// normals, each the mean of the faces round it by their area, its
/// projection coordinates and which of its triangles face the front.
pub fn settle(mesh: &mut Mesh) {
    let mut sums = vec![[0.0; 3]; mesh.positions.len()];
    for (t, front) in mesh.triangles.iter().zip(&mut mesh.textured_front) {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let f = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        *front = f[2] > 0.0;
        for i in t {
            for (s, f) in sums[*i as usize].iter_mut().zip(f) {
                *s += f;
            }
        }
    }
    for (n, s) in mesh.normals.iter_mut().zip(sums) {
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        *n = if l > 0.0 {
            s.map(|v| v / l + 0.0)
        } else {
            [0.0, 0.0, 1.0]
        };
    }
    for (q, p) in mesh.projection.iter_mut().zip(&mut mesh.positions) {
        *p = p.map(|v| v + 0.0);
        *q = [p[0], p[1]];
    }
}

/// `ring` turning the way every outline here must: its signed area in the
/// drawing's plane positive.
fn turned(ring: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = ring.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum();
    let mut out = ring.to_vec();
    if twice < 0.0 {
        out.reverse();
    }
    out
}

/// A closed curve through the points of `ring`, traced with about `count`
/// points at equal steps along it.
fn smooth(ring: &[[f64; 2]], count: usize) -> Vec<[f64; 2]> {
    /// Points each stretch between two of the ring's is first traced with.
    const FINE: usize = 6;
    let n = ring.len();
    let mut curve = Vec::with_capacity(n * FINE);
    for i in 0..n {
        let p = [n - 1, 0, 1, 2].map(|k| ring[(i + k) % n]);
        for k in 0..FINE {
            let t = k as f64 / FINE as f64;
            // The curve through the four points that leaves each inner one
            // along the line between its neighbours.
            let w = [
                -0.5 * t + t * t - 0.5 * t * t * t,
                1.0 - 2.5 * t * t + 1.5 * t * t * t,
                0.5 * t + 2.0 * t * t - 1.5 * t * t * t,
                -0.5 * t * t + 0.5 * t * t * t,
            ];
            curve.push([0, 1].map(|x| (0..4).map(|j| w[j] * p[j][x]).sum()));
        }
    }
    evenly(&curve, count)
}

/// `count` points at equal steps along the closed line `ring`.
fn evenly(ring: &[[f64; 2]], count: usize) -> Vec<[f64; 2]> {
    let n = ring.len();
    let mut along = vec![0.0];
    for i in 0..n {
        along.push(along[i] + apart(ring[i], ring[(i + 1) % n]));
    }
    let mut out = Vec::with_capacity(count);
    let mut i = 0;
    for k in 0..count {
        let s = along[n] * k as f64 / count as f64;
        while i + 1 < n && along[i + 1] <= s {
            i += 1;
        }
        let t = (s - along[i]) / (along[i + 1] - along[i]).max(1e-12);
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
    }
    out
}

/// `ring` with points added so that no stretch is longer than `longest`; its
/// corners stay.
fn split(ring: &[[f64; 2]], longest: f64) -> Vec<[f64; 2]> {
    let n = ring.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let pieces = (apart(a, b) / longest).ceil().max(1.0) as usize;
        for k in 0..pieces {
            let t = k as f64 / pieces as f64;
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
    }
    out
}

/// `ring` grown by `by` on every side about its middle `c`.
fn wider(ring: &[[f64; 2]], c: [f64; 2], by: f64) -> Vec<[f64; 2]> {
    ring.iter()
        .map(|p| {
            let l = apart(*p, c).max(1e-9);
            [p[0] + (p[0] - c[0]) / l * by, p[1] + (p[1] - c[1]) / l * by]
        })
        .collect()
}

/// How far the point `c` lies inside every side of `ring`, seen as lines
/// without ends: positive where all of the ring can be seen from it.
fn sight(ring: &[[f64; 2]], c: [f64; 2]) -> f64 {
    let n = ring.len();
    let mut least = f64::INFINITY;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let l = apart(a, b);
        if l < 1e-6 {
            continue;
        }
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        least = least.min(cross / l);
    }
    least
}

/// The middle a solid is spanned from: the ring's own if all of the ring can
/// be seen from it, else the place from which it can be seen best. `None`
/// for an outline no one place sees all of.
fn seat(ring: &[[f64; 2]]) -> Option<[f64; 2]> {
    let n = ring.len() as f64;
    let middle = ring
        .iter()
        .fold([0.0; 2], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    let size = ring.iter().map(|p| apart(*p, middle)).fold(0.0, f64::max);
    if size <= 0.0 {
        return None;
    }
    let mut best = (sight(ring, middle), middle);
    if best.0 > 0.12 * size {
        return Some(middle);
    }
    // Step towards better sight, and less far each time none is better.
    let mut step = 0.5 * size;
    while step > 0.004 * size {
        let around = (0..8).map(|k| {
            let a = std::f64::consts::FRAC_PI_4 * f64::from(k);
            let p = [
                best.1[0] + step * math::cos(a),
                best.1[1] + step * math::sin(a),
            ];
            (sight(ring, p), p)
        });
        match around.max_by(|a, b| a.0.total_cmp(&b.0)) {
            Some(found) if found.0 > best.0 => best = found,
            _ => step *= 0.5,
        }
    }
    (best.0 > 1e-3 * size).then_some(best.1)
}

/// How many rings lie between the middle of a solid spanned from its middle
/// and its rim, on each side.
fn span_rings(segments: u32) -> u32 {
    ((segments + 2) / 5).clamp(2, 6)
}

/// A solid with the outline `ring`, round front and back: across it, it is
/// an ellipse `depths[0]` deep in front and `depths[1]` behind.
fn spanned(ring: &[[f64; 2]], c: [f64; 2], depths: [f64; 2], steps: u32) -> Solid {
    let at = |s: f64, z: f64| -> Vec<[f64; 3]> {
        ring.iter()
            .map(|p| [c[0] + s * (p[0] - c[0]), c[1] + s * (p[1] - c[1]), z])
            .collect()
    };
    let mut all = Vec::new();
    for k in 1..=steps {
        let (s, z) = quarter(k, steps);
        all.push(at(s, if k == steps { 0.0 } else { depths[0] * z }));
    }
    for k in (1..steps).rev() {
        let (s, z) = quarter(k, steps);
        all.push(at(s, -depths[1] * z));
    }
    rings([c[0], c[1], depths[0]], &all, [c[0], c[1], -depths[1]])
}

/// The solid of the outline `ring`, `depths[0]` deep in front and
/// `depths[1]` behind, in `steps` rings to each side. `None` for an outline
/// no one place sees all of.
pub fn spanned_from(ring: &[[f64; 2]], depths: [f64; 2], steps: u32) -> Option<Solid> {
    let ring = turned(ring);
    let c = seat(&ring)?;
    Some(spanned(&ring, c, depths, steps))
}

/// The radius of the largest disc about `c` inside `ring`.
fn clear(ring: &[[f64; 2]], c: [f64; 2]) -> f64 {
    Region::new(&[ring.to_vec()]).map_or(0.0, |r| r.distance_to_outline(c))
}

/// The solid of an outline that runs round a middle, grown by `reach` on
/// every side: an ellipsoid of the outline's own shape, `ratio` times as deep
/// as the largest disc inside it is wide. `None` for an
/// outline without area.
fn egg(detail: Detail, ring: &[[f64; 2]], reach: f64, ratio: f64) -> Option<Solid> {
    let ring = turned(ring);
    let c = seat(&ring)?;
    let ring = wider(&ring, c, reach);
    let r = ring.iter().map(|p| apart(*p, c)).fold(0.0, f64::max);
    // A fluffy ball, which is drawn with five points a bump, keeps its bumps:
    // it takes four points for each.
    let bumps = ring.len() / 5;
    let segments = detail.round(r);
    let count = if ring.len() >= 30 {
        4 * bumps
    } else {
        segments as usize
    };
    let depths = [(ratio * clear(&ring, c)).max(THINNEST); 2];
    Some(spanned(
        &smooth(&ring, count),
        c,
        depths,
        span_rings(segments),
    ))
}

/// The solid of an outline with corners, such as a membrane between rays or
/// an arrow's head, grown by `reach`: thickest at the place its sides are
/// seen from and thin at its rim. `None` for an outline no one place sees
/// all of.
fn sheet(detail: Detail, ring: &[[f64; 2]], reach: f64, ratio: f64) -> Option<Solid> {
    let ring = turned(ring);
    let c = seat(&ring)?;
    let ring = wider(&ring, c, reach);
    let r = ring.iter().map(|p| apart(*p, c)).fold(0.0, f64::max);
    let depths = [(ratio * clear(&ring, c).max(0.35 * r)).max(THINNEST); 2];
    Some(spanned(&split(&ring, detail.stretch(8.0)), c, depths, 3))
}

/// A ball of radius `r` about `c`, `ratio` times as deep as it is wide.
pub fn ball(detail: Detail, c: [f64; 2], r: f64, ratio: f64) -> Option<Solid> {
    if r <= 0.0 {
        return None;
    }
    let segments = detail.round(r);
    let ring: Vec<[f64; 2]> = (0..segments)
        .map(|k| {
            let a = std::f64::consts::TAU * f64::from(k) / f64::from(segments);
            [c[0] + r * math::cos(a), c[1] + r * math::sin(a)]
        })
        .collect();
    Some(spanned(
        &ring,
        c,
        [(ratio * r).max(THINNEST); 2],
        span_rings(segments),
    ))
}

/// The fewest stretches a limb has down its length, so that it bends smoothly
/// between its bones.
pub const STRETCHES: usize = 5;

/// The solid of the filled polygon `ring`, which runs as `run` says, grown
/// by `reach`. `None` where its outline has no area or crosses itself so
/// that none of these ways can make it.
pub fn filled(
    detail: Detail,
    ring: &[[f64; 2]],
    run: Run,
    reach: f64,
    ratio: f64,
) -> Option<Solid> {
    match run {
        Run::Limb { blunt } => {
            let limb = Limb::of(ring, blunt, reach)?;
            Some(limb.solid(detail, limb.thickness(ratio), STRETCHES))
        }
        Run::Round => egg(detail, ring, reach, ratio),
        Run::Free => sheet(detail, ring, reach, ratio),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(solid: &Solid) {
        check::watertight(&solid.mesh).expect("closed");
        check::outward(&solid.mesh).expect("outward");
    }

    /// An egg keeps the outline it was drawn with, and is as deep as asked.
    #[test]
    fn an_egg_has_its_outline() {
        let ring: Vec<[f64; 2]> = (0..24)
            .map(|k| {
                let a = std::f64::consts::TAU * f64::from(k) / 24.0;
                [50.0 + 14.0 * math::cos(a), 60.0 + 9.0 * math::sin(a)]
            })
            .collect();
        let solid = egg(Detail::FULL, &ring, 1.0, 0.8).expect("an egg");
        sound(&solid);
        let span = |k: usize| {
            solid
                .mesh
                .positions
                .iter()
                .map(|p| p[k])
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
                    [lo.min(v), hi.max(v)]
                })
        };
        let near = |[lo, hi]: [f64; 2], c: f64, r: f64| {
            assert!(
                (lo - (c - r)).abs() < 0.1 && (hi - (c + r)).abs() < 0.1,
                "{lo} {hi}"
            );
        };
        near(span(0), 50.0, 15.0);
        near(span(1), 60.0, 10.0);
        near(span(2), 0.0, 8.0);
    }

    /// A limb's outline gives its cross-sections and its very end.
    #[test]
    fn a_limb_is_spanned_between_its_sides() {
        let ring = [
            [10.0, 10.0],
            [14.0, 40.0],
            [18.0, 70.0],
            [20.0, 90.0],
            [22.0, 70.0],
            [26.0, 40.0],
            [30.0, 10.0],
        ];
        let limb = Limb::of(&ring, false, 1.0).expect("a limb");
        assert_eq!(limb.sections[0].middle, [20.0, 10.0]);
        let widths: Vec<f64> = limb.sections.iter().map(Section::width).collect();
        assert_eq!(widths, [11.0, 7.0, 3.0]);
        assert_eq!(limb.end, [20.0, 91.0]);
        sound(&limb.solid(Detail::FULL, 0.5, 6));
        sound(&limb.with_ball(5.0).solid(Detail::FULL, 0.5, 6));
    }

    /// A line that turns back on itself is all there, corner included.
    #[test]
    fn a_line_goes_round_a_sharp_corner() {
        let path = [[0.0, 0.0], [20.0, 0.0], [2.0, 10.0]];
        let solid = wire(Detail::FULL, &path, 0.6, 1.0, 4.0, 2).expect("a line");
        sound(&solid);
        let far = solid.mesh.positions.iter().map(|p| p[0]);
        assert!(far.fold(0.0, f64::max) > 20.4);
    }

    /// A fan between rays is spanned from a place that sees all of it.
    #[test]
    fn a_membrane_is_closed() {
        let ring = [
            [97.0, 100.0],
            [70.0, 60.0],
            [90.0, 70.0],
            [100.0, 40.0],
            [110.0, 70.0],
            [130.0, 60.0],
            [103.0, 100.0],
        ];
        let solid = sheet(Detail::FULL, &ring, 0.8, 0.3).expect("a sheet");
        sound(&solid);
        let top = solid.mesh.positions.iter().map(|p| p[1]);
        assert!((top.fold(f64::INFINITY, f64::min) - 39.2).abs() < 0.1);
    }
}
