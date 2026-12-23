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
//!
//! Two rows next to each other never differ by more than a cell, and two
//! steps never follow each other at once: more reads as two pieces that
//! slipped. The feet, or the point a legless body ends in, stay under the
//! middle of the body, or it seems to slide off its ground.

use avatar_svg::wild::lopsided::strength;

use super::genes::Region;
use super::Picks;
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
    /// Whether the creature has brows at rest, which move with the eyes.
    brows: bool,
}

impl Lopsided {
    /// The forms of the creature whose version 3 critter settled `picks`, or
    /// `None` for one that is its own mirror image.
    pub(crate) fn read(genes: &Region, picks: &Picks) -> Option<Lopsided> {
        let (l, face) = (&picks.layout, &picks.face);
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
        Some(Lopsided {
            forms,
            brows: picks.brows,
        })
    }

    /// The bend of a creature whose lobes are `l` and whose face is `face`,
    /// the face moved by `glance` and the head by `tilt` columns, with
    /// `less` cells taken off every form for want of room in the frame.
    /// `point` is the column a body without feet ends in, if it does.
    /// `None` where no cell moves.
    pub(crate) fn bend(
        &self,
        l: &Layout,
        face: &Face,
        glance: (i32, i32),
        tilt: i32,
        less: i32,
        point: Option<i32>,
    ) -> Option<Bend> {
        let place = Place {
            pointed: point.is_some(),
            ..Place::of(l, face, glance.1, self.brows)
        };
        // Where two forms step in the same row their steps add up to a break.
        // The second, weaker one gives way until none do.
        let mut weaker = 0.0;
        let Moves {
            lean,
            bulge,
            rise,
            base,
        } = loop {
            let moves = self.moves(&place, l, point, f64::from(less), weaker);
            weaker += 0.5;
            if moves.are_smooth() || weaker > MOST * 12.0 {
                break moves;
            }
        };
        let moved = |m: &(i32, Vec<i32>)| m.1.iter().any(|&k| k != 0);
        if ![&lean, &bulge, &rise].into_iter().any(moved) {
            return None;
        }
        let face_at = |y: i32| face_at(&lean, &bulge, y);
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
                let x1 = x - lean.0 * lean.1[row] - base[row];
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
            #[cfg(test)]
            smooth: (1..base.len()).all(|y| smooth_at(&lean, &bulge, &base, y)),
        })
    }

    /// What the forms ask of each row, every one weaker by `less` cells and
    /// all but the first by `weaker` more.
    fn moves(
        &self,
        place: &Place,
        l: &Layout,
        point: Option<i32>,
        less: f64,
        weaker: f64,
    ) -> Moves {
        let mut lean = (1, vec![0; CH as usize]);
        let mut bulge = (1, vec![0; CH as usize]);
        let mut rise = (1, vec![0; CW as usize]);
        for (k, f) in self.forms.iter().enumerate() {
            let amount = f.amount - less - if k > 0 { weaker } else { 0.0 };
            if amount < 0.5 {
                continue;
            }
            match f.kind {
                FormKind::Lean => lean = (f.side, place.lean(amount)),
                FormKind::Bulge => bulge = (f.side, place.bulge(amount, f.at)),
                FormKind::Rise => rise = (f.side, place.rise(amount)),
            }
        }
        let under = place.stand(l, point, &|y| face_at(&lean, &bulge, y), |y| {
            let y = y as usize;
            f64::from(lean.0 * lean.1[y]) + 0.5 * f64::from(bulge.0 * bulge.1[y])
        });
        // The step back under the body waits a row or more where a form steps
        // the same way in the same row.
        let mut base = vec![0; CH as usize];
        for y in 1..CH as usize {
            let was = base[y - 1];
            base[y] = was + (under[y] - was).signum();
            if !smooth_at(&lean, &bulge, &base, y) {
                base[y] = was;
            }
        }
        Moves {
            lean,
            bulge,
            rise,
            base,
        }
    }
}

/// How far each row, or each column where one side rises, moves: a side and
/// cells towards it.
struct Moves {
    lean: (i32, Vec<i32>),
    bulge: (i32, Vec<i32>),
    rise: (i32, Vec<i32>),
    /// What the rows under the body move on top of that, so that it stands.
    base: Vec<i32>,
}

impl Moves {
    fn are_smooth(&self) -> bool {
        (1..self.base.len()).all(|y| smooth_at(&self.lean, &self.bulge, &self.base, y))
    }
}

/// How far the face moves in row `y`: with the lean, and with half of a
/// swelling, so that it stays in the middle of the body.
fn face_at(lean: &(i32, Vec<i32>), bulge: &(i32, Vec<i32>), y: i32) -> i32 {
    let y = y as usize;
    lean.0 * lean.1[y] + bulge.0 * (bulge.1[y] / 2)
}

/// Whether neither the middle of the body nor its swollen side moves more
/// than a cell from the row over `y` to row `y`.
fn smooth_at(lean: &(i32, Vec<i32>), bulge: &(i32, Vec<i32>), base: &[i32], y: usize) -> bool {
    let middle = |y: usize| face_at(lean, bulge, y as i32) + base[y];
    let side = |y: usize| lean.0 * lean.1[y] + bulge.0 * bulge.1[y] + base[y];
    (middle(y) - middle(y - 1)).abs() <= 1 && (side(y) - side(y - 1)).abs() <= 1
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
    /// Whether the body ends in a point instead of standing.
    pointed: bool,
}

