//! The coat: the edge of the silhouette, grown outward from the body's
//! outline as wool, fur, spines, warts or lumps.

use crate::genes::Reader;
use crate::geom::{clamp, dist, js_round, lerp, max, min, or, smooth01, unit, P};
use crate::grow::coat::Course;
use crate::grow::Grow;

pub const COATS: [&str; 6] = ["smooth", "woolly", "shaggy", "spiny", "warty", "lumpy"];
const COAT_WEIGHTS: [f64; 6] = [8.0, 3.0, 3.0, 2.0, 2.0, 2.0];

/// One segment of the body path's right half.
#[derive(Clone, Copy)]
pub enum Seg {
    L(P),
    C(P, P, P),
}

impl Seg {
    pub fn end(&self) -> P {
        match *self {
            Seg::L(p) | Seg::C(_, _, p) => p,
        }
    }
}

/// What one tuft of a coat looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuftKind {
    /// A round bump of wool, or a wart.
    Bump,
    /// A lock of fur that leans the way it hangs.
    Lock,
    /// A straight spine.
    Spine,
}

/// One tuft of the coat on the right half of the outline. The swells of a
/// lumpy coat are no tufts: they are part of the body.
#[derive(Clone, Debug)]
pub struct Tuft {
    pub kind: TuftKind,
    /// Its edge from where it leaves the skin round to where it meets it
    /// again.
    pub edge: Vec<P>,
    /// The point of the edge that stands out farthest.
    pub tip: P,
}

/// The point at the share `t` of a curve from `p` to `q` with the control
/// points `a` and `b`.
fn curve_at([p, a, b, q]: [P; 4], t: f64) -> P {
    let v = 1.0 - t;
    let w = [v * v * v, 3.0 * v * v * t, 3.0 * v * t * t, t * t * t];
    [0, 1].map(|k| w[0] * p[k] + w[1] * a[k] + w[2] * b[k] + w[3] * q[k])
}

/// The coat's genes.
pub struct CoatGenes {
    pub kind: usize,
    pub chord: f64,
    pub amp: f64,
    pub reach: f64,
    pub region: usize,
    pub lean: f64,
    /// How version 4's coat runs down the body.
    pub course: Option<Course>,
}

impl CoatGenes {
    /// The largest scale at which a grown coat still fits the frame.
    /// `half` is the right half of the outline and `both` the whole one, bent
    /// if the creature is lopsided, in model units. The drawing is centred on
    /// the vertical line at `mid` and may reach `side` frame units to either
    /// side of it and `tall` above its base.
    ///
    /// The room is measured where the coat grows: long locks over a waist
    /// need none, and counting them would only make the creature smaller.
    pub fn grown_fit(&self, half: &[P], both: &[P], mid: f64, side: f64, tall: f64) -> f64 {
        let Some(course) = &self.course else {
            return f64::INFINITY;
        };
        let cum = cumulative(half);
        let n = half.len();
        let total = cum[n - 1];
        let (top, base) = (half[0][1], half[n - 1][1]);
        let mut fit = f64::INFINITY;
        for i in 1..n - 1 {
            let v = (half[i][1] - top) / (base - top);
            let long = course.length(cum[i] / total) * region_share(self.region, v);
            let t = unit(
                half[i + 1][0] - half[i - 1][0],
                half[i + 1][1] - half[i - 1][1],
            );
            let out = long * self.reach;
            for p in [both[i], both[both.len() - i]] {
                let away = max((p[0] - mid).abs(), 1e-9);
                fit = min(fit, (side - 0.85 * out * max(t[1], 0.0)) / away);
            }
            let up = max(base - half[i][1], 1e-9);
            fit = min(fit, (tall - 1.2 * out * max(t[0], 0.0)) / up);
        }
        fit
    }
}

/// How much of the coat grows at the share `v` of the body's height, from 0
/// at the crown: all of it, or only over the crown (region 1) or on the lower
/// body (region 2).
fn region_share(region: usize, v: f64) -> f64 {
    match region {
        1 => 1.0 - smooth01((v - 0.3) / 0.2),
        2 => smooth01((v - 0.4) / 0.2),
        _ => 1.0,
    }
}

pub fn coat_genes(r: &Reader, grow: Option<&Grow>) -> CoatGenes {
    let kind = r.pick(1552, &COAT_WEIGHTS);
    if kind == 0 {
        return CoatGenes {
            kind,
            chord: 0.0,
            amp: 0.0,
            reach: 0.0,
            region: 0,
            lean: 0.0,
            course: None,
        };
    }
    let size = r.unit(1553);
    let tall = r.unit(1554);
    let chord = [
        0.0,
        lerp(9.0, 22.0, size),
        lerp(6.0, 13.0, size),
        lerp(10.0, 20.0, size),
        lerp(10.0, 18.0, size),
        lerp(22.0, 40.0, size),
    ][kind];
    let amp = min(
        20.0,
        chord
            * [
                0.0,
                lerp(0.3, 0.55, tall),
                lerp(0.55, 1.1, tall),
                lerp(0.6, 1.3, tall),
                lerp(0.3, 0.5, tall),
                lerp(0.14, 0.26, tall),
            ][kind],
    );
    // everywhere, the crown only, or the lower body only
    let region = r.pick(1555, &[5.0, 2.0, 2.0]);
    CoatGenes {
        kind,
        chord,
        amp,
        reach: amp * 1.3,
        region,
        lean: r.lin(1556, 0.1, 0.9),
        course: grow.map(|g| Course::read(g, region)),
    }
}

