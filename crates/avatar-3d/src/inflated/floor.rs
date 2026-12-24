//! The floor: where a body is cut flat to stand on it, and solids cut
//! where they reach below it.

use std::collections::HashMap;

use crate::mesh::{Mesh, Region, Solid};

/// The least share of the outline's width the cut's filled spans must add
/// up to.
pub const CUT_SPAN: f64 = 0.3;

/// The cut's height above the outline's lowest point, over its height,
/// when no candidate line is wide enough: a body that tapers to a point
/// stands on a small round foot.
pub const CUT_FALLBACK: f64 = 0.05;

/// How near the floor, in canvas units, a vertex of a solid cut there by
/// [`clip_floor`] is moved onto it.
pub const FLOOR_SNAP: f64 = 0.05;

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

/// `solid` with everything below the floor at canvas height `cut` (y
/// greater than it) cut away and the opening closed by a flat cap facing
/// down, +y on the canvas, as a body's base is; `None` when nothing of it
/// stands above the floor. The cap is a fan about its middle. Where its
/// middle does not see all of its rim, as in the bow a bent toe leaves, a
/// fan would fold, and the cap is cut into triangles from its corners
/// inwards. The new vertices along the cut and the cap's are flagged rough,
/// as a seam the smoothness checks leave out. A vertex within
/// [`FLOOR_SNAP`] of the floor is moved onto it. The result's
/// textured-front flags are worked out afresh: a triangle is tagged when
/// its projection's signed area, (b − a) × (c − a) in canvas coordinates,
/// is positive.
pub fn clip_floor(solid: &Solid, cut: f64) -> Option<Solid> {
    let m = &solid.mesh;
    if m.positions.iter().all(|p| p[1] <= cut) {
        return Some(solid.clone());
    }
    if m.positions.iter().all(|p| p[1] >= cut) {
        return None;
    }
    let mut out = Mesh {
        positions: Vec::new(),
        normals: Vec::new(),
        projection: Vec::new(),
        triangles: Vec::new(),
        textured_front: Vec::new(),
        pixel_finish: None,
        knit: None,
    };
    let mut rough = Vec::new();
    let push = |out: &mut Mesh, rough: &mut Vec<bool>, p: [f64; 3], n: [f64; 3], r: bool| {
        out.positions.push(p);
        out.normals.push(n);
        out.projection.push([p[0], p[1]]);
        rough.push(r);
        (out.positions.len() - 1) as u32
    };
    // A vertex within a hair of the floor is moved onto it, so that no cut
    // falls so close to a vertex that it leaves a sliver.
    let on_floor = |y: f64| (y - cut).abs() < FLOOR_SNAP;
    let kept: Vec<Option<u32>> = (0..m.positions.len())
        .map(|i| {
            let p = m.positions[i];
            (p[1] <= cut || on_floor(p[1])).then(|| {
                let y = if on_floor(p[1]) { cut } else { p[1] };
                let r = solid.rough[i] || on_floor(p[1]);
                push(&mut out, &mut rough, [p[0], y, p[2]], m.normals[i], r)
            })
        })
        .collect();
    // The vertex where edge (inside a, outside b) meets the floor, one per
    // edge so that both its triangles share it; a vertex already on the
    // floor is its own.
    let mut cuts: HashMap<(u32, u32), u32> = HashMap::new();
    let mut crossing = |out: &mut Mesh, rough: &mut Vec<bool>, a: u32, b: u32| -> u32 {
        if let Some(v) = kept[a as usize].filter(|v| out.positions[*v as usize][1] == cut) {
            return v;
        }
        let key = (a.min(b), a.max(b));
        if let Some(v) = cuts.get(&key) {
            return *v;
        }
        let (pa, pb) = (m.positions[a as usize], m.positions[b as usize]);
        let (na, nb) = (m.normals[a as usize], m.normals[b as usize]);
        let t = (cut - pa[1]) / (pb[1] - pa[1]);
        let p = [
            pa[0] + t * (pb[0] - pa[0]),
            cut,
            pa[2] + t * (pb[2] - pa[2]),
        ];
        let n = [0, 1, 2].map(|k| na[k] + t * (nb[k] - na[k]));
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let v = push(out, rough, p.map(|v| v + 0.0), n.map(|v| v / l + 0.0), true);
        cuts.insert(key, v);
        v
    };
    // A triangle two of whose corners became one point on the floor is
    // dropped: its neighbours close round it.
    let keep = |out: &mut Mesh, t: [u32; 3]| {
        if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
            out.triangles.push(t);
        }
    };
    // Each clipped triangle's edge along the floor, in its winding.
    let mut rim: Vec<(u32, u32)> = Vec::new();
    for t in &m.triangles {
        let inside = t.map(|v| kept[v as usize].is_some());
        let kept_at = |v: u32| kept[v as usize].expect("an inside vertex is kept");
        match inside.iter().filter(|i| **i).count() {
            3 => keep(&mut out, t.map(kept_at)),
            1 => {
                let k = inside
                    .iter()
                    .position(|i| *i)
                    .expect("one corner is inside");
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let ab = crossing(&mut out, &mut rough, a, b);
                let ac = crossing(&mut out, &mut rough, a, c);
                keep(&mut out, [kept_at(a), ab, ac]);
                if ab != ac {
                    rim.push((ab, ac));
                }
            }
            2 => {
                let k = inside
                    .iter()
                    .position(|i| !*i)
                    .expect("one corner is outside");
                let (c, a, b) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let bc = crossing(&mut out, &mut rough, b, c);
                let ca = crossing(&mut out, &mut rough, a, c);
                keep(&mut out, [kept_at(a), kept_at(b), bc]);
                keep(&mut out, [kept_at(a), bc, ca]);
                if bc != ca {
                    rim.push((bc, ca));
                }
            }
            _ => {}
        }
    }
    // Close each loop of the rim by a fan from its centre, each rim vertex
    // copied to face down.
    let down = [0.0, 1.0, 0.0];
    let mut next: HashMap<u32, u32> = rim.iter().copied().collect();
    let mut starts: Vec<u32> = rim.iter().map(|e| e.0).collect();
    starts.sort_unstable();
    for start in starts {
        if !next.contains_key(&start) {
            continue;
        }
        let mut ring = vec![start];
        let mut v = start;
        while let Some(w) = next.remove(&v) {
            if w == start {
                break;
            }
            ring.push(w);
            v = w;
        }
        let n = ring.len() as f64;
        let mut centre = [0.0, cut, 0.0];
        for v in &ring {
            let p = out.positions[*v as usize];
            centre[0] += p[0] / n;
            centre[2] += p[2] / n;
        }
        let rim: Vec<[f64; 2]> = ring
            .iter()
            .map(|v| {
                let p = out.positions[*v as usize];
                [p[2], p[0]]
            })
            .collect();
        if let Some(ears) = ears(&rim, [centre[2], centre[0]]) {
            let copies: Vec<u32> = ring
                .iter()
                .map(|v| {
                    let p = out.positions[*v as usize];
                    push(&mut out, &mut rough, p, down, true)
                })
                .collect();
            out.triangles
                .extend(ears.iter().map(|t| t.map(|k| copies[k])));
            continue;
        }
        let middle = push(&mut out, &mut rough, centre.map(|v| v + 0.0), down, true);
        let copies: Vec<u32> = ring
            .iter()
            .map(|v| {
                let p = out.positions[*v as usize];
                push(&mut out, &mut rough, p, down, true)
            })
            .collect();
        for k in 0..copies.len() {
            let (u, w) = (copies[k], copies[(k + 1) % copies.len()]);
            out.triangles.push([middle, w, u]);
        }
    }
    out.textured_front = out
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| out.positions[v as usize]);
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0
        })
        .collect();
    Some(Solid { mesh: out, rough })
}

