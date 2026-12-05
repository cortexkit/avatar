//! The union of overlapping filled rings as one ring: the outline a body
//! with welded discs and lobes is inflated from.
//!
//! Each ring's edges are split where they cross another ring's, each
//! crossing worked out once and shared by both edges; the pieces that lie
//! inside no other ring are the union's outline, and are joined end to end
//! into loops. Only the exact operations are used, so the union is the
//! same everywhere.

use std::collections::HashMap;

/// A ring's signed area, positive when it winds counter-clockwise with x
/// right and y up (clockwise on a y-down canvas).
pub(super) fn signed_area(ring: &[[f64; 2]]) -> f64 {
    let mut twice = 0.0;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        twice += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * twice
}

/// `ring` with repeated points dropped and wound with a positive signed
/// area.
pub(super) fn wound(ring: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = ring.to_vec();
    out.dedup();
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    if signed_area(&out) < 0.0 {
        out.reverse();
    }
    out
}

/// Whether `p` lies inside `ring` by the even-odd rule.
fn inside(ring: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a[1] <= p[1]) != (b[1] <= p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if x > p[0] {
                odd = !odd;
            }
        }
    }
    odd
}

fn bounds(ring: &[[f64; 2]]) -> [f64; 4] {
    ring.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        },
    )
}

fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// The crossings on one edge: each one's parameter along the edge and its
/// point, shared with the edge it crosses.
type Crossings = Vec<(f64, [f64; 2])>;

fn key(p: [f64; 2]) -> [u64; 2] {
    [(p[0] + 0.0).to_bits(), (p[1] + 0.0).to_bits()]
}

/// The union of `rings`, each wound with a positive signed area: the
/// outline of the largest loop the union has. `None` when the pieces do
/// not join into loops, as where two rings share a stretch of edge.
pub(super) fn union(rings: &[Vec<[f64; 2]>]) -> Option<Vec<[f64; 2]>> {
    let rings: Vec<&Vec<[f64; 2]>> = rings.iter().filter(|r| r.len() >= 3).collect();
    match rings.len() {
        0 => return None,
        1 => return Some(rings[0].clone()),
        _ => {}
    }
    let boxes: Vec<[f64; 4]> = rings.iter().map(|r| bounds(r)).collect();
    // The crossings on each edge: its parameter and the shared point.
    let mut splits: Vec<Vec<Crossings>> = rings.iter().map(|r| vec![Vec::new(); r.len()]).collect();
    for r in 0..rings.len() {
        for s in r + 1..rings.len() {
            if !meet(boxes[r], boxes[s]) {
                continue;
            }
            let (a, b) = (rings[r], rings[s]);
            for i in 0..a.len() {
                let (p, p1) = (a[i], a[(i + 1) % a.len()]);
                let d = [p1[0] - p[0], p1[1] - p[1]];
                let eb = [
                    p[0].min(p1[0]),
                    p[1].min(p1[1]),
                    p[0].max(p1[0]),
                    p[1].max(p1[1]),
                ];
                if !meet(eb, boxes[s]) {
                    continue;
                }
                for j in 0..b.len() {
                    let (q, q1) = (b[j], b[(j + 1) % b.len()]);
                    let e = [q1[0] - q[0], q1[1] - q[1]];
                    let denom = d[0] * e[1] - d[1] * e[0];
                    if denom == 0.0 {
                        continue;
                    }
                    let w = [q[0] - p[0], q[1] - p[1]];
                    let t = (w[0] * e[1] - w[1] * e[0]) / denom;
                    let u = (w[0] * d[1] - w[1] * d[0]) / denom;
                    if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 {
                        let point = [p[0] + t * d[0], p[1] + t * d[1]];
                        splits[r][i].push((t, point));
                        splits[s][j].push((u, point));
                    }
                }
            }
        }
    }
    // The pieces of every edge outside every other ring.
    let mut pieces: Vec<([f64; 2], [f64; 2])> = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        for (i, list) in splits[r].iter_mut().enumerate() {
            list.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut points = vec![ring[i]];
            points.extend(list.iter().map(|x| x.1));
            points.push(ring[(i + 1) % ring.len()]);
            for w in points.windows(2) {
                if w[0] == w[1] {
                    continue;
                }
                let mid = [0.5 * (w[0][0] + w[1][0]), 0.5 * (w[0][1] + w[1][1])];
                let covered = rings
                    .iter()
                    .enumerate()
                    .any(|(s, other)| s != r && inside(other, mid));
                if !covered {
                    pieces.push((w[0], w[1]));
                }
            }
        }
    }
    // Join the pieces end to end.
    let mut from: HashMap<[u64; 2], Vec<usize>> = HashMap::new();
    for (k, (a, _)) in pieces.iter().enumerate() {
        from.entry(key(*a)).or_default().push(k);
    }
    let mut used = vec![false; pieces.len()];
    let mut best: Option<(f64, Vec<[f64; 2]>)> = None;
    for start in 0..pieces.len() {
        if used[start] {
            continue;
        }
        let mut loop_points = Vec::new();
        let mut k = start;
        loop {
            used[k] = true;
            loop_points.push(pieces[k].0);
            let end = pieces[k].1;
            if end == pieces[start].0 {
                break;
            }
            let next = from
                .get(&key(end))
                .and_then(|list| list.iter().copied().find(|&n| !used[n]))?;
            k = next;
        }
        let area = signed_area(&loop_points);
        if best.as_ref().is_none_or(|(b, _)| area > *b) {
            best = Some((area, loop_points));
        }
    }
    best.filter(|(a, _)| *a > 0.0).map(|(_, ring)| ring)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64) -> Vec<[f64; 2]> {
        vec![[x, y], [x + s, y], [x + s, y + s], [x, y + s]]
    }

    /// Two overlapping squares join into one outline with their summed
    /// area less the overlap.
    #[test]
    fn two_squares_join() {
        let u = union(&[square(0.0, 0.0, 10.0), square(5.0, 5.0, 10.0)]).expect("a union");
        assert_eq!(u.len(), 8);
        assert!((signed_area(&u) - 175.0).abs() < 1e-9);
    }

    /// A ring wholly inside another adds nothing.
    #[test]
    fn a_ring_inside_another_adds_nothing() {
        let u = union(&[square(0.0, 0.0, 10.0), square(2.0, 2.0, 3.0)]).expect("a union");
        assert!((signed_area(&u) - 100.0).abs() < 1e-9);
    }
}
