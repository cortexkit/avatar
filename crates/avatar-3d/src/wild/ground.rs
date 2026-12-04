//! Where the body is cut flat to stand on the floor.

use avatar_svg::wild::Layout;

use crate::mesh::Region;

/// The least share of the outline's width the cut's filled spans must add
/// up to.
pub const CUT_SPAN: f64 = 0.3;

/// The cut's height above the outline's lowest point, over its height,
/// when no candidate line is wide enough: a body that tapers to a point
/// stands on a small round foot.
pub const CUT_FALLBACK: f64 = 0.05;

/// The canvas y of the ground cut of the creature `layout` describes; see
/// [`ground_cut_of`].
pub fn ground_cut(layout: &Layout) -> f64 {
    ground_cut_of(layout.outline())
}

/// The canvas y of the ground cut of a body with this outline (y down,
/// filled under the non-zero rule). With H and W the height and width of
/// the outline's bounding box, lines at 2%, 3%, … 8% of H above its lowest
/// point are tried in order, and the first whose filled spans add up to at
/// least [`CUT_SPAN`] of W is the cut. The 2D creature stands on its lowest
/// point, often a nub or the tips of its feet, so the cut rises until the
/// body stands on a base of some width. If no line is wide enough, the
/// cut lies at [`CUT_FALLBACK`] of H.
///
/// # Panics
///
/// Panics when the outline has fewer than three points or a non-finite
/// one.
pub fn ground_cut_of(outline: &[(f64, f64)]) -> f64 {
    let ring: Vec<[f64; 2]> = outline.iter().map(|&(x, y)| [x, y]).collect();
    let region = Region::new(&[ring]).expect("a body outline is a region");
    let (mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &(x, y) in outline {
        (x0, x1) = (x0.min(x), x1.max(x));
        (y0, y1) = (y0.min(y), y1.max(y));
    }
    let (height, width) = (y1 - y0, x1 - x0);
    for percent in 2..=8 {
        let y = y1 - height * f64::from(percent) / 100.0;
        let filled: f64 = region.spans_across(y).iter().map(|[a, b]| b - a).sum();
        if filled >= CUT_SPAN * width {
            return y;
        }
    }
    y1 - height * CUT_FALLBACK
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body with a flat base as wide as itself is cut at 2%.
    #[test]
    fn a_broad_base_is_cut_at_two_percent() {
        let square = [(60.0, 40.0), (180.0, 40.0), (180.0, 140.0), (60.0, 140.0)];
        assert_eq!(ground_cut_of(&square), 140.0 - 2.0);
    }

    /// A body tapering to a point is cut at the fallback, 5%: at 8% its
    /// span is still under 30% of its width.
    #[test]
    fn a_tapering_body_is_cut_at_five_percent() {
        let diamond = [(120.0, 20.0), (180.0, 80.0), (120.0, 140.0), (60.0, 80.0)];
        assert_eq!(ground_cut_of(&diamond), 140.0 - 120.0 * 0.05);
    }

    /// A body whose base widens above its lowest point is cut at the first
    /// line wide enough.
    #[test]
    fn the_cut_rises_until_the_base_is_wide_enough() {
        // A trapezoid on a short stalk: 100 wide at its base (y = 130),
        // its stalk 10 wide down to y = 140. H = 120, W = 100.
        let outline = [
            (70.0, 20.0),
            (170.0, 20.0),
            (170.0, 130.0),
            (125.0, 130.0),
            (125.0, 140.0),
            (115.0, 140.0),
            (115.0, 130.0),
            (70.0, 130.0),
        ];
        // 2%..8% of 120 is 2.4..9.6 above 140: all in the stalk, 10 wide.
        assert_eq!(ground_cut_of(&outline), 140.0 - 120.0 * 0.05);
        // A wider stalk, 40 wide, is cut at 2%.
        let mut wide = outline;
        wide[3].0 = 140.0;
        wide[4].0 = 140.0;
        wide[5].0 = 100.0;
        wide[6].0 = 100.0;
        assert_eq!(ground_cut_of(&wide), 140.0 - 120.0 * 2.0 / 100.0);
    }
}
