//! Which genome bytes a pattern reads.

use avatar_svg::wild::GENOME_LEN;

/// Two bytes that pick the family.
pub const FAMILY: usize = 1024;
/// One byte that picks what the ground is.
pub const GROUND: usize = 1026;
/// One byte for each ink of the chart: its rank.
pub const INK_RANKS: usize = 1028;
/// The 2,048 bytes a family's own genes lie in. A genome draws one family,
/// so all of them read the same bytes.
pub const OWN: usize = 1152;
pub const OWN_LEN: usize = 2048;

/// The family's own genes, counted from 0.
#[derive(Clone, Copy)]
pub struct Genes<'a>(pub &'a [u8; GENOME_LEN]);

impl Genes<'_> {
    fn byte(self, i: usize) -> u8 {
        assert!(i < OWN_LEN);
        self.0[OWN + i]
    }

    /// 0 to 1.
    pub fn u(self, i: usize) -> f64 {
        f64::from(self.byte(i)) / 255.0
    }

    /// -1 to 1.
    pub fn s(self, i: usize) -> f64 {
        self.u(i) * 2.0 - 1.0
    }

    /// `lo` to `hi`.
    pub fn between(self, i: usize, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.u(i)
    }

    /// A whole number from `lo` to `hi`, both included.
    pub fn count(self, i: usize, lo: usize, hi: usize) -> usize {
        lo + self.pick(i, hi - lo + 1)
    }

    /// 0 to `len - 1`.
    pub fn pick(self, i: usize, len: usize) -> usize {
        usize::from(self.byte(i)) * len / 256
    }

    /// True in `share` of all genomes.
    pub fn chance(self, i: usize, share: f64) -> bool {
        self.u(i) < share
    }

    /// Smooth noise round a circle: `t` is the turn (its whole part does not
    /// matter), `knots` the number of bytes from `i` on that it runs through.
    /// 0 to 1.
    pub fn around(self, i: usize, knots: usize, t: f64) -> f64 {
        let x = (t - t.floor()) * knots as f64;
        let k = x.floor() as usize % knots;
        let (a, b) = (self.u(i + k), self.u(i + (k + 1) % knots));
        a + (b - a) * ease(x - x.floor())
    }

    /// Smooth noise in the plane through a lattice of `side` by `side`
    /// bytes from `i` on, which repeats beyond its edge. 0 to 1.
    pub fn plane(self, i: usize, side: usize, x: f64, y: f64) -> f64 {
        let (fx, fy) = (x.floor(), y.floor());
        let wrap = |v: f64| v.rem_euclid(side as f64) as usize;
        let at = |x: f64, y: f64| self.u(i + wrap(y) * side + wrap(x));
        let (u, v) = (ease(x - fx), ease(y - fy));
        let top = at(fx, fy) + (at(fx + 1.0, fy) - at(fx, fy)) * u;
        let low = at(fx, fy + 1.0) + (at(fx + 1.0, fy + 1.0) - at(fx, fy + 1.0)) * u;
        top + (low - top) * v
    }
}

/// 0 to 1 with a flat start and end.
pub fn ease(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}
