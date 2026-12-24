//! Which part lies in front of which. The drawing draws the parts behind the
//! body one over the other, and where two cross, the later one hides the
//! earlier. In depth they all grow out of the middle of the body, so a thick
//! limb would hide a thin leaf that is drawn on it. Here the parts are moved
//! apart, as far as each can go without leaving the body or coming out
//! through its front.

use avatar_wild_plus::layout::DrawOrder;

use super::{perched, BEHIND_FRONT, HIDES};
use crate::inflated::front::Front;
use crate::mesh::Mesh;
use crate::wild_plus::shapes::{Built, Context, CONTACT};

/// How far apart the places are at which two parts are compared, in canvas
/// units.
const GRID: f64 = 2.0;

/// How far in front of the earlier part the later one lies where they cross.
const CLEAR: f64 = 0.4;

/// The farthest a part is moved for this, in canvas units.
const FARTHEST: f64 = 16.0;

/// The parts drawn as one group: a part, or a mirrored pair, whose two sides
/// move together.
struct Group {
    parts: Vec<usize>,
    bounds: [f64; 4],
    front: Front,
    /// How far the group's parts can be moved back and how far forward. They
    /// must still touch the body, and stay behind the body's front where that
    /// hides them.
    room: [f64; 2],
}

fn meshes(built: &Built) -> impl Iterator<Item = &Mesh> {
    let shapes = built.pieces.iter().map(|p| &p.solid.mesh);
    shapes.chain(built.eye.iter().map(|e| &e.solid.mesh))
}

impl Group {
    fn new(cx: &Context, all: &[Built], parts: Vec<usize>) -> Self {
        let own = || parts.iter().flat_map(|&i| meshes(&all[i]));
        let mut b = [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY];
        let mut room = [0.0_f64; 2];
        let mut hidden = f64::INFINITY;
        for p in own().flat_map(|m| &m.positions) {
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ];
            let q = [p[0], p[1]];
            let (Some(front), Some(back)) = (cx.body.at(q), cx.back.at(q)) else {
                continue;
            };
            room[0] = room[0].max(p[2] + back - CONTACT);
            room[1] = room[1].max(front - CONTACT - p[2]);
            if front > HIDES {
                hidden = hidden.min(front - BEHIND_FRONT - p[2]);
            }
        }
        if b[0] > b[2] {
            b = [0.0; 4];
        }
        // A crest whose pieces each stand on their own place stays there.
        if perched(&cx.layout.parts()[all[parts[0]].layout]) {
            room = [0.0; 2];
        }
        let mut front = Front::new(b);
        own().for_each(|m| front.add(m));
        Self {
            parts,
            bounds: b,
            front,
            room: [
                room[0].min(FARTHEST),
                room[1].min(hidden).clamp(0.0, FARTHEST),
            ],
        }
    }
}

/// How far `later`, moved by `z[1]`, must come forward to lie in front of
/// `earlier`, moved by `z[0]`, wherever the drawing shows them cross.
fn need(cx: &Context, earlier: &Group, later: &Group, z: [f64; 2]) -> f64 {
    let (a, b) = (earlier.bounds, later.bounds);
    let from = [a[0].max(b[0]), a[1].max(b[1])];
    let to = [a[2].min(b[2]), a[3].min(b[3])];
    let steps = [0, 1].map(|k| ((to[k] - from[k]) / GRID).floor());
    if steps[0] < 0.0 || steps[1] < 0.0 {
        return 0.0;
    }
    let mut most = 0.0_f64;
    for j in 0..=steps[1] as usize {
        for i in 0..=steps[0] as usize {
            let p = [from[0] + GRID * i as f64, from[1] + GRID * j as f64];
            let (Some(low), Some(high)) = (earlier.front.at(p), later.front.at(p)) else {
                continue;
            };
            if cx.body.at(p).is_none() {
                most = most.max(low + z[0] + CLEAR - high - z[1]);
            }
        }
    }
    most
}

/// Moves the parts drawn behind the body until each lies in front of those
/// drawn before it.
pub(in crate::wild_plus) fn order(cx: &Context, all: &mut [Built]) {
    let mut groups = Vec::new();
    for wanted in [DrawOrder::Back, DrawOrder::Behind] {
        let mut k = 0;
        while k < all.len() {
            let pair = |i: usize| cx.layout.parts()[all[i].layout].pair;
            let mut parts = vec![k];
            while k + 1 < all.len() && pair(k + 1) == pair(k) {
                k += 1;
                parts.push(k);
            }
            k += 1;
            if all[parts[0]].order == wanted {
                groups.push(Group::new(cx, all, parts));
            }
        }
    }
    let mut z = vec![0.0; groups.len()];
    // The earlier parts go back first, the last of them first.
    for i in (0..groups.len()).rev() {
        let back = (i + 1..groups.len())
            .map(|j| need(cx, &groups[i], &groups[j], [0.0, z[j]]))
            .fold(0.0, f64::max);
        z[i] = -back.min(groups[i].room[0]);
    }
    // Where one could not go back far enough, those over it come forward.
    for j in 0..groups.len() {
        let forward = (0..j)
            .map(|i| need(cx, &groups[i], &groups[j], [z[i], z[j]]))
            .fold(0.0, f64::max);
        z[j] += forward.min((groups[j].room[1] - z[j]).max(0.0));
    }
    for (group, z) in groups.iter().zip(z).filter(|(_, z)| *z != 0.0) {
        for &i in &group.parts {
            let built = &mut all[i];
            let shapes = built.pieces.iter_mut().map(|p| &mut p.solid.mesh);
            for mesh in shapes.chain(built.eye.iter_mut().map(|e| &mut e.solid.mesh)) {
                mesh.positions.iter_mut().for_each(|p| p[2] += z);
            }
            built.spine3.iter_mut().for_each(|p| p[2] += z);
        }
    }
}
