//! Tubes swept along a 2D spine and tilted toward or away from the viewer
//! about their root.

use avatar_svg::wild::math;

use super::edges::segment_distance;
use super::floor::clip_floor;
use crate::mesh::{spine_tube, Mesh, MeshError, Solid, SpineTube};

/// A tube to sweep along a spine in the canvas plane (canvas units, y
/// down) and tilt about its root.
#[derive(Clone, Copy, Debug)]
pub struct Sweep<'a> {
    /// Points along the tube's middle, from its root to its tip.
    pub spine: &'a [[f64; 2]],
    /// The tube's half-width at each spine point.
    pub half_widths: &'a [f64],
    /// The tube's depth over its width.
    pub thickness: f64,
    /// Points round the tube.
    pub segments: u32,
    /// The tilt toward the viewer, in radians: the tip comes forward for a
    /// positive angle.
    pub angle: f64,
    /// The depth along z of the tube's middle at its root.
    pub root_z: f64,
    /// The canvas y of the floor: whatever of the tube reaches below it is
    /// cut away ([`clip_floor`]).
    pub floor: f64,
}

/// A tube [`sweep`] made.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Swept {
    /// The tube, set at its root depth, tilted, and cut at the floor where
    /// it reaches below it.
    pub solid: Solid,
    /// The unit direction from the spine's root to its tip in the plane.
    pub direction: [f64; 2],
    /// How far the tube's middle comes forward per canvas unit along
    /// `direction`, from the root toward the tip: the tangent of the angle.
    pub tilt: f64,
}

/// The line a tilted tube turns about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hinge {
    /// The point of the plane the line goes through, where the tube's middle
    /// lies at [`Sweep::root_z`].
    pub at: [f64; 2],
    /// The unit direction in the plane, square to the line, in which the
    /// tube's middle comes forward for a positive angle.
    pub direction: [f64; 2],
}

/// Sweeps the tube `sweep` describes: along its spine stretched from the
/// root by 1/cos of its angle, so that tilted it spans the spine seen from
/// the front, then tilted rigidly by the angle about the line through the
/// root across the spine's direction ([`tilt`]) with its root's middle at
/// `root_z`, then cut at the floor. `None` when nothing of the tilted tube
/// stands above the floor.
pub fn sweep(sweep: &Sweep) -> Result<Option<Swept>, MeshError> {
    sweep_about(sweep, &Hinge::of(sweep.spine))
}