/// The triangles that fill the closed line `rim`, by the indices of their
/// corners, when a fan about `middle` would fold over itself; `None` when the
/// fan is sound. The line runs clockwise, as the caller's cap does.
fn ears(rim: &[[f64; 2]], middle: [f64; 2]) -> Option<Vec<[usize; 3]>> {
    let area = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let n = rim.len();
    if n < 4 || (0..n).all(|k| area(middle, rim[(k + 1) % n], rim[k]) >= 0.0) {
        return None;
    }
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while left.len() > 3 {
        let m = left.len();
        let corner = |k: usize| [left[(k + 1) % m], left[k], left[(k + m - 1) % m]];
        let is_ear = |k: &usize| {
            let t = corner(*k);
            let [a, b, c] = t.map(|i| rim[i]);
            area(a, b, c) > 0.0
                && left.iter().filter(|i| !t.contains(i)).all(|&i| {
                    let p = rim[i];
                    area(a, b, p) < 0.0 || area(b, c, p) < 0.0 || area(c, a, p) < 0.0
                })
        };
        // A line that crosses itself may have no ear left; its widest corner
        // is cut then.
        let wide = |k: &usize| {
            let [a, b, c] = corner(*k).map(|i| rim[i]);
            area(a, b, c)
        };
        let k = (0..m)
            .find(is_ear)
            .or_else(|| (0..m).max_by(|a, b| wide(a).total_cmp(&wide(b))))?;
        out.push(corner(k));
        left.remove(k);
    }
    out.push([left[2], left[1], left[0]]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bow is filled without a fold: its triangles all turn one way and
    /// have its area.
    #[test]
    fn a_bow_is_filled_from_its_corners() {
        let rim = [
            [0.0, 0.0],
            [0.0, 10.0],
            [10.0, 10.0],
            [10.0, 8.0],
            [2.0, 8.0],
            [2.0, 0.0],
        ];
        let middle = [4.0, 6.0];
        let ears = ears(&rim, middle).expect("a fan would fold");
        let area = |t: &[usize; 3]| {
            let [a, b, c] = t.map(|k: usize| rim[k]);
            0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]))
        };
        assert_eq!(ears.len(), 4);
        assert!(ears.iter().all(|t| area(t) > 0.0));
        assert!((ears.iter().map(area).sum::<f64>() - 36.0).abs() < 1e-9);
    }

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
