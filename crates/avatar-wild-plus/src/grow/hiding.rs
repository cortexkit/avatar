//! How much a creature's edge and build hide that it is lopsided, and how
//! much further its form goes to be seen all the same.
//!
//! The eye follows a smooth side down and sees at once that it leans. Spikes
//! or wool break that line up, and on a tall stack of segments a lean or a
//! swelling, which is sized by the width of the body, is small next to the
//! height. Such a body is bent further than a smooth, broad one, so that a
//! gene of the same strength looks as strong on both.

use crate::coat::{Seg, COATS};
use crate::creature::Built;
use crate::geom::{chain_length, lerp, max, min, resample_open, smooth01, P};

use super::lopsided::FormKind;

/// How much further a form goes on a body that hides it fully.
const MORE: f64 = 0.6;

/// How much a body hides its form.
#[derive(Clone, Copy, Debug)]
pub struct Hiding {
    /// How restless its edge is, from 0 for a smooth one to 1.
    pub restless: f64,
    /// How narrow it is for its height, from 0 for a broad one to 1.
    pub narrow: f64,
    /// Its height over its width.
    pub tall: f64,
}

impl Hiding {
    /// A smooth, broad body.
    pub const NONE: Hiding = Hiding {
        restless: 0.0,
        narrow: 0.0,
        tall: 1.0,
    };

    /// Measures a finished creature on its outline, coat and all, before it
    /// is bent.
    pub fn of(c: &Built) -> Self {
        let edge = outline(c);
        let bx = c.bbox;
        let calm = smoothed(&edge, 0.1 * (bx[3] - bx[1]));
        let longer = chain_length(&edge) / chain_length(&calm);
        let tall = (bx[3] - bx[1]) / (bx[2] - bx[0]);
        Self {
            // Wool, fur and spines break the line of a side up. Warts and
            // lumps leave it whole, and so do tentacles and waists, though
            // they make an outline longer too.
            restless: match COATS[c.coat_kind] {
                "woolly" | "shaggy" | "spiny" => smooth01((longer - 1.08) / 0.08),
                _ => 0.0,
            },
            narrow: smooth01((tall - 1.1) / 0.25),
            tall,
        }
    }

    /// A share of the same hiding.
    pub fn times(self, share: f64) -> Self {
        Self {
            restless: self.restless * share,
            narrow: self.narrow * share,
            ..self
        }
    }

    /// The factor on how far a form goes. `at` is the height of a swelling.
    pub fn push(&self, kind: FormKind, at: f64) -> f64 {
        let full = 1.0 + MORE * max(self.restless, self.narrow);
        match kind {
            // On a broad body a swelling is already large next to the
            // height. There a restless edge does not hide it, and more would
            // make a beak of it.
            FormKind::Bulge if at < 0.8 => min(full, max(1.0, 1.33 * self.tall)),
            // A swelling of the crown moves the top over, as a lean does.
            FormKind::Bulge | FormKind::Lean => full,
            // A rise is sized by the crown it lifts, so a narrow body does
            // not hide it.
            FormKind::Rise => 1.0 + MORE * self.restless,
        }
    }
}

/// The finished outline as a closed ring whose last point is its first, the
/// coat's curves included.
pub fn outline(c: &Built) -> Vec<P> {
    let mut out = vec![c.body_start];
    for seg in &c.body_segs {
        let from = out[out.len() - 1];
        if let Seg::C(a, b, to) = *seg {
            for t in [0.25, 0.5, 0.75] {
                let mix = |p: P, q: P| [lerp(p[0], q[0], t), lerp(p[1], q[1], t)];
                let (l, m, r) = (mix(from, a), mix(a, b), mix(b, to));
                out.push(mix(mix(l, m), mix(m, r)));
            }
        }
        out.push(seg.end());
    }
    out
}

/// A closed ring smoothed over `over`, measured along the smoothed ring: what
/// is left of an outline when its spikes, locks and scallops are gone.
pub fn smoothed(ring: &[P], over: f64) -> Vec<P> {
    const N: usize = 480;
    let even = resample_open(ring, N + 1);
    // The sums of the first points, to average any run of them at once.
    let mut sums = vec![[0.0; 2]];
    for i in 0..3 * N {
        let (s, p) = (sums[i], even[i % N]);
        sums.push([s[0] + p[0], s[1] + p[1]]);
    }
    let mut out = even;
    // A spiky ring is much longer than the smooth one, so the same stretch
    // of the smooth one spans more of its points.
    for _ in 0..3 {
        let k = over / 2.0 / chain_length(&out) * N as f64;
        let k = (k.round() as usize).clamp(1, N / 4);
        let n = (2 * k + 1) as f64;
        out = (0..=N)
            .map(|i| {
                let (a, b) = (sums[i + N - k], sums[i + N + k + 1]);
                [(b[0] - a[0]) / n, (b[1] - a[1]) / n]
            })
            .collect();
    }
    out
}
