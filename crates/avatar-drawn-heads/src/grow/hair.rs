//! Grown hair. The style still decides what kind of hair a head has, and
//! version 3's genes still give its broad shape; the genome then grows it:
//!
//! * a **volume** profile: how far the hair stands off the skull at 13
//!   angles from ear to ear over the top, left and right on their own, from
//!   lying flat to standing far out, with a broad gene for one fuller side;
//! * a **hairline** of 9 knots over the forehead, which the brows and eyes
//!   still keep clear of;
//! * **locks**, each a line of its own from 8 bytes: where it starts, how
//!   long it is, which way it turns, two bends, its width near the root and
//!   near the tip, and a flick at its end;
//! * the left and right **fall of long hair**, each with its own length,
//!   width and cut;
//! * the size and place of each **round of curly hair**;
//! * a bend in each **strand** drawn in the hair.

use super::Grow;
use crate::genes::grown::{CURLS, HAIR, LOCKS};
use crate::geom::{clamp, cos, hyp, lerp, max, mix, pt, sharp, sin, unit_of, Pt, DEG};
use crate::hair::HairStyle;

/// 13 knots of the volume profile, at every 16 degrees from -96 to 96.
const VOLUME: usize = HAIR;
/// One side fuller than the other.
const VOLUME_TILT: usize = HAIR + 13;
/// All of the hair fuller or flatter.
const VOLUME_SWELL: usize = HAIR + 14;
/// 9 knots of the hairline, at every 16 degrees from -64 to 64.
const HAIRLINE: usize = HAIR + 16;
/// How wide long hair opens under its parting.
const OPENING: usize = HAIR + 25;
/// Long hair: length, width and cut, three bytes for each side, left first.
const LONG: usize = HAIR + 26;
/// One byte for each of up to 32 strands drawn in the hair: its bend.
const STRANDS: usize = HAIR + 32;

/// Where hair stands off the skull, by angle, grown from the genome.
#[derive(Clone, Copy, Debug)]
pub struct Volume {
    knots: [f64; 13],
    /// How far out, in frame units, a knot at its full reach takes the hair.
    reach: f64,
    /// How much of its own thickness a knot at its lowest takes away.
    lie: f64,
    /// How much less hair cut short stands out over the ears than on top.
    sides: f64,
}

/// How far the volume of a style may reach, as a share of the head's
/// half-width, how flat it may lie, and how much less it stands out over
/// the ears. Hair cut close to the skull reaches least; loose, unruly and
/// long hair the most. Short hair that stands far out over the ears reads
/// as a helmet or a mushroom, so it keeps its volume on top.
fn volume_range(style: HairStyle) -> (f64, f64, f64) {
    match style {
        HairStyle::Buzz => (0.22, 0.4, 0.7),
        HairStyle::Slick => (0.26, 0.5, 0.85),
        HairStyle::Crop | HairStyle::Quiff => (0.4, 0.6, 0.85),
        HairStyle::Spikes | HairStyle::Mullet => (0.4, 0.6, 0.85),
        HairStyle::Tousle => (0.4, 0.6, 0.7),
        // Rounds that leave the head beside the ear read as a string of
        // beads or a pompom, so curly hair grows out on top.
        HairStyle::Curls => (0.26, 0.5, 0.85),
        HairStyle::Afro => (0.35, 0.5, 0.6),
        // The hair above a fall of dreads is parted into squares. Tall, it
        // reads as a knitted hat.
        HairStyle::Dreads => (0.14, 0.3, 0.5),
        // Hair at the sides of a bare crown stays slim: grown out over the
        // ears it reads as earmuffs.
        HairStyle::Horseshoe | HairStyle::Combover => (0.06, 0.5, 0.0),
        // Long hair never lies quite flat on top: a flat crown over two
        // falls of hair reads as a hood. Nor does it stand far out over the
        // top and sides, where a big dome reads as a helmet.
        HairStyle::Curtains | HairStyle::Bob | HairStyle::Long | HairStyle::Wavy => {
            (0.32, 0.35, 0.7)
        }
        HairStyle::Bald | HairStyle::Wisps | HairStyle::Mohawk => (0.0, 0.0, 0.0),
    }
}

