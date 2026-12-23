//! Lopsided critters. A body may lean to one side, swell on one side, or
//! rise higher on one side over the top, and some have a second, weaker one
//! of these as well. One number in the genome says how strongly
//! ([`strength`]): small differences are common and a crooked creature is
//! rare. In a sprite the least difference is one cell in one row, so a
//! strength too small for that draws an even body.
//!
//! A creature is built even first, every part in place. Its form is then one
//! bend of the whole canvas, a map from each cell to the cell it shows, which
//! every part goes through: what touches the body still touches it. The face
//! is not bent: it moves sideways in whole pieces, the eyes as one and the
//! nose and mouth as one, and the rows each piece covers all move by the same
//! amount, so that the eyes stay level and nothing in the face is torn.

use avatar_svg::wild::lopsided::strength;

use super::genes::Region;
use crate::compose::NB8;
use crate::face::Face;
use crate::grid::{inside, rndi, Mask, AX, CH, CW};
use crate::sprite::{Layout, Part};

/// The three ways a creature is lopsided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormKind {
    /// The body leans to one side, more the higher up.
    Lean,
    /// One side swells over several rows.
    Bulge,
    /// One side of the top stands higher than the other.
    Rise,
}

/// The most a form dares, as a share of the body's half-width: about three
/// cells.
const MOST: f64 = 0.36;

/// One form of a lopsided creature.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Form {
    pub(crate) kind: FormKind,
    /// The side it bends towards: -1 left, 1 right.
    side: i32,
    /// How far, in cells.
    amount: f64,
    /// How high up the body a bulge sits, from 0 to 1.
    at: f64,
}

impl Form {
    /// How far the form bends the body, in cells.
    pub(crate) fn amount(&self) -> f64 {
        self.amount
    }
}

/// What makes a creature lopsided.
#[derive(Clone, Debug)]
pub(crate) struct Lopsided {
    pub(crate) forms: Vec<Form>,
}

impl Lopsided {
    /// The forms of the creature whose version 3 body and face are `l` and
    /// `face`, or `None` for one that is its own mirror image.
    pub(crate) fn read(genes: &Region, l: &Layout, face: &Face) -> Option<Lopsided> {
        let wide = l.torso.as_ref().map_or(0, |t| t.a).max(l.head.a);
        let most = strength(genes.byte(0), genes.byte(3)) * MOST * f64::from(wide);
        if most == 0.0 {
            return None;
        }
        // Eyes that stand on the top of a head would stand at two heights
        // on one that rises.
        let kinds: &[FormKind] = if face.bumps.is_some() {
            &[FormKind::Lean, FormKind::Bulge]
        } else {
            &[FormKind::Lean, FormKind::Bulge, FormKind::Rise]
        };
        let side = |i: usize| if genes.byte(i) >= 128 { 1 } else { -1 };
        let unit = |i: usize| f64::from(genes.byte(i)) / 255.0;
        let main = kinds[usize::from(genes.byte(1)) * kinds.len() / 256];
        let mut forms = vec![Form {
            kind: main,
            side: side(2),
            amount: most,
            at: unit(4),
        }];
        // Two in five also have a second, weaker form of another kind.
        if genes.byte(5) < 102 {
            let others: Vec<FormKind> = kinds.iter().copied().filter(|&k| k != main).collect();
            forms.push(Form {
                kind: others[usize::from(genes.byte(6)) * others.len() / 256],
                side: side(7),
                amount: most * (0.2 + 0.4 * unit(8)),
                at: unit(9),
            });
        }
        Some(Lopsided { forms })
    }

