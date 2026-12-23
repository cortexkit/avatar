//! Panels: version 4 divides the skin of a hull.
//!
//! Two to four cuts, each with a direction and a place, divide the head
//! (and the chassis) into panels. A cut is a seam across the top or the
//! bottom, a pair of seams down the sides, or a pair across the upper
//! corners; the panel beyond it may be painted a calm step lighter or
//! darker than its neighbour, and rivets may follow its edge. Panels stay
//! in the robot's own colours, and no cut crosses the face or what is set
//! into a chassis.

use crate::draw::{clip_of, rivets, Ctx, El, Out};
use crate::geom::{line_path, place, poly_path, unit_of};
use crate::grow::genes::Genes;
use crate::hull::Hull;
use crate::kit::{hyp, lerp, max, min, mix, Material, P2};

/// One seam in a hull's skin, and the panel on its far side.
#[derive(Clone, Debug)]
pub(crate) struct Cut {
    /// The seam's points.
    pub(crate) seam: Vec<P2>,
    /// The panel beyond it, to be clipped to the hull.
    pub(crate) panel: Vec<P2>,
    /// How much lighter (above 0) or darker (below 0) the panel is
    /// painted; 0 for neither.
    pub(crate) tint: f64,
    /// Rivets along the seam.
    pub(crate) rivets: Vec<P2>,
}

/// All the cuts of one hull, in its own coordinates (the head's, or the
/// chassis's standing on y = 0).
#[derive(Clone, Debug, Default)]
pub(crate) struct Panels {
    pub(crate) cuts: Vec<Cut>,
}

