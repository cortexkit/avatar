//! The exponential, the natural logarithm and real powers, computed with
//! only `+ − × ÷` and comparisons in a fixed order a fixed number of
//! times, so every platform gives the same bits. The masses' rounded
//! cross-sections (a superellipse with a fractional exponent) and the
//! belly's bulge (a bell curve) need them, and the platform's own maths
//! library may differ from one machine to the next.

use std::f64::consts::LN_2 as LN2;

/// e to the power `x`: 0 below −700, infinity above 700.
pub(super) fn exp(x: f64) -> f64 {
    if x < -700.0 {
        return 0.0;
    }
    if x > 700.0 {
        return f64::INFINITY;
    }
    // x = n·ln 2 + r with |r| at most ln 2 / 2, so e^x = 2^n · e^r, and the
    // Taylor series of e^r has converged to the last bit by its 24th term.
    let n = (x / LN2 + 0.5).floor();
    let r = x - n * LN2;
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..=24 {
        term = term * r / f64::from(k);
        sum += term;
    }
    let mut out = sum;
    let mut n = n as i32;
    while n > 0 {
        out *= 2.0;
        n -= 1;
    }
    while n < 0 {
        out /= 2.0;
        n += 1;
    }
    out
}

/// The natural logarithm of `x`, which must be positive.
pub(super) fn ln(x: f64) -> f64 {
    debug_assert!(x > 0.0, "the logarithm of {x}");
    // x = m · 2^e with m in [1, 2); halving and doubling are exact.
    let (mut m, mut e) = (x, 0_i32);
    while m >= 2.0 {
        m /= 2.0;
        e += 1;
    }
    while m < 1.0 {
        m *= 2.0;
        e -= 1;
    }
    // ln m = 2·atanh(z) with z = (m − 1)/(m + 1) below 1/3, whose series
    // has converged to the last bit by its 40th term.
    let z = (m - 1.0) / (m + 1.0);
    let z2 = z * z;
    let (mut term, mut sum) = (z, 0.0);
    for k in 0..40 {
        sum += term / f64::from(2 * k + 1);
        term *= z2;
    }
    2.0 * sum + f64::from(e) * LN2
}

/// `x` to the power `p`, for `x` of 0 or more: 0 for `x` of 0.
pub(super) fn pow(x: f64, p: f64) -> f64 {
    if x <= 0.0 {
        0.0
    } else {
        exp(p * ln(x))
    }
}

/// Rounds half up, toward +∞, as the Pixel critters 3D prototype's
/// JavaScript rounds (`Math.round`), so −2.5 gives −2.
pub(super) fn round_up(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_functions_are_close_to_the_standard_ones() {
        use std::f64::consts::{E, LN_10, LN_2};
        assert!((exp(1.0) - E).abs() <= 4e-16 * E);
        assert!((exp(-1.0) - 1.0 / E).abs() <= 4e-16);
        assert_eq!(exp(0.0), 1.0);
        assert!((ln(2.0) - LN_2).abs() <= 1e-16);
        assert!((ln(10.0) - LN_10).abs() <= 1e-15);
        assert!((ln(E) - 1.0).abs() <= 1e-15);
        for x in [1e-9, 0.001, 0.37, 1.0, 1.5, 9.0, 1234.5] {
            assert!((exp(ln(x)) - x).abs() <= 1e-14 * x, "{x}");
        }
        assert_eq!(pow(0.0, 2.3), 0.0);
        assert!((pow(0.5, 2.0) - 0.25).abs() < 1e-15);
        assert!((pow(0.81, 0.5) - 0.9).abs() < 1e-15);
        assert_eq!(round_up(-2.5), -2.0);
        assert_eq!(round_up(2.5), 3.0);
    }
}