    /// The bend of a creature whose lobes are `l` and whose face is `face`,
    /// the face moved by `glance` and the head by `tilt` columns, with
    /// `less` cells taken off every form for want of room in the frame.
    /// `None` where no cell moves.
    pub(crate) fn bend(
        &self,
        l: &Layout,
        face: &Face,
        glance: (i32, i32),
        tilt: i32,
        less: i32,
    ) -> Option<Bend> {
        let place = Place::of(l, face, glance.1);
        let mut lean = (1, vec![0; CH as usize]);
        let mut bulge = (1, vec![0; CH as usize]);
        let mut rise = (1, vec![0; CW as usize]);
        for f in &self.forms {
            let amount = f.amount - f64::from(less);
            if amount < 0.5 {
                continue;
            }
            match f.kind {
                FormKind::Lean => lean = (f.side, place.lean(amount)),
                FormKind::Bulge => bulge = (f.side, place.bulge(amount, f.at)),
                FormKind::Rise => rise = (f.side, place.rise(amount)),
            }
        }
        let moved = |m: &(i32, Vec<i32>)| m.1.iter().any(|&k| k != 0);
        if ![&lean, &bulge, &rise].into_iter().any(moved) {
            return None;
        }
        // The face's share of a swelling: half of it, so that the face stays
        // in the middle of the body.
        let face_at = |y: i32| {
            let y = y as usize;
            lean.0 * lean.1[y] + bulge.0 * (bulge.1[y] / 2)
        };
        let reach = place.reach;
        let axis = AX + tilt;
        let mut src = vec![-1; (CW * CH) as usize];
        for y in 0..CH {
            let row = y as usize;
            let b = bulge.1[row];
            let half = b / 2;
            let wide = l.widest_at(y);
            // Where the face's columns end and the side begins, a column or
            // more inside the outline.
            let near = reach.min(wide - 2).max(0);
            for x in 0..CW {
                let x1 = x - lean.0 * lean.1[row];
                let out = outward(x1, axis, bulge.0);
                let from = if b == 0 {
                    out
                } else if out >= near + b {
                    out - b
                } else if out >= near + half {
                    near
                } else if out >= half - reach {
                    out - half
                } else {
                    out.min(-reach)
                };
                let x2 = x1 + bulge.0 * (from - out);
                let up = outward(x2, axis, rise.0);
                let k = rise.1[up.clamp(0, CW - 1) as usize];
                // Beside the face the whole flank down to the eyes' lowest row
                // rises: on a round head the outer columns begin below the
                // brows.
                let last = if up > reach {
                    place.eyes.1.max(place.brow)
                } else {
                    place.brow
                };
                let y2 = if y > last { y } else { (y + k).min(last) };
                if inside(x2, y2) {
                    src[(y * CW + x) as usize] = y2 * CW + x2;
                }
            }
        }
        Some(Bend {
            src,
            eyes: face_at(place.eyes.0),
            mouth: face_at(place.mouth.0),
        })
    }
}

/// How many columns `x` lies out from the axis towards `side`: 0 for the
/// first column on that side, negative on the other.
fn outward(x: i32, axis: i32, side: i32) -> i32 {
    if side > 0 {
        x - axis
    } else {
        axis - 1 - x
    }
}

/// The rows of a creature that a bend goes by.
struct Place {
    /// The highest row of the head and the lowest of the body.
    top: i32,
    base: i32,
    /// The rows the eyes cover, and those the nose and mouth cover.
    eyes: (i32, i32),
    mouth: (i32, i32),
    /// The last row that may rise: over the brows.
    brow: i32,
    /// Half the width of the face, with a column to spare.
    reach: i32,
    /// The head's greatest half-width.
    wide: i32,
    /// Whether the eyes stand on top of the head, one over each side of it.
    mounted: bool,
}

impl Place {
    fn of(l: &Layout, face: &Face, down: i32) -> Place {
        let first = face.eyes.iter().map(|e| e.y).min().unwrap_or(l.head.top);
        let last = face.eyes.iter().map(|e| e.y + e.h - 1).max();
        let mut eyes = (first + down, last.unwrap_or(first) + down);
        if let Some(b) = face.bumps {
            eyes = (b.top, b.top + b.d - 1);
        }
        let m = face.mouth;
        let mouth = (m.y - i32::from(face.nose) + down, m.y + 2 + down);
        let sides = face.eyes.iter().map(|e| (e.x + e.w - AX).max(AX - e.x));
        let reach = if face.bumps.is_some() {
            0
        } else {
            sides.max().unwrap_or(0)
        };
        Place {
            top: l.head.top,
            base: l.trunk_bottom(),
            eyes,
            mouth: (mouth.0.max(eyes.1 + 1), mouth.1),
            brow: (first + down - 2).max(l.head.top + 1),
            reach: reach.max(m.w / 2) + 1,
            wide: l.head.rows.iter().copied().max().unwrap_or(1),
            mounted: face.bumps.is_some(),
        }
    }

    /// How far up the body row `y` lies: 0 at the base, 1 at the crown.
    fn share(&self, y: i32) -> f64 {
        f64::from(self.base - y) / f64::from((self.base - self.top).max(1))
    }

    /// Whole cells for each row, near what `ask` gives, the same over all
    /// rows of the eyes and of the mouth, and a cell's difference at most
    /// between two rows.
    fn rows(&self, ask: impl Fn(i32) -> f64) -> Vec<i32> {
        let whole = |v: f64| rndi(v);
        let mid = |(a, b): (i32, i32)| (a + b) >> 1;
        let eyes = whole(ask(mid(self.eyes)));
        let gap = self.mouth.0 - self.eyes.1;
        let mouth = whole(ask(mid(self.mouth))).clamp(eyes - gap, eyes + gap);
        let off = |y: i32, (a, b): (i32, i32)| (a - y).max(y - b).max(0);
        let mut out: Vec<i32> = (0..CH)
            .map(|y| {
                let (e, m) = (off(y, self.eyes), off(y, self.mouth));
                let least = (eyes - e).max(mouth - m);
                let most = (eyes + e).min(mouth + m);
                whole(ask(y)).max(least).min(most)
            })
            .collect();
        even_steps(&mut out);
        out
    }

