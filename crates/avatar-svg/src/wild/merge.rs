//! Extremity-into-body merging: SDF smooth-min union + marching squares.
//!
//! TOG could never afford this: the body and every extremity become signed
//! distance fields, blended with a smooth minimum (metaball-style weld), and
//! the merged silhouette is re-extracted as ONE closed contour — "extract
//! all points, merge, respline" done properly. The weld radius k turns hard
//! grafts into organic fillets: an antenna stops being a layer on the body
//! and becomes body.

/// Precomputed polygon for SDF queries.
pub struct Poly {
    edges: Vec<Edge>,
}

struct Edge {
    x1: f64,
    y1: f64,
    y2: f64,
    ex: f64,
    ey: f64,
    denominator: f64,
}

impl Poly {
    /// Downsamples to every `step`-th point: SDF accuracy tolerates it and
    /// the grid loop is O(grid · edges).
    pub fn new(outline: &[(f64, f64)], step: usize) -> Self {
        let pts: Vec<(f64, f64)> = outline.iter().copied().step_by(step.max(1)).collect();
        let edges = pts
            .iter()
            .zip(pts.iter().cycle().skip(1))
            .map(|(&(x1, y1), &(x2, y2))| {
                let (ex, ey) = (x2 - x1, y2 - y1);
                Edge {
                    x1,
                    y1,
                    y2,
                    ex,
                    ey,
                    denominator: (ex * ex + ey * ey).max(1e-12),
                }
            })
            .collect();
        Poly { edges }
    }

    /// Signed distance: negative inside, positive outside.
    ///
    /// Inside is the NONZERO WINDING rule — the same rule SVG uses for fill
    /// and clip-path — not crossing parity. On self-crossing outlines
    /// (tension overshoot makes them, by design) the two disagree: parity
    /// declared the star-notch interior "inside" while the renderer clipped
    /// it, so faces were placed in regions the body never painted — and the
    /// checker, sharing this SDF, certified the faceless result. The
    /// renderer's rule is ground truth; the SDF must speak it.
    pub fn sdf(&self, x: f64, y: f64) -> f64 {
        let mut d2 = f64::MAX;
        let mut winding = 0i32;
        for &Edge {
            x1,
            y1,
            y2,
            ex,
            ey,
            denominator,
        } in &self.edges
        {
            // Distance to segment.
            let (px, py) = (x - x1, y - y1);
            let t = ((px * ex + py * ey) / denominator).clamp(0.0, 1.0);
            let (qx, qy) = (px - ex * t, py - ey * t);
            d2 = d2.min(qx * qx + qy * qy);
            // Winding accumulation (Sunday's algorithm).
            let cross = ex * py - ey * px;
            if y1 <= y && y2 > y && cross > 0.0 {
                winding += 1;
            } else if y2 <= y && y1 > y && cross < 0.0 {
                winding -= 1;
            }
        }
        let d = d2.sqrt();
        if winding != 0 {
            -d
        } else {
            d
        }
    }
}

/// Polynomial smooth minimum: fillet weld of two SDFs with radius `k`.
pub(super) fn smin(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b * (1.0 - h) + a * h - k * h * (1.0 - h)
}

/// Marching squares over the blended field: extracts the zero contour as
/// closed loops, returns the longest (the merged silhouette).
pub fn merged_outline(
    shapes: &[Poly],
    bbox: (f64, f64, f64, f64),
    weld: f64,
    resolution: usize,
) -> Vec<(f64, f64)> {
    let (min_x, min_y, max_x, max_y) = bbox;
    let pad = weld * 2.0 + 6.0;
    let (x0, y0) = (min_x - pad, min_y - pad);
    let (x1, y1) = (max_x + pad, max_y + pad);
    let n = resolution;
    let dx = (x1 - x0) / n as f64;
    let dy = (y1 - y0) / n as f64;

    // Sample the blended signed-distance field at every grid point.
    let mut field = vec![0.0_f64; (n + 1) * (n + 1)];
    for j in 0..=n {
        for i in 0..=n {
            let x = x0 + i as f64 * dx;
            let y = y0 + j as f64 * dy;
            let mut v = f64::MAX;
            for p in shapes {
                v = smin(v, p.sdf(x, y), weld);
            }
            field[j * (n + 1) + i] = v;
        }
    }
    let at = |i: usize, j: usize| field[j * (n + 1) + i];

    // Segment extraction (16-case, linear interpolation).
    let mut segs: Vec<Segment> = Vec::new();
    for j in 0..n {
        for i in 0..n {
            cell_segments(
                &mut segs,
                [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)],
                (x0 + i as f64 * dx, y0 + j as f64 * dy),
                (dx, dy),
                false,
            );
        }
    }

    // Chain segments into loops by endpoint proximity.
    let eps = (dx.min(dy)) * 0.5;
    let mut used = vec![false; segs.len()];
    let mut best_loop: Vec<(f64, f64)> = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        let mut chain = vec![segs[start].0, segs[start].1];
        used[start] = true;
        loop {
            let tail = *chain.last().unwrap();
            let best = nearest_unused(&segs, &used, tail, eps * eps);
            let extended = match best {
                Some((_, idx, head_end)) => {
                    chain.push(if head_end { segs[idx].1 } else { segs[idx].0 });
                    used[idx] = true;
                    true
                }
                None => false,
            };
            if !extended {
                break;
            }
            let head = chain[0];
            let tail = *chain.last().unwrap();
            let dx = head.0 - tail.0;
            let dy = head.1 - tail.1;
            if (dx * dx + dy * dy).sqrt() < eps {
                break; // closed
            }
        }
        // Strict `>` pins the tiebreak on equal length: the EARLIEST loop in
        // grid-scan order wins. Ports iterate the same order, so they select
        // the same loop.
        if chain.len() > best_loop.len() {
            best_loop = chain;
        }
    }

    // Respline: resample by arc length, then one smoothing pass (the raw
    // marching-squares contour carries grid stair noise).
    resample_smooth(&best_loop, 160)
}