/// Rivets every few units along a seam, kept off its ends.
fn along(seam: &[P2]) -> Vec<P2> {
    let mut out = Vec::new();
    for w in seam.windows(2) {
        let len = hyp(w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let n = (len / 9.0).floor() as i32;
        for i in 1..n {
            let f = f64::from(i) / f64::from(n);
            out.push([
                w[0][0] + (w[1][0] - w[0][0]) * f,
                w[0][1] + (w[1][1] - w[0][1]) * f,
            ]);
        }
    }
    out
}

/// Cuts the skin of `hull`. `clear` is a box `[x0, y0, x1, y1]` no cut may
/// cross (the face, or a chassis fitting), and `rows` the heights of seams
/// the hull already has, which a cut across it follows when one is in its
/// band. The region holds the number of cuts (byte 0: two to four) and four
/// bytes for each cut: its direction (a band at the top, a band at the
/// bottom, a pair down the sides, a pair across the upper corners), its
/// place, its tint and whether rivets follow it (from 170 up).
pub(crate) fn cut(g: Genes, hull: &Hull, clear: Option<[f64; 4]>, rows: &[f64]) -> Panels {
    let h = hull.h;
    let w = hull.w;
    let n = 2 + usize::from(g.byte(0)) * 3 / 256;
    let (cx0, cy0, cx1, cy1) = match clear {
        Some(b) => (b[0], b[1], b[2], b[3]),
        None => (0.0, -h * 0.55, 0.0, -h * 0.45),
    };
    let mid = (cx0 + cx1) / 2.0;
    let clear_hw = (cx1 - cx0) / 2.0;
    let mut cuts = Vec::new();
    for k in 0..n {
        let at = 1 + 4 * k;
        let dir = usize::from(g.byte(at)) * 4 / 256;
        let place = g.unit(at + 1);
        let t = g.centred(at + 2);
        let tint = if t.abs() < 0.3 { 0.0 } else { t };
        let riveted = g.byte(at + 3) >= 170;
        let row_in = |lo: f64, hi: f64| rows.iter().copied().find(|y| *y > lo && *y < hi);
        let mut add = |seam: Vec<P2>, panel: Vec<P2>| {
            let rivets = if riveted { along(&seam) } else { Vec::new() };
            cuts.push(Cut {
                seam,
                panel,
                tint,
                rivets,
            });
        };
        let across = |y: f64| {
            let m = hull.mid_at(y);
            let hw = hull.hw_at(y);
            vec![[m - hw + 1.5, y], [m + hw - 1.5, y]]
        };
        match dir {
            0 => {
                // A band across the top, between the crown and the face.
                let (lo, hi) = (-h + 5.0, cy0 - 3.0);
                if hi - lo < 5.0 {
                    continue;
                }
                let y = row_in(lo, hi).unwrap_or_else(|| lerp(lo, hi, place));
                add(
                    across(y),
                    vec![
                        [-w - 9.0, -h - 9.0],
                        [w + 9.0, -h - 9.0],
                        [w + 9.0, y],
                        [-w - 9.0, y],
                    ],
                );
            }
            1 => {
                // A band across the bottom, between the face and the base.
                let (lo, hi) = (cy1 + 3.0, -5.0);
                if hi - lo < 5.0 {
                    continue;
                }
                let y = row_in(lo, hi).unwrap_or_else(|| lerp(lo, hi, place));
                add(
                    across(y),
                    vec![[-w - 9.0, y], [w + 9.0, y], [w + 9.0, 9.0], [-w - 9.0, 9.0]],
                );
            }
            2 => {
                // A pair down the sides, outside the face.
                let (lo, hi) = (clear_hw + 4.0, w * 0.8);
                if hi - lo < 3.0 {
                    continue;
                }
                let x = lerp(lo, hi, place);
                for s in [-1.0, 1.0] {
                    let mut seam = Vec::new();
                    for i in 0..=8 {
                        let y = lerp(-h + 1.0, -1.0, f64::from(i) / 8.0);
                        // The seam keeps its distance from the middle at
                        // every height, and stays inside the outline.
                        let edge = hull.hw_at(y) - 2.0;
                        if edge > x {
                            seam.push([hull.mid_at(y) + s * x, y]);
                        }
                    }
                    if seam.len() < 2 {
                        continue;
                    }
                    let x0 = mid + s * x;
                    let far = s * (w + 9.0) + mid;
                    add(
                        seam,
                        vec![[x0, -h - 9.0], [far, -h - 9.0], [far, 9.0], [x0, 9.0]],
                    );
                }
            }
            _ => {
                // A pair across the upper corners, above the face.
                let a = w * lerp(0.3, 0.62, place);
                let drop = min(h * 0.32, max(0.0, cy0 - 3.0 - (-h)));
                if drop < 6.0 {
                    continue;
                }
                let y1 = -h + drop;
                for s in [-1.0, 1.0] {
                    let top = [mid + s * a, hull.top_at(mid + s * a) + 1.5];
                    let side = [hull.edge_at(y1, s) - s * 1.5, y1];
                    if (side[0] - mid).abs() < clear_hw + 2.0 && y1 > cy0 - 2.0 {
                        continue;
                    }
                    let far = mid + s * (w + 9.0);
                    add(
                        vec![top, side],
                        vec![
                            top,
                            [top[0], -h - 9.0],
                            [far, -h - 9.0],
                            [far, side[1]],
                            side,
                        ],
                    );
                }
            }
        }
    }
    Panels { cuts }
}

/// What of a hull's panels is drawn, and where it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Skin {
    /// The panels, seams and rivets, ending at the hull's outline: the 2D
    /// drawing.
    Drawn,
    /// The same, with the panels and seams running on past the outline: a
    /// drawing to lay on the front of a solid, whose own edge ends it.
    Front,
    /// Only the panels and seams, running on past the outline: a drawing cut
    /// straight through a solid, which shows on its sides and back. With
    /// `round`, the solid is round about its axis, each height an ellipse,
    /// and a seam is drawn thinner where that solid's surface runs along
    /// the cut and would show the seam many times as wide.
    Through {
        /// Whether the solid is round.
        round: bool,
    },
}

/// How far a seam runs on past the outline.
const OVERRUN: f64 = 12.0;

/// A seam with each end run on by [`OVERRUN`] in the direction it ends in.
fn overrun(seam: &[P2]) -> Vec<P2> {
    let mut out = seam.to_vec();
    let n = seam.len();
    let beyond = |end: P2, before: P2| place(end, unit_of(before, end), 0.0, OVERRUN);
    out[0] = beyond(seam[0], seam[1]);
    out[n - 1] = beyond(seam[n - 1], seam[n - 2]);
    out
}