impl Place {
    fn of(l: &Layout, face: &Face, down: i32, brows: bool) -> Place {
        let first = face.eyes.iter().map(|e| e.y).min().unwrap_or(l.head.top);
        let last = face.eyes.iter().map(|e| e.y + e.h - 1).max();
        // The brows lie up to three rows over the eyes.
        let over = if brows { 3 } else { 0 };
        let mut eyes = (first + down - over, last.unwrap_or(first) + down);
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
            pointed: false,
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
        // A step every other row at most.
        let steps = |rows: i32| (rows + 1) / 2;
        let gap = steps(self.mouth.0 - self.eyes.1);
        let mouth = whole(ask(mid(self.mouth))).clamp(eyes - gap, eyes + gap);
        let off = |y: i32, (a, b): (i32, i32)| steps((a - y).max(y - b).max(0));
        let near: Vec<i32> = (0..CH)
            .map(|y| {
                let (e, m) = (off(y, self.eyes), off(y, self.mouth));
                let least = (eyes - e).max(mouth - m);
                let most = (eyes + e).min(mouth + m);
                whole(ask(y)).max(least).min(most)
            })
            .collect();
        (0..CH)
            .map(|y| {
                let from = |(z, &v): (usize, &i32)| v + steps((z as i32 - y).abs());
                near.iter().enumerate().map(from).min().unwrap_or(0)
            })
            .collect()
    }

    /// How far the rows under the body move so that it stands: the feet go
    /// under the middle of the body where that has moved away by a cell or
    /// more, and the `point` of a body without feet stays under the mouth.
    /// `middle` gives how far the middle of each row has moved.
    fn stand(
        &self,
        l: &Layout,
        point: Option<i32>,
        face_at: &impl Fn(i32) -> i32,
        middle: impl Fn(i32) -> f64,
    ) -> Vec<i32> {
        let mut out = vec![0; CH as usize];
        if let Some(point) = point {
            // Two cells to a side is as far as a tail end curls away.
            let under = AX + face_at(self.mouth.0);
            let by = point.clamp(under - 2, under + 1) - point;
            for y in self.base + 1..CH {
                let rows = y - self.base;
                out[y as usize] = by.signum() * by.abs().min(rows);
            }
            return out;
        }
        let (mut cells, mut sum) = (0.0, 0.0);
        for y in self.top..=self.base {
            let wide = f64::from(l.widest_at(y));
            cells += wide;
            sum += wide * middle(y);
        }
        let by = rndi((sum / cells - middle(self.base)) * 0.8);
        // The step hides where a head covers its torso, or lies a fifth of
        // the way up a body of one lobe.
        let neck = match &l.torso {
            Some(_) if l.split => l.head.bottom,
            _ => self.base - (self.base - self.top) / 5,
        };
        let neck = neck.max(self.mouth.1);
        for y in neck + 1..CH {
            let steps = ((y - neck + 1) / 2).min(by.abs());
            out[y as usize] = by.signum() * steps;
        }
        out
    }

    /// The lean of every row, `amount` cells at the crown. It grows with the
    /// height, and the lower third stands: a body slanted evenly from its
    /// feet up looks as if it falls. What stands on the head leans on with it.
    fn lean(&self, amount: f64) -> Vec<i32> {
        self.rows(|y| {
            let t = self.share(y);
            amount
                * if t <= 0.25 {
                    0.0
                } else if t <= 1.0 {
                    let u = (t - 0.25) / 0.75;
                    u * (0.6 + 0.4 * u)
                } else {
                    1.0 + (t - 1.0).min(0.3)
                }
        })
    }

    /// The swelling of every row, `amount` cells at its height `at`.
    fn bulge(&self, amount: f64, at: f64) -> Vec<i32> {
        // Under eyes that stand on the head, it keeps to the lower body.
        let high = if self.mounted { 0.3 } else { 0.6 };
        // A body that ends in a point has no ground to swell on.
        let low = if self.pointed { 0.45 } else { 0.18 };
        let middle = f64::max(low, 0.18 + high * at);
        self.rows(|y| {
            // A swelling that reached one of two eyes on top of the head
            // would take it away from the other.
            if self.mounted && y <= self.eyes.1 {
                return 0.0;
            }
            // What swells low sits on the ground: the swelling goes on down
            // to the feet, which stand wider with it.
            let t = self.share(y);
            let t = if middle < 0.4 { t.max(middle) } else { t };
            let u = (t - middle) / 0.42;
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
    /// Whether no row moves more than a cell against the next.
    #[cfg(test)]
    smooth: bool,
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
        for set in [&mut p.coat, &mut p.lift, &mut p.mottle]
            .into_iter()
            .flatten()
        {
            *set = cells()
                .filter(|(_, s)| set.contains(s))
                .map(|(c, _)| c as i32)
                .collect();
        }
    }
}

#[cfg(test)]
mod tests {

    use crate::grow::tests::{built, crooked};
    use crate::sprite::MOODS;

    #[test]
    fn no_row_moves_more_than_a_cell_against_the_next() {
        let mut broken = Vec::new();
        for seed in 0..600 {
            let c = crate::decode_v4(&crooked(seed));
            for mood in MOODS {
                built(&c, mood, |b| {
                    if b.ctx.bend.as_ref().is_some_and(|bend| !bend.smooth) {
                        broken.push((seed, mood));
                    }
                });
            }
        }
        assert!(broken.is_empty(), "{}: {broken:?}", broken.len());
    }
}