/// One straight piece of a traced contour, between two cell-edge crossings.
type Segment = ((f64, f64), (f64, f64));

/// Appends the contour pieces crossing one grid cell. `v` holds the field at
/// the cell's corners in the order (x, y), (x + dx, y), (x, y + dy),
/// (x + dx, y + dy); `origin` is the corner (x, y) and `step` is (dx, dy).
///
/// In a saddle cell, where the two inside corners are diagonally opposite,
/// [`merged_outline`] always cuts off the corners (x + dx, y) and
/// (x, y + dy), which joins the inside corners on one diagonal and parts
/// them on the other. With `join_inside`, the cut always joins the two inside
/// corners, so a narrow neck of body stays connected whichever way the
/// diagonal runs.
fn cell_segments(
    segs: &mut Vec<Segment>,
    v: [f64; 4],
    origin: (f64, f64),
    step: (f64, f64),
    join_inside: bool,
) {
    let [v00, v10, v01, v11] = v;
    let (gx, gy) = origin;
    let (dx, dy) = step;
    let lerp = |a: f64, b: f64| a / (a - b);
    let mut pts_on_edges: Vec<(f64, f64)> = Vec::new();
    if (v00 < 0.0) != (v10 < 0.0) {
        pts_on_edges.push((gx + dx * lerp(v00, v10), gy));
    }
    if (v10 < 0.0) != (v11 < 0.0) {
        pts_on_edges.push((gx + dx, gy + dy * lerp(v10, v11)));
    }
    if (v01 < 0.0) != (v11 < 0.0) {
        pts_on_edges.push((gx + dx * lerp(v01, v11), gy + dy));
    }
    if (v00 < 0.0) != (v01 < 0.0) {
        pts_on_edges.push((gx, gy + dy * lerp(v00, v01)));
    }
    // 2 crossings = one segment; 4 = ambiguous saddle, pair them
    // arbitrarily (fine at this resolution for organic blobs).
    if pts_on_edges.len() == 2 {
        segs.push((pts_on_edges[0], pts_on_edges[1]));
    } else if pts_on_edges.len() == 4 {
        // The crossings run top, right, bottom, left. Pairing top with right
        // cuts off the corner (x + dx, y); when that corner is inside, the
        // other pairing joins it to the inside corner (x, y + dy) instead.
        if join_inside && v10 < 0.0 {
            segs.push((pts_on_edges[0], pts_on_edges[3]));
            segs.push((pts_on_edges[1], pts_on_edges[2]));
        } else {
            segs.push((pts_on_edges[0], pts_on_edges[1]));
            segs.push((pts_on_edges[2], pts_on_edges[3]));
        }
    }
}