/// The knots' value at `deg`, on a smooth curve through knots spaced `gap`
/// degrees apart from `first` on, and held at the last knot beyond either
/// end.
fn between(knots: &[f64], first: f64, gap: f64, deg: f64) -> f64 {
    let n = knots.len();
    let last = (n - 1) as f64;
    let v = clamp((deg - first) / gap, 0.0, last);
    let i = (v.floor() as usize).min(n - 2);
    let t = v - i as f64;
    let k = |j: isize| knots[j.clamp(0, n as isize - 1) as usize];
    let (p0, p1, p2, p3) = (
        k(i as isize - 1),
        k(i as isize),
        k(i as isize + 1),
        k(i as isize + 2),
    );
    // A Catmull-Rom curve: through every knot, with no flat step at any.
    let m1 = (p2 - p0) / 2.0;
    let m2 = (p3 - p1) / 2.0;
    let t2 = t * t;
    let t3 = t2 * t;
    (2.0 * t3 - 3.0 * t2 + 1.0) * p1
        + (t3 - 2.0 * t2 + t) * m1
        + (-2.0 * t3 + 3.0 * t2) * p2
        + (t3 - t2) * m2
}

impl Volume {
    /// The volume of a head `w` units wide on each side, in `style`.
    pub fn read(gr: &Grow, style: HairStyle, w: f64) -> Self {
        let (reach, lie, sides) = volume_range(style);
        let raw = gr.knots_shaped(VOLUME, 13, |v| v * v.abs());
        let tilt = 0.6 * gr.signed(VOLUME_TILT);
        let swell = 0.45 * gr.signed(VOLUME_SWELL);
        let mut knots = [0.0; 13];
        for (i, k) in knots.iter_mut().enumerate() {
            let across = (i as f64 - 6.0) / 6.0;
            *k = clamp(raw[i] + tilt * across + swell, -1.0, 1.0);
        }
        Self {
            knots,
            reach: reach * w,
            lie,
            sides,
        }
    }

    /// How far hair stands out at `deg` where version 3 has it stand `base`
    /// units out.
    pub fn out(&self, base: f64, deg: f64) -> f64 {
        let k = clamp(between(&self.knots, -96.0, 16.0, deg), -1.0, 1.0);
        if k >= 0.0 {
            let sides = 1.0 - self.sides * crate::geom::step(34.0, 82.0, deg.abs());
            base + self.reach * k * sides
        } else {
            base * (1.0 + self.lie * k)
        }
    }
}

/// Grows an outer edge of hair, `out` units off the skull at each angle.
/// Without version 4's genes it is `out` itself.
pub fn grow_out(v: Option<Volume>, out: impl Fn(f64) -> f64) -> impl Fn(f64) -> f64 {
    move |deg| match v {
        None => out(deg),
        Some(v) => v.out(out(deg), deg),
    }
}

/// The hairline over the forehead, by angle, grown from the genome.
#[derive(Clone, Copy, Debug)]
pub struct Hairline {
    knots: [f64; 9],
    reach: f64,
}

impl Hairline {
    /// The hairline of a head of size `sz` in `style`. Long hair only comes
    /// lower: a hairline that recedes under it bares a forehead so tall that
    /// the hair reads as a hood.
    pub fn read(gr: &Grow, style: HairStyle, sz: f64) -> Self {
        let raw = gr.knots(HAIRLINE, 9);
        let long = matches!(
            style,
            HairStyle::Curtains | HairStyle::Bob | HairStyle::Long | HairStyle::Wavy
        );
        let mut knots = [0.0; 9];
        for (k, r) in knots.iter_mut().zip(raw) {
            *k = if long { max(r, -0.2) } else { r };
        }
        Self {
            knots,
            reach: 7.0 * sz,
        }
    }

    /// How far the hairline comes lower (or, below 0, recedes) at `deg`.
    /// Past the temples it fades out.
    pub fn shift(&self, deg: f64) -> f64 {
        let fade = 1.0 - crate::geom::step(64.0, 92.0, deg.abs());
        self.reach * fade * between(&self.knots, -64.0, 16.0, deg)
    }

    /// How deep the hairline comes at `deg` where version 3 has it `base`
    /// units in from the skull's outline.
    pub fn depth(&self, base: f64, deg: f64) -> f64 {
        max(1.0, base + self.shift(deg))
    }
}

/// Grows a hairline `depth` units in from the outline at each angle.
pub fn grow_depth(h: Option<Hairline>, depth: impl Fn(f64) -> f64) -> impl Fn(f64) -> f64 {
    move |deg| match h {
        None => depth(deg),
        Some(h) => h.depth(depth(deg), deg),
    }
}