    /// The lean of every row, `amount` cells at the crown. It grows with the
    /// height, slowly at first: a body slanted evenly from its feet up looks
    /// as if it falls. What stands on the head leans on with it.
    fn lean(&self, amount: f64) -> Vec<i32> {
        self.rows(|y| {
            let t = self.share(y);
            amount
                * if t <= 0.0 {
                    0.0
                } else if t <= 1.0 {
                    t * (0.35 + 0.65 * t)
                } else {
                    1.0 + (t - 1.0).min(0.3)
                }
        })
    }

    /// The swelling of every row, `amount` cells at its height `at`.
    fn bulge(&self, amount: f64, at: f64) -> Vec<i32> {
        // Under eyes that stand on the head, it keeps to the lower body.
        let high = if self.mounted { 0.3 } else { 0.6 };
        let middle = 0.18 + high * at;
        self.rows(|y| {
            // A swelling that reached one of two eyes on top of the head
            // would take it away from the other.
            if self.mounted && y <= self.eyes.1 {
                return 0.0;
            }
            let u = (self.share(y) - middle) / 0.42;
            let left = (1.0 - u * u).max(0.0);
            amount * left * (2.0 - left)
        })
    }

    /// How far each column rises, counted out from the axis on the side that
    /// rises: all of it over the outer half.
    fn rise(&self, amount: f64) -> Vec<i32> {
        let mut out: Vec<i32> = (0..CW)
            .map(|x| {
                let u = (f64::from(x) + 0.5) / f64::from(self.wide);
                rndi(amount * (u / 0.6).min(1.0))
            })
            .collect();
        even_steps(&mut out);
        out
    }
}

/// Lowers what stands more than a cell above its neighbour.
fn even_steps(list: &mut [i32]) {
    for i in 1..list.len() {
        list[i] = list[i].min(list[i - 1] + 1);
    }
    for i in (0..list.len() - 1).rev() {
        list[i] = list[i].min(list[i + 1] + 1);
    }
}

/// A bend of the working canvas.
#[derive(Clone, Debug)]
pub(crate) struct Bend {
    /// For each cell, the flat index of the cell it shows, -1 for none.
    src: Vec<i32>,
    /// How many columns the eyes and the brows move.
    pub(crate) eyes: i32,
    /// How many columns the nose and the mouth move.
    pub(crate) mouth: i32,
}

impl Bend {
    /// Bends every part, with the cells that take other colours. `body` says
    /// which parts are the lobes of the body.
    pub(crate) fn parts(&self, parts: &mut [Part], body: &[usize]) {
        // Where each cell goes: the first of the cells that show it.
        let mut to = vec![-1; self.src.len()];
        for (c, &s) in self.src.iter().enumerate() {
            if s >= 0 && to[s as usize] < 0 {
                to[s as usize] = c as i32;
            }
        }
        let was: Vec<Mask> = parts.iter().map(|p| p.mask.clone()).collect();
        let mut all = Mask::new();
        let mut now = Mask::new();
        for (p, was) in parts.iter_mut().zip(&was) {
            self.part(p);
            all.union(was);
            now.union(&p.mask);
        }
        // Two cells of a limb that touched may come apart by a cell where the
        // bend moves one further than the other. The cell between them joins
        // them again.
        for (i, p) in parts.iter_mut().enumerate() {
            if body.contains(&i) {
                continue;
            }
            for s in was[i].cells() {
                for (dx, dy) in NB8 {
                    let n = s + dy * CW + dx;
                    if !all.at(n) || to[s as usize] < 0 || to[n as usize] < 0 {
                        continue;
                    }
                    let (a, b) = (to[s as usize], to[n as usize]);
                    let (ax, ay, bx, by) = (a % CW, a / CW, b % CW, b / CW);
                    if (ax - bx).abs().max((ay - by).abs()) != 2 {
                        continue;
                    }
                    let near = |(x, y): (i32, i32), (u, v): (i32, i32)| {
                        (x - u).abs().max((y - v).abs()) <= 1
                    };
                    let joined = (-1..=1).any(|v| {
                        (-1..=1).any(|u| {
                            let c = (ax + u, ay + v);
                            near(c, (bx, by)) && now.has(c.0, c.1)
                        })
                    });
                    if !joined {
                        let c = ((ax + bx) >> 1, (ay + by) >> 1);
                        p.mask.put(c.0, c.1);
                        now.put(c.0, c.1);
                    }
                }
            }
        }
    }

    fn part(&self, p: &mut Part) {
        let was = std::mem::replace(&mut p.mask, Mask::new());
        for (c, &s) in self.src.iter().enumerate() {
            if was.at(s) {
                p.mask.set_at(c as i32);
            }
        }
        let cells = || self.src.iter().enumerate().filter(|(_, &s)| s >= 0);
        if let Some(over) = &p.over {
            p.over = Some(
                cells()
                    .filter_map(|(c, s)| over.get(s).map(|&r| (c as i32, r)))
                    .collect(),
            );
        }
        for set in [&mut p.coat, &mut p.lift].into_iter().flatten() {
            *set = cells()
                .filter(|(_, s)| set.contains(s))
                .map(|(c, _)| c as i32)
                .collect();
        }
    }
}