/// The unused segment with an end nearest `tail`, closer than the square
/// root of `eps2`: its squared distance, its index, and whether its first
/// end is the near one.
///
/// The NEAREST candidate wins, with lowest index as the tiebreak, not
/// "first within eps". Both rules are deterministic, but at a saddle where
/// two segments qualify, first-by-index chains into an arbitrary branch
/// while nearest follows the contour. The tiebreak is pinned because the
/// JavaScript copy of this generator in `playground/web/index.html` must
/// chain identically: squared distances avoid a needless square root for
/// ordering.
fn nearest_unused(
    segs: &[Segment],
    used: &[bool],
    tail: (f64, f64),
    eps2: f64,
) -> Option<(f64, usize, bool)> {
    let mut best: Option<(f64, usize, bool)> = None;
    for (idx, seg) in segs.iter().enumerate() {
        if used[idx] {
            continue;
        }
        let dx0 = seg.0 .0 - tail.0;
        let dy0 = seg.0 .1 - tail.1;
        let dx1 = seg.1 .0 - tail.0;
        let dy1 = seg.1 .1 - tail.1;
        let d0 = dx0 * dx0 + dy0 * dy0;
        let d1 = dx1 * dx1 + dy1 * dy1;
        let (d, head_end) = if d0 <= d1 { (d0, true) } else { (d1, false) };
        if d < eps2 && best.map(|(bd, _, _)| d < bd).unwrap_or(true) {
            best = Some((d, idx, head_end));
        }
    }
    best
}

/// The merged silhouette as `creature.wild` version 3 draws it: the same
/// blended field and marching squares as [`merged_outline`], but
/// mirror-symmetric about the axis `x = 0` by construction.
///
/// [`merged_outline`] traces the whole grid, and two of its steps treat the
/// two sides differently. A saddle cell is split along one fixed diagonal,
/// which in the mirror-image cell is the other diagonal, so at each pair of
/// mirror-image saddles one side keeps a narrow neck of body and the other
/// cuts it: a limb welds to the body on one side, and on the other it comes
/// loose and is dropped with every loop but the longest. And the arc-length
/// resampling starts wherever the trace began, so the two sides are cut at
/// different places.
///
/// Here only the right half of the field (`x >= 0`) is sampled and traced,
/// on a grid with a column on the axis, and the silhouette is that half
/// followed by its mirror image. Every saddle joins its two inside corners,
/// so a limb that the field welds to the body stays welded on both sides.
///
/// `resolution` is the number of grid cells across the whole width and down
/// the height, as for [`merged_outline`], and must be even. Returns `None`
/// when no traced contour leaves the axis and comes back to it, so there is
/// no half silhouette to mirror.
pub fn merged_outline_mirrored(
    shapes: &[Poly],
    bbox: (f64, f64, f64, f64),
    weld: f64,
    resolution: usize,
) -> Option<Vec<(f64, f64)>> {
    let (min_x, min_y, max_x, max_y) = bbox;
    let pad = weld * 2.0 + 6.0;
    let half_width = (-min_x).max(max_x) + pad;
    let (y0, y1) = (min_y - pad, max_y + pad);
    let n = resolution;
    let columns = resolution / 2;
    let dx = half_width / columns as f64;
    let dy = (y1 - y0) / n as f64;

    // Sample the right half of the field, the axis column included. Column
    // `i` is at x = i * dx, so column 0 lies exactly on the axis.
    let stride = columns + 1;
    let mut field = vec![0.0_f64; stride * (n + 1)];
    for j in 0..=n {
        for i in 0..=columns {
            let x = i as f64 * dx;
            let y = y0 + j as f64 * dy;
            let mut v = f64::MAX;
            for p in shapes {
                v = smin(v, p.sdf(x, y), weld);
            }
            field[j * stride + i] = v;
        }
    }
    let half = trace_half(&field, columns, y0, (dx, dy))?;
    Some(mirror_resample_smooth(&half, 160))
}

/// The longest contour of a field sampled over the right half of the plane
/// that runs from the axis `x = 0` back to it: half of a silhouette that is
/// mirror-symmetric about the axis. `field` holds rows of `columns + 1`
/// samples, the first of each on the axis, `step` apart across and down, the
/// top row at height `y0`; it is negative inside. `None` when no contour
/// leaves the axis and comes back to it.
pub(super) fn trace_half(
    field: &[f64],
    columns: usize,
    y0: f64,
    step: (f64, f64),
) -> Option<Vec<(f64, f64)>> {
    let (dx, dy) = step;
    let stride = columns + 1;
    let n = field.len() / stride - 1;
    let at = |i: usize, j: usize| field[j * stride + i];
    let mut segs: Vec<Segment> = Vec::new();
    for j in 0..n {
        for i in 0..columns {
            cell_segments(
                &mut segs,
                [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)],
                (i as f64 * dx, y0 + j as f64 * dy),
                (dx, dy),
                true,
            );
        }
    }

    // Trace from each crossing of the axis until the contour reaches the
    // axis again. A crossing on the axis column's edges has x exactly 0, so
    // the test is exact. Each such half contour and its mirror image form
    // one closed loop, so the longest half gives the longest loop; as in
    // `merged_outline`, the earliest in grid-scan order wins a tie. A loop
    // entirely on one side, such as a limb that came loose, is left out,
    // because its mirror image would be a second loop.
    let on_axis = |p: (f64, f64)| p.0 == 0.0;
    let eps = dx.min(dy) * 0.5;
    let mut used = vec![false; segs.len()];
    let mut best_half: Option<Vec<(f64, f64)>> = None;
    for start in 0..segs.len() {
        let (a, b) = segs[start];
        let (head, next) = match (on_axis(a), on_axis(b)) {
            _ if used[start] => continue,
            (true, _) => (a, b),
            (false, true) => (b, a),
            (false, false) => continue,
        };
        used[start] = true;
        let mut chain = vec![head, next];
        let reached_axis = loop {
            let tail = *chain.last().unwrap();
            if on_axis(tail) {
                break true;
            }
            match nearest_unused(&segs, &used, tail, eps * eps) {
                Some((_, idx, head_end)) => {
                    chain.push(if head_end { segs[idx].1 } else { segs[idx].0 });
                    used[idx] = true;
                }
                None => break false,
            }
        };
        if reached_axis
            && best_half
                .as_ref()
                .is_none_or(|best| chain.len() > best.len())
        {
            best_half = Some(chain);
        }
    }
    best_half
}