/// The length of a chain up to each of its points.
pub fn cumulative(pts: &[P]) -> Vec<f64> {
    let mut cum = vec![0.0];
    for i in 1..pts.len() {
        cum.push(cum[i - 1] + dist(pts[i - 1][0], pts[i - 1][1], pts[i][0], pts[i][1]));
    }
    cum
}

/// Point at arc length `d` along a chain with cumulative lengths.
fn chain_at(pts: &[P], cum: &[f64], d: f64) -> P {
    let (mut lo, mut hi) = (0usize, cum.len() - 1);
    while hi - lo > 1 {
        let mid = (lo + hi) >> 1;
        if cum[mid] <= d {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let span = or(cum[hi] - cum[lo], 1e-12);
    let t = clamp((d - cum[lo]) / span, 0.0, 1.0);
    [
        lerp(pts[lo][0], pts[hi][0], t),
        lerp(pts[lo][1], pts[hi][1], t),
    ]
}

/// The hand of the genome in the outline: two dozen genes push the skin out
/// or in by a unit or two along its length. The base, where the body rests,
/// is left flat. Works on the right half; the left mirrors it.
pub fn wobble_half(r: &Reader, half: &[P], bottom_y: f64) -> Vec<P> {
    skin_half(r, half, bottom_y, 1.0)
}

/// [`wobble_half`] with the genes' reach multiplied by `share`.
pub fn skin_half(r: &Reader, half: &[P], bottom_y: f64, share: f64) -> Vec<P> {
    let amp = r.lin(2432, 0.7, 2.4) * share;
    let knots: Vec<f64> = (0..24).map(|i| r.sgn(2433 + i)).collect();
    let cum = cumulative(half);
    let total = or(cum[cum.len() - 1], 1.0);
    let n = half.len();
    half.iter()
        .enumerate()
        .map(|(i, &q)| {
            let a = half[i.saturating_sub(1)];
            let b = half[(i + 1).min(n - 1)];
            let t = unit(b[0] - a[0], b[1] - a[1]);
            let (nx, ny) = (t[1], -t[0]);
            let u = cum[i] / total * 23.0;
            let k = min(22.0, u.floor()) as usize;
            let f = smooth01(u - k as f64);
            let mut d = amp * lerp(knots[k], knots[k + 1], f);
            if ny > 0.75 && q[1] > bottom_y - 8.0 {
                d = 0.0;
            }
            // The ends stay on the axis: only their height moves.
            if i == 0 || i == n - 1 {
                [q[0], q[1] + ny * d]
            } else {
                [q[0] + nx * d, q[1] + ny * d]
            }
        })
        .collect()
}

/// Turns the right half of the outline (frame units, crown to base) into
/// path segments, growing the coat outward from it. `depth(x, y)` is how far
/// inside the body a point lies: the coat thins out where the body is thin
/// and stops where the body rests on the ground. The tufts that stand on the
/// outline are added to `tufts`.
pub fn coat_half(
    r: &Reader,
    g: &CoatGenes,
    half: &[P],
    depth: &dyn Fn(f64, f64) -> f64,
    bottom_y: f64,
    tufts: &mut Vec<Tuft>,
) -> Vec<Seg> {
    let kind = g.kind;
    let mut segs = Vec::new();
    if kind == 0 {
        for p in &half[1..] {
            segs.push(Seg::L(*p));
        }
        return segs;
    }
    let (chord, amp, region, lean) = (g.chord, g.amp, g.region, g.lean);
    let cum = cumulative(half);
    let total = cum[cum.len() - 1];
    // Where each tooth of the coat begins and ends. Version 3's are all as
    // wide.
    let ends: Vec<f64> = match &g.course {
        Some(c) => c.teeth(total, chord),
        None => {
            let teeth = max(4.0, js_round(total / chord)) as usize;
            let step = total / teeth as f64;
            (0..=teeth).map(|k| k as f64 * step).collect()
        }
    };
    let teeth = ends.len() - 1;
    let top_y = half[0][1];
    let height = bottom_y - top_y;
    let mut at = 1usize;
    for k in 0..teeth {
        let (d0, d1) = (ends[k], ends[k + 1]);
        let step = match &g.course {
            Some(_) => d1 - d0,
            None => total / teeth as f64,
        };
        let p0 = chain_at(half, &cum, d0);
        let p1 = if k == teeth - 1 {
            half[half.len() - 1]
        } else {
            chain_at(half, &cum, d1)
        };
        let pm = chain_at(half, &cum, (d0 + d1) / 2.0);
        let t = unit(p1[0] - p0[0], p1[1] - p0[1]);
        let n = [t[1], -t[0]];
        // How much coat this stretch carries.
        let probe = max(amp * 1.2, 5.0);
        let mut w = clamp(
            (depth(pm[0] - n[0] * probe, pm[1] - n[1] * probe) / probe - 0.45) / 0.35,
            0.0,
            1.0,
        );
        if n[1] > 0.8 && pm[1] > bottom_y - 7.0 {
            w = 0.0;
        }
        // Where the skin faces more body across a narrow gap, as between two
        // legs, the coat from both sides would meet in a row of loops that
        // reads as a zip, so the gap keeps the skin's own line.
        let across = 2.0 * g.reach + 2.0;
        if depth(pm[0] + n[0] * across, pm[1] + n[1] * across) > 0.0 {
            w = 0.0;
        }
        // Version 4 leaves the stretches where its coat is shortest bare.
        let course = g.course.as_ref();
        if course.is_some_and(|c| c.length((d0 + d1) / 2.0 / total) < 0.36) {
            w = 0.0;
        }
        let v = (pm[1] - top_y) / height;
        w *= region_share(region, v);
        let gene = r.u8(1568 + k % 256);
        let own = f64::from(gene) / 255.0;
        let (a, lean) = match &g.course {
            Some(c) => {
                let t = (d0 + d1) / 2.0 / total;
                let long = min(amp * c.length(t), 25.0);
                (long * w * lerp(0.5, 1.35, own), c.lean(t, lean))
            }
            None => (amp * w * lerp(0.55, 1.3, own), lean),
        };
        while at < half.len() && cum[at] <= d0 + 1e-9 {
            at += 1;
        }
        if w < 0.15 || (kind == 4 && !gene.is_multiple_of(3)) {
            // No coat here: keep the skin's own line.
            while at < half.len() && cum[at] < d1 - 1e-9 {
                segs.push(Seg::L(half[at]));
                at += 1;
            }
            segs.push(Seg::L(p1));
            continue;
        }
        if kind == 2 {
            // Fur: a lock that leans the way it hangs.
            let tip = [
                p0[0] + t[0] * step * (0.45 + lean * 0.7) + n[0] * a,
                p0[1] + t[1] * step * (0.45 + lean * 0.7) + n[1] * a,
            ];
            let out = [p0[0] + n[0] * a * 0.55, p0[1] + n[1] * a * 0.55];
            let before = [tip[0] - t[0] * step * 0.25, tip[1] - t[1] * step * 0.25];
            segs.push(Seg::C(out, before, tip));
            segs.push(Seg::L(p1));
            let side = [0.0, 0.3, 0.6].map(|t| curve_at([p0, out, before, tip], t));
            tufts.push(Tuft {
                kind: TuftKind::Lock,
                edge: side.into_iter().chain([tip, p1]).collect(),
                tip,
            });
        } else if kind == 3 {
            let tip = [
                pm[0] + n[0] * a + t[0] * step * (lean - 0.5) * 0.5,
                pm[1] + n[1] * a + t[1] * step * (lean - 0.5) * 0.5,
            ];
            segs.push(Seg::L(tip));
            segs.push(Seg::L(p1));
            tufts.push(Tuft {
                kind: TuftKind::Spine,
                edge: vec![p0, tip, p1],
                tip,
            });
        } else {
            // A round bump: wool, a wart, or one swell of a lumpy edge.
            let lift = a * 1.33;
            let slack = step * (if kind == 5 { 0.3 } else { 0.05 });
            let out = [
                p0[0] + n[0] * lift + t[0] * slack,
                p0[1] + n[1] * lift + t[1] * slack,
            ];
            let back = [
                p1[0] + n[0] * lift - t[0] * slack,
                p1[1] + n[1] * lift - t[1] * slack,
            ];
            segs.push(Seg::C(out, back, p1));
            if kind != 5 {
                let at = |t: f64| curve_at([p0, out, back, p1], t);
                tufts.push(Tuft {
                    kind: TuftKind::Bump,
                    edge: (0..=12).map(|k| at(f64::from(k) / 12.0)).collect(),
                    tip: at(0.5),
                });
            }
        }
    }
    segs
}

/// The closed body path from the right half's segments: down the right
/// side, then the mirror image back up the left, about `axis`.
pub fn close_mirrored(start: P, segs: &[Seg], axis: f64) -> Vec<Seg> {
    let mx = |p: P| [2.0 * axis - p[0], p[1]];
    let mut pts = vec![start];
    let mut out: Vec<Seg> = segs.to_vec();
    for s in segs {
        pts.push(s.end());
    }
    for i in (0..segs.len()).rev() {
        let to = mx(pts[i]);
        out.push(match segs[i] {
            Seg::L(_) => Seg::L(to),
            Seg::C(c1, c2, _) => Seg::C(mx(c2), mx(c1), to),
        });
    }
    out
}