/// One lock's own genes.
#[derive(Clone, Copy, Debug)]
pub struct LockGenes {
    /// Where its root sits along the hair, from -1 to 1 of half its width.
    pub start: f64,
    /// Its length, as a factor.
    pub len: f64,
    /// How far it turns from the way version 3 points it, in degrees.
    pub turn: f64,
    /// Its two bends, a third and two thirds of the way along, from -1 to 1.
    pub bend: [f64; 2],
    /// Its width near the root, as a factor.
    pub root: f64,
    /// Its width near the tip, as a share of the root's: 0 comes to a point.
    pub tip: f64,
    /// A flick at its end, to either side, from -1 to 1; small values none.
    pub flick: f64,
}

/// The genes of lock `slot`, 0 to 31.
pub fn lock_genes(gr: &Grow, slot: usize) -> LockGenes {
    lock_genes_at(gr, LOCKS + 8 * (slot % 32))
}

/// The genes of a lock whose 8 bytes start at `o`.
pub fn lock_genes_at(gr: &Grow, o: usize) -> LockGenes {
    LockGenes {
        start: gr.signed(o),
        len: lerp(0.72, 1.36, gr.unit(o + 1)),
        turn: 14.0 * gr.signed(o + 2),
        bend: [gr.signed(o + 3), gr.signed(o + 4)],
        root: lerp(0.75, 1.3, gr.unit(o + 5)),
        tip: max(0.0, lerp(-0.25, 0.55, gr.unit(o + 6))),
        flick: gr.signed(o + 7),
    }
}

fn rotate(d: (f64, f64), deg: f64) -> (f64, f64) {
    let c = cos(deg * DEG);
    let s = sin(deg * DEG);
    (d.0 * c - d.1 * s, d.0 * s + d.1 * c)
}

/// The way a lock grows: `d`, turned by `turn` degrees, but never closer
/// than about 37 degrees to the line of its root, `across`. A lock that ran
/// along its own root would be twisted flat and stand off the hair as a twig.
fn off_root(d: (f64, f64), across: (f64, f64), turn: f64) -> (f64, f64) {
    // Straight out from the root, to the side the lock grows to.
    let mut out = (across.1, -across.0);
    if d.0 * out.0 + d.1 * out.1 < 0.0 {
        out = (-out.0, -out.1);
    }
    let r = rotate(d, turn);
    let along = r.0 * across.0 + r.1 * across.1;
    if along.abs() <= 0.8 && r.0 * out.0 + r.1 * out.1 > 0.0 {
        return r;
    }
    let k = if along < 0.0 { -0.8 } else { 0.8 };
    (across.0 * k + out.0 * 0.6, across.1 * k + out.1 * 0.6)
}

/// A grown lock: the tongue version 3 draws from the root `ra`-`rb` to
/// `tip`, swelled by `belly`, grown into a line of its own. Its root stays
/// where it is, so that it still starts on the hair it grows from. Returns
/// its outline and the line down its middle: the root's middle, the two
/// bends and the end.
pub fn grown_lock(ra: Pt, rb: Pt, tip: Pt, belly: f64, lg: &LockGenes) -> (Vec<Pt>, [Pt; 4]) {
    let m = mix(ra, rb, 0.5);
    let hw = hyp(rb.x - ra.x, rb.y - ra.y) / 2.0;
    let across = unit_of(ra, rb);
    let d = off_root(unit_of(m, tip), across, lg.turn);
    let len = hyp(tip.x - m.x, tip.y - m.y) * lg.len;
    // Across the lock, towards the side `rb` is on.
    let mut n = (-d.1, d.0);
    if n.0 * across.0 + n.1 * across.1 < 0.0 {
        n = (-n.0, -n.1);
    }
    // `off` to the side of its middle: along the root near the root, and
    // straight across the lock near its end. A slanted lock then leans over
    // its root, where offsets straight across all the way would push its
    // side out past the root as a fin.
    let at = |t: f64, off: f64| {
        let v = (lerp(across.0, n.0, t), lerp(across.1, n.1, t));
        let l = hyp(v.0, v.1);
        pt(
            m.x + d.0 * len * t + v.0 / l * off,
            m.y + d.1 * len * t + v.1 / l * off,
        )
    };
    let b1 = lg.bend[0] * 0.16 * len;
    let b2 = b1 * 0.5 + lg.bend[1] * 0.16 * len;
    let swell = 2.0 * hw * belly * 0.9;
    let w1 = hw * (0.67 + 0.33 * lg.tip) * lg.root + swell;
    let w2 = hw * (0.33 + 0.67 * lg.tip) * lerp(lg.root, 1.0, 0.5) + swell;
    let mut pts = vec![
        sharp(ra.x, ra.y),
        at(1.0 / 3.0, b1 - w1),
        at(2.0 / 3.0, b2 - w2),
    ];
    // A flick turns the end aside.
    let fl = if lg.flick.abs() > 0.4 {
        (lg.flick - 0.4 * lg.flick.signum()) / 0.6 * 0.3 * len
    } else {
        0.0
    };
    let end = b2 * 1.2 + fl;
    let tw = hw * lg.tip * 0.7;
    if tw < 0.6 {
        let e = at(1.0, end);
        pts.push(sharp(e.x, e.y));
    } else {
        let a = at(1.0, end - tw);
        let b = at(1.0, end + tw);
        pts.push(sharp(a.x, a.y));
        pts.push(sharp(b.x, b.y));
    }
    pts.extend([
        at(2.0 / 3.0, b2 + w2),
        at(1.0 / 3.0, b1 + w1),
        sharp(rb.x, rb.y),
    ]);
    (pts, [m, at(1.0 / 3.0, b1), at(2.0 / 3.0, b2), at(1.0, end)])
}