/// How wide a seam is.
const SEAM: f64 = 1.2;

/// How much of its width a seam running along the unit vector `along` keeps
/// at `p` on a round solid whose outline is `outline`: as much as makes it
/// as wide on the surface there as on a flat front, but never less than a
/// line can be drawn.
fn slimmed(outline: &[P2], p: P2, along: P2) -> f64 {
    // The middle and half-width of the outline at a height, if it is there.
    let span = |y: f64| {
        let n = outline.len();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in 0..n {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            if (a[1] > y) != (b[1] > y) {
                let x = a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                (lo, hi) = (min(lo, x), max(hi, x));
            }
        }
        (lo < hi).then_some(((lo + hi) / 2.0, (hi - lo) / 2.0))
    };
    let (Some((mid, r)), Some((_, above)), Some((_, below))) =
        (span(p[1]), span(p[1] - 1.0), span(p[1] + 1.0))
    else {
        return 1.0;
    };
    // The surface's normal there: outward by where the point lies on its
    // ellipse, and up or down by how the width changes with the height.
    let s = crate::kit::clamp((p[0] - mid) / r, -1.0, 1.0);
    let slope = -(below - above) / 2.0;
    let len = (1.0 + slope * slope).sqrt();
    let across = (-along[1] * s + along[0] * slope) / len;
    max(0.28, max(0.0, 1.0 - across * across).sqrt())
}

/// Draws the panels of a hull whose outline is `outline`, moved down by
/// `dy`: the tints at sizes that shade, the seams and rivets at the sizes
/// that show such detail.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    out: &mut Out,
    ctx: &Ctx,
    panels: &Panels,
    outline: &[P2],
    dy: f64,
    paint: &Material,
    metal: &Material,
    line: avatar_svg::Rgb,
    skin: Skin,
) {
    if panels.cuts.is_empty() {
        return;
    }
    let shift = |pts: &[P2]| pts.iter().map(|p| [p[0], p[1] + dy]).collect::<Vec<P2>>();
    let clip = (skin == Skin::Drawn)
        .then(|| clip_of(&line_path(&shift(outline), true)))
        .flatten();
    if ctx.shade {
        for c in panels.cuts.iter().filter(|c| c.tint != 0.0) {
            let fill = if c.tint > 0.0 { paint.lite } else { paint.dark };
            out.put(
                El::path(&poly_path(
                    &shift(&c.panel)
                        .iter()
                        .map(|p| crate::geom::cp(p[0], p[1], 0.0))
                        .collect::<Vec<_>>(),
                ))
                .class("rb-panel")
                .fill(fill)
                .opacity(0.3 + 0.25 * c.tint.abs())
                .clip(clip.clone()),
            );
        }
    }
    if !ctx.fine {
        return;
    }
    for c in &panels.cuts {
        if skin == (Skin::Through { round: true }) {
            // Short pieces, each with its own width. They meet without
            // overlapping, as the seam is a little see-through.
            for w in overrun(&c.seam).windows(2) {
                let u = unit_of(w[0], w[1]);
                let n = (hyp(w[1][0] - w[0][0], w[1][1] - w[0][1]) / 7.0).ceil() as u32;
                for i in 0..n {
                    let at = |k: u32| mix(w[0], w[1], f64::from(k) / f64::from(n));
                    let (a, b) = (at(i), at(i + 1));
                    let width = SEAM * slimmed(outline, mix(a, b, 0.5), u);
                    out.put(
                        El::path(&line_path(&shift(&[a, b]), false))
                            .stroke(line, width)
                            .opacity(0.8),
                    );
                }
            }
            continue;
        }
        let seam = if skin == Skin::Drawn {
            shift(&c.seam)
        } else {
            overrun(&shift(&c.seam))
        };
        out.put(
            El::path(&line_path(&seam, false))
                .stroke(line, SEAM)
                .round()
                .opacity(0.8)
                .clip(clip.clone()),
        );
        if !matches!(skin, Skin::Through { .. }) {
            rivets(out, ctx, &shift(&c.rivets), metal);
        }
    }
}