/// Resamples a half silhouette, which runs from the axis `x = 0` back to it,
/// and smooths it as [`resample_smooth`] does a whole loop, then appends its
/// mirror image. The result has `target` points (an even number), and each
/// point on the left is exactly the mirror image of one on the right.
pub(super) fn mirror_resample_smooth(half: &[(f64, f64)], target: usize) -> Vec<(f64, f64)> {
    let k = target / 2;
    let n = half.len();
    let mut cum = Vec::with_capacity(n);
    let mut total = 0.0;
    cum.push(0.0);
    for pair in half.windows(2) {
        let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
        total += (dx * dx + dy * dy).sqrt();
        cum.push(total);
    }
    // Points 0 and k lie on the axis; 1 to k - 1 run down the right side.
    let mut pts = Vec::with_capacity(k + 1);
    for s in 0..=k {
        let d = total * s as f64 / k as f64;
        let idx = cum
            .partition_point(|&c| c <= d)
            .saturating_sub(1)
            .min(n - 2);
        let seg_len = (cum[idx + 1] - cum[idx]).max(1e-12);
        let t = (d - cum[idx]) / seg_len;
        let (a, b) = (half[idx], half[idx + 1]);
        pts.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    pts[0].0 = 0.0;
    pts[k].0 = 0.0;
    // The same two 3-tap passes, with each end's missing neighbour taken
    // from the mirror image, so an end stays exactly on the axis.
    let mirror = |p: (f64, f64)| (-p.0, p.1);
    for _ in 0..2 {
        let prev = pts.clone();
        for i in 0..=k {
            let a = if i == 0 { mirror(prev[1]) } else { prev[i - 1] };
            let c = if i == k {
                mirror(prev[k - 1])
            } else {
                prev[i + 1]
            };
            let b = prev[i];
            pts[i] = (
                b.0 * 0.5 + (a.0 + c.0) * 0.25,
                b.1 * 0.5 + (a.1 + c.1) * 0.25,
            );
        }
    }
    let mut out = pts.clone();
    out.extend(pts[1..k].iter().rev().map(|&p| mirror(p)));
    out
}

/// Even arc-length resampling + neighbor smoothing.
fn resample_smooth(pts: &[(f64, f64)], target: usize) -> Vec<(f64, f64)> {
    if pts.len() < 8 {
        return pts.to_vec();
    }
    let mut total = 0.0;
    let n = pts.len();
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0);
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        total += (dx * dx + dy * dy).sqrt();
        cum.push(total);
    }
    let mut out = Vec::with_capacity(target);
    for k in 0..target {
        let d = total * k as f64 / target as f64;
        let idx = cum
            .partition_point(|&c| c <= d)
            .saturating_sub(1)
            .min(n - 1);
        let seg_len = (cum[idx + 1] - cum[idx]).max(1e-12);
        let t = (d - cum[idx]) / seg_len;
        let a = pts[idx];
        let b = pts[(idx + 1) % n];
        out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    // Light circular smoothing: two 3-tap passes.
    for _ in 0..2 {
        let prev = out.clone();
        let m = prev.len();
        for i in 0..m {
            let a = prev[(i + m - 1) % m];
            let b = prev[i];
            let c = prev[(i + 1) % m];
            out[i] = (
                b.0 * 0.5 + (a.0 + c.0) * 0.25,
                b.1 * 0.5 + (a.1 + c.1) * 0.25,
            );
        }
    }
    out
}