/// Grows a single hair drawn through `ctrl` from its root, the first point,
/// by the genes of a lock: longer or shorter, turned a little, and bent.
pub fn grow_hair_line(lg: &LockGenes, ctrl: &mut [Pt]) {
    let n = ctrl.len();
    if n < 2 {
        return;
    }
    let root = ctrl[0];
    let tip = ctrl[n - 1];
    let len = hyp(tip.x - root.x, tip.y - root.y);
    let d = unit_of(root, tip);
    for (j, p) in ctrl.iter_mut().enumerate().skip(1) {
        let t = j as f64 / (n - 1) as f64;
        let v = rotate((p.x - root.x, p.y - root.y), lg.turn * 0.6);
        let k = lerp(1.0, lg.len, t);
        let bend = (lg.bend[0] * 4.0 * t * (1.0 - t) + lg.bend[1] * t * t) * 0.18 * len;
        *p = pt(root.x + v.0 * k - d.1 * bend, root.y + v.1 * k + d.0 * bend);
    }
}

/// How far out each side of the opening under a parting moves on its way
/// down, as a share of its height.
pub fn opening(gr: &Grow) -> f64 {
    lerp(0.45, 1.0, gr.unit(OPENING))
}

/// One side of long hair: how much longer or shorter it hangs and how much
/// wider or narrower it is (each -1 to 1), and how its end is cut (0 to 1).
#[derive(Clone, Copy, Debug)]
pub struct LongSide {
    pub len: f64,
    pub width: f64,
    pub cut: f64,
}

/// The side `sd` (-1 left, 1 right) of long hair.
pub fn long_side(gr: &Grow, sd: f64) -> LongSide {
    let o = LONG + if sd < 0.0 { 0 } else { 3 };
    LongSide {
        len: gr.signed(o),
        width: gr.signed(o + 1),
        cut: gr.unit(o + 2),
    }
}

/// The round `i` (0 to 47) of curly hair: its size, as a factor, how far it
/// sits in or out of the line of rounds, as a share of its radius, and how
/// much more or less room it takes along the line.
pub fn curl(gr: &Grow, i: usize) -> (f64, f64, f64) {
    let o = CURLS + 2 * (i % 48);
    let b = gr.byte(o + 1);
    (
        lerp(0.7, 1.4, gr.unit(o)),
        0.32 * (f64::from(b & 0x0f) / 15.0 * 2.0 - 1.0),
        lerp(0.86, 1.14, f64::from(b >> 4) / 15.0),
    )
}

/// Bends strand `i`, drawn through `pts`, by its own gene: its middle points
/// move across it by up to a sixth of its length, times `share`.
pub fn bend_strand(gr: &Grow, i: usize, share: f64, pts: &mut [Pt]) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    let (a, b) = (pts[0], pts[n - 1]);
    let len = hyp(b.x - a.x, b.y - a.y);
    let d = unit_of(a, b);
    let off = gr.signed(STRANDS + i % 32) * share * len / 6.0;
    for (j, p) in pts.iter_mut().enumerate().take(n - 1).skip(1) {
        let t = j as f64 / (n - 1) as f64;
        let k = 4.0 * t * (1.0 - t);
        *p = pt(p.x - d.1 * off * k, p.y + d.0 * off * k);
    }
}