impl Hinge {
    /// The hinge of a tube that turns about its own root: the line across
    /// the direction from the first point of `spine` to its last.
    pub fn of(spine: &[[f64; 2]]) -> Self {
        let root = spine[0];
        let tip = spine[spine.len() - 1];
        let d = [tip[0] - root[0], tip[1] - root[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let direction = if l > 0.0 {
            [d[0] / l, d[1] / l]
        } else {
            [0.0, 1.0]
        };
        Self {
            at: root,
            direction,
        }
    }

    /// How far the plane point `p` lies from the hinge along its direction.
    pub fn along(&self, p: [f64; 2]) -> f64 {
        (p[0] - self.at[0]) * self.direction[0] + (p[1] - self.at[1]) * self.direction[1]
    }
}

/// [`sweep`] about a hinge of its own, for the tubes of one limb, which tilt
/// together: a fork's prongs with its stem, and a stem that reaches back
/// into the body behind the place it turns about.
pub fn sweep_about(sweep: &Sweep, hinge: &Hinge) -> Result<Option<Swept>, MeshError> {
    let spine = sweep.spine;
    let (root, direction) = (hinge.at, hinge.direction);
    let stretch = 1.0 / math::cos(sweep.angle);
    let stretched: Vec<[f64; 2]> = spine
        .iter()
        .map(|p| {
            let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
            let extra = along * (stretch - 1.0);
            [p[0] + direction[0] * extra, p[1] + direction[1] * extra]
        })
        .collect();
    let mut solid = spine_tube(&SpineTube {
        spine: &stretched,
        half_widths: sweep.half_widths,
        thickness: sweep.thickness,
        segments: sweep.segments,
    })?;
    tilt(&mut solid.mesh, root, direction, sweep.angle, sweep.root_z);
    let Some(solid) = clip_floor(&solid, sweep.floor) else {
        return Ok(None);
    };
    Ok(Some(Swept {
        solid,
        direction,
        tilt: math::tan(sweep.angle),
    }))
}

/// Tilts a tube rigidly by `angle` radians toward the viewer about the line
/// through `root` across `direction` in the plane, then sets it `root_z`
/// deep: a point `along` units along the tube from the root and z deep
/// moves to `along·cos − z·sin` along it and `along·sin + z·cos` deep. Its
/// normals turn with it, and its projection coordinates follow its
/// positions.
pub fn tilt(mesh: &mut Mesh, root: [f64; 2], direction: [f64; 2], angle: f64, root_z: f64) {
    let (s, c) = (math::sin(angle), math::cos(angle));
    for p in &mut mesh.positions {
        let along = (p[0] - root[0]) * direction[0] + (p[1] - root[1]) * direction[1];
        let (a, z) = (along * c - p[2] * s, along * s + p[2] * c);
        *p = [
            p[0] + direction[0] * (a - along),
            p[1] + direction[1] * (a - along),
            z + root_z,
        ]
        .map(|v| v + 0.0);
    }
    for n in &mut mesh.normals {
        let along = n[0] * direction[0] + n[1] * direction[1];
        let (a, z) = (along * c - n[2] * s, along * s + n[2] * c);
        *n = [
            n[0] + direction[0] * (a - along),
            n[1] + direction[1] * (a - along),
            z,
        ]
        .map(|v| v + 0.0);
    }
    for (q, p) in mesh.projection.iter_mut().zip(&mesh.positions) {
        *q = [p[0], p[1]];
    }
}

/// The points of a spine a tube needs: the fewest between which its two
/// edges run straight within `slack` of where all the points have them, but
/// at least `least` stretches of about equal length, so that the tube still
/// bends smoothly when its bones turn.
///
/// Where the spine bends more tightly than the tube is wide, the
/// cross-sections would cross on the inside of the bend. The drawing has no
/// edge of its own there: its side is cut off where it folds over itself. So
/// the inside gives way first ([`curbed`]), and points whose cross-sections
/// still cross their neighbours' are left out.
///
/// Returns the spine and the half-width at each of its points. It starts and
/// ends where the one given does.
pub fn thin_spine(
    spine: &[[f64; 2]],
    half_widths: &[f64],
    slack: f64,
    least: usize,
) -> (Vec<[f64; 2]>, Vec<f64>) {
    let (spine, half_widths) = curbed(spine, half_widths);
    thinned(&spine, &half_widths, slack, least)
}

/// [`thin_spine`] for a spine whose sharp bends the caller has already taken
/// care of.
pub(crate) fn thinned(
    spine: &[[f64; 2]],
    half_widths: &[f64],
    slack: f64,
    least: usize,
) -> (Vec<[f64; 2]>, Vec<f64>) {
    let n = spine.len();
    let mut along = vec![0.0];
    for w in spine.windows(2) {
        along.push(along[along.len() - 1] + apart(w[0], w[1]));
    }
    let edges: Vec<[[f64; 2]; 2]> = (0..n)
        .map(|k| {
            let ([x, y], p, w) = (across(spine, k), spine[k], half_widths[k]);
            [[p[0] + w * x, p[1] + w * y], [p[0] - w * x, p[1] - w * y]]
        })
        .collect();
    let longest = 1.01 * along[n - 1] / least.max(1) as f64;
    // Halve every stretch that strays too far or is too long, at the point
    // that strays most or lies nearest to its middle.
    let mut keep = vec![false; n];
    (keep[0], keep[n - 1]) = (true, true);
    let mut open = vec![(0, n - 1)];
    while let Some((a, b)) = open.pop() {
        if b - a < 2 {
            continue;
        }
        let stray = |k: usize| {
            let off =
                |side: usize| segment_distance(edges[k][side], edges[a][side], edges[b][side]);
            off(0).max(off(1))
        };
        let middle = 0.5 * (along[a] + along[b]);
        let worst = (a + 1..b).max_by(|&i, &j| stray(i).total_cmp(&stray(j)));
        let nearest = (a + 1..b).min_by(|&i, &j| {
            let off = |k: usize| (along[k] - middle).abs();
            off(i).total_cmp(&off(j))
        });
        let split = match worst {
            Some(k) if stray(k) > slack => Some(k),
            _ if along[b] - along[a] > longest => nearest,
            _ => None,
        };
        if let Some(k) = split {
            keep[k] = true;
            open.extend([(a, k), (k, b)]);
        }
    }
    let (mut points, mut widths): (Vec<[f64; 2]>, Vec<f64>) = (0..n)
        .filter(|&k| keep[k])
        .map(|k| (spine[k], half_widths[k]))
        .unzip();
    while points.len() > 2 {
        let Some(k) = crossed(&points, &widths) else {
            break;
        };
        points.remove(k);
        widths.remove(k);
    }
    (points, widths)
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    (d[0] * d[0] + d[1] * d[1]).sqrt()
}

/// The unit direction of the spine from its point `k` to the next.
fn step(spine: &[[f64; 2]], k: usize) -> [f64; 2] {
    let (a, b) = (spine[k], spine[k + 1]);
    let l = apart(a, b).max(1e-12);
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
}

/// The unit direction across the spine at its point `k`: its direction
/// there, halfway between those of the steps to either side, turned from
/// (x, y) to (-y, x).
fn across(spine: &[[f64; 2]], k: usize) -> [f64; 2] {
    let last = spine.len() - 2;
    let (a, b) = (step(spine, k.saturating_sub(1)), step(spine, k.min(last)));
    let l = apart([-a[0], -a[1]], b).max(1e-12);
    [-(a[1] + b[1]) / l, (a[0] + b[0]) / l]
}

/// The spine and half-widths of a tube whose side on the inside of a sharp
/// bend comes no nearer to the middle the bend turns about than a quarter of
/// the way: there the tube gets narrower from that side alone, so its middle
/// moves outwards and the outside of the bend stays where it was.
fn curbed(spine: &[[f64; 2]], half_widths: &[f64]) -> (Vec<[f64; 2]>, Vec<f64>) {
    const LEAST: f64 = 0.25;
    let n = spine.len();
    // How much of each point's half-width its inside loses, negative where
    // the bend turns the other way.
    let sharp: Vec<f64> = (0..n)
        .map(|k| {
            if k == 0 || k + 1 == n {
                return 0.0;
            }
            let (a, b) = (step(spine, k - 1), step(spine, k));
            let turn = math::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
            let way = 0.5 * (apart(spine[k - 1], spine[k]) + apart(spine[k], spine[k + 1]));
            let over = half_widths[k] - (1.0 - LEAST) * way / turn.abs().max(1e-9);
            turn.signum() * over.clamp(0.0, 0.8 * half_widths[k])
        })
        .collect();
    if sharp.iter().all(|l| *l == 0.0) {
        return (spine.to_vec(), half_widths.to_vec());
    }
    // The points beside one that gives way give way as much, and those
    // beyond them less and less.
    let mut lost: Vec<f64> = (0..n)
        .map(|k| {
            sharp[k.saturating_sub(2)..(k + 3).min(n)]
                .iter()
                .fold(
                    0.0,
                    |most: f64, l| if l.abs() > most.abs() { *l } else { most },
                )
        })
        .collect();
    (lost[0], lost[n - 1]) = (0.0, 0.0);
    for _ in 0..3 {
        let before = lost.clone();
        for k in 1..n - 1 {
            lost[k] = 0.5 * before[k] + 0.25 * (before[k - 1] + before[k + 1]);
        }
    }
    (0..n)
        .map(|k| {
            // A spine that turns by a positive angle has its inside on the
            // side `across` points to.
            let ([x, y], p, w) = (across(spine, k), spine[k], half_widths[k]);
            let out = 0.5 * lost[k].clamp(-0.8 * w, 0.8 * w);
            ([p[0] - x * out, p[1] - y * out], w - out.abs())
        })
        .unzip()
}

/// The first point of a spine that must go because its cross-section
/// crosses a neighbour's, with a little room to spare for a tube stretched
/// by its tilt, or because the spine turns too sharply there.
fn crossed(spine: &[[f64; 2]], half_widths: &[f64]) -> Option<usize> {
    /// The least way a side of the tube goes on over the way its middle
    /// does.
    const ROOM: f64 = 0.12;
    let n = spine.len();
    let inner = |k: usize| if k + 2 < n { k + 1 } else { k.max(1) };
    for k in 0..n - 1 {
        let (d, l) = (step(spine, k), apart(spine[k], spine[k + 1]));
        if k > 0 {
            let before = step(spine, k - 1);
            if before[0] * d[0] + before[1] * d[1] <= ROOM {
                return Some(k);
            }
        }
        let (a, b) = (across(spine, k), across(spine, k + 1));
        for side in [1.0, -1.0] {
            // How far the edge goes along the stretch.
            let edge = |t: [f64; 2], w: f64| side * w * (t[0] * d[0] + t[1] * d[1]);
            let way = l + edge(b, half_widths[k + 1]) - edge(a, half_widths[k]);
            if way <= ROOM * l {
                return Some(inner(k));
            }
        }
    }
    None
}

/// The solids `solids` as one: a limb made of several tubes that run into
/// one another. Each stays closed in itself.
pub fn joined(solids: Vec<Solid>) -> Option<Solid> {
    let mut solids = solids.into_iter();
    let mut out = solids.next()?;
    for solid in solids {
        let first = out.mesh.positions.len() as u32;
        let mesh = solid.mesh;
        out.mesh.positions.extend(mesh.positions);
        out.mesh.normals.extend(mesh.normals);
        out.mesh.projection.extend(mesh.projection);
        out.mesh
            .triangles
            .extend(mesh.triangles.iter().map(|t| t.map(|v| v + first)));
        out.mesh.textured_front.extend(mesh.textured_front);
        out.rough.extend(solid.rough);
    }
    Some(out)
}
