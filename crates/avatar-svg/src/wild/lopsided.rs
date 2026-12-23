//! How lopsided a grown creature is: one curve that every type shares.
//!
//! Nothing alive is exactly the same left and right, but a body that is
//! plainly crooked is rare. So the genome gives each creature a number from
//! 1 to 8,192, and the curve below turns it into a strength: about 37
//! creatures in 100 are even, about 54 differ so little that a person sees
//! it only when looking for it, and the last 10 go up to the greatest
//! strength, which few come near. What the strength does to a body is each
//! type's own affair.

/// How lopsided a creature is, from 0 (even) to 1 (the most its type
/// allows). `high` and the top five bits of `low` make the number, less 1.
///
/// Up to 3,000 the strength is 0. From there to 7,400 it rises to
/// [`BARELY`], and from there to 1 at 8,192, faster and faster. The two
/// rising parts are parabolas that meet with the same slope.
pub fn strength(high: u8, low: u8) -> f64 {
    /// The last number that is even, the last that is barely lopsided, and
    /// the greatest.
    const EVEN: f64 = 3000.0;
    const SLIGHT: f64 = 7400.0;
    const MOST: f64 = 8192.0;
    let number = f64::from((u32::from(high) << 5 | u32::from(low) >> 3) + 1);
    if number <= EVEN {
        return 0.0;
    }
    if number <= SLIGHT {
        let t = (number - EVEN) / (SLIGHT - EVEN);
        return BARELY * t * t;
    }
    let t = (number - SLIGHT) / (MOST - SLIGHT);
    let slope = 2.0 * BARELY / (SLIGHT - EVEN) * (MOST - SLIGHT);
    BARELY + slope * t + (1.0 - BARELY - slope) * t * t
}

/// The strength up to which a creature is hardly seen to be lopsided.
const BARELY: f64 = 0.18;

#[cfg(test)]
mod tests {
    use super::*;

    fn at(number: u32) -> f64 {
        let n = number - 1;
        strength((n >> 5) as u8, (n << 3) as u8)
    }

    #[test]
    fn the_curve_starts_after_3000_and_reaches_1_at_8192() {
        assert_eq!(at(1), 0.0);
        assert_eq!(at(3000), 0.0);
        assert!(at(3001) > 0.0);
        assert!((at(7400) - BARELY).abs() < 1e-12);
        assert!((at(8192) - 1.0).abs() < 1e-12);
        assert_eq!(strength(255, 255), at(8192));
        // It never falls, and no step is larger than the last one.
        let steps: Vec<f64> = (3001..=8192).map(|n| at(n) - at(n - 1)).collect();
        assert!(steps.iter().all(|&s| s > 0.0));
        let last = steps[steps.len() - 1];
        assert!(steps.iter().all(|&s| s <= last + 1e-12));
    }
}
