//! The floor rule of a planted creature: one whose base is skinned to the
//! root bone alone, so its base stays on the floor while the body above it
//! moves, and whose limbs are chains of bones that may swing toward the
//! floor ([`FloorRule::Planted`]).
//!
//! After the layers of a pose are applied, in this order:
//!
//! 1. Squash is capped: each of the trunk bone's scale factors is held
//!    within [`PlantedFloor::squash`] of 1. A creature carried rigidly
//!    ([`PlantedFloor::rise`]) is then set down by the root on what it
//!    stands on.
//! 2. Limb chains are corrected in bone-index order of their root bones,
//!    each against its own point set ([`Chain::points`]): a chain any of
//!    whose points lies more than [`FLOOR_GIVE`] below the floor has its
//!    root bone turned about [`Chain::axis`], in the sense that lifts its
//!    tip, by the clearing end of a [`BISECTION_STEPS`]-step bisection over
//!    0° to [`CHAIN_TURN`]°. If the full turn does not clear, every bone of
//!    the chain takes its rest local rotation.
//! 3. Each moving part that keeps in contact with its host
//!    ([`PlantedFloor::contacts`]) comes forward if it is flush with its
//!    host's front and has turned, and has its turn scaled down until one
//!    of its contact pairs holds ([`Contact`]).
//! 4. The posed skin is checked whole ([`PlantedFloor::whole`]). If any
//!    vertex still lies more than [`FLOOR_GIVE`] below the floor, every
//!    bone's local transform is blended toward rest, the root's height
//!    kept, by the clearing end of a [`BISECTION_STEPS`]-step bisection on
//!    the blend factor. Rest raised by the root's height is floor-safe, so
//!    the blend always clears. A creature carried rigidly
//!    ([`PlantedFloor::rise`]) is raised by the root instead, by the depth
//!    of its lowest vertex.
//!
//! Each step reads only the pose at that time, so a correction depends on
//! nothing an earlier time did and the actor stays free of history.
//!
//! A point set gathers its vertices by the bones that weight them, and
//! each such group into cells, each group and cell with the box of its
//! vertices about every bone that weights them: since a vertex's weights
//! are at least 0 and sum to 1, its posed height is at least the lowest of
//! those boxes as their bones carry them, so a group or cell whose boxes
//! all stay above the floor is passed over without posing its vertices.
//! The answer is the one posing every vertex gives.

use super::actor::{Build, Slot, REST};
use super::math::{
    clamp, cross, length, lerp, m_apply, q_from_axis_angle, q_mul, q_slerp, scale, sub, Quat,
    IDENTITY, M4, V3,
};
use crate::model::{Bone, Part, Skin};

/// How far below the floor, in model units, a posed vertex may lie before
/// the rule moves it: half of the 0.002 model units a planted creature's
/// vertices may round to below the floor, so a pose the rule has cleared
/// stays within that bound however it is posed again.
pub const FLOOR_GIVE: f64 = 0.001;

/// The steps of each bisection the rule runs.
pub const BISECTION_STEPS: u32 = 24;

/// The largest turn, in degrees, a limb chain is given to clear the floor.
pub const CHAIN_TURN: f64 = 90.0;

/// The cells along each axis a point set's vertices that share their bones
/// are split into.
const CELLS: usize = 4;

/// How a creature is kept off the floor.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum FloorRule {
    /// The small robots' rule: a hand that would come close to the floor
    /// turns its arm forward, hover gear's exhaust shrinks toward its
    /// nozzle, and if any vertex would still go below the floor the root
    /// rises by the depth.
    Lift,
    /// A planted creature's rule; see the module documentation.
    Planted(PlantedFloor),
}

/// What a planted creature's floor rule measures with, made once when the
/// creature is built.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PlantedFloor {
    /// The trunk bone whose scale the squash cap holds.
    pub body: usize,
    /// How far each of the trunk bone's scale factors may stray from 1.
    pub squash: f64,
    /// The limb chains, in bone-index order of their root bones.
    pub chains: Vec<Chain>,
    /// Every vertex of every part, for the whole check.
    pub whole: PointSet,
    /// Every vertex no chain bone weights, which a creature carried rigidly
    /// stands on ([`PlantedFloor::rise`]); empty for any other.
    pub trunk: PointSet,
    /// The moving parts that keep in contact with their hosts, in
    /// bone-index order ([`Contact`]); empty for a creature whose parts
    /// are skinned to their hosts.
    pub contacts: Vec<Contact>,
    /// Whether the creature is carried rigidly, such as a Pixel critter: its
    /// pose is first set down by the root on what it stands on, at the
    /// height of the root's own lift (a hop's height, else the floor); after
    /// its chains are turned and its parts kept in contact, a pose that
    /// still crosses the floor is raised out of it rather than blended
    /// toward rest. So it rocks on its base and stands on whatever is
    /// lowest, where a blend would take its turns back.
    pub rise: bool,
}

impl PlantedFloor {
    /// The rule for a creature of `parts` on `bones` whose trunk bone is
    /// `body`, with these chains, sorted here by their root bones.
    pub fn new(
        parts: &[Part],
        bones: &[Bone],
        body: usize,
        squash: f64,
        chains: Vec<Chain>,
    ) -> Self {
        let mut chains = chains;
        chains.sort_by_key(|c| c.bones[0]);
        Self {
            body,
            squash,
            chains,
            whole: PointSet::new(parts, bones, |_| true),
            trunk: PointSet::default(),
            contacts: Vec::new(),
            rise: false,
        }
    }

    /// The same rule for a creature carried rigidly: keeping these moving
    /// parts in contact with their hosts, sorted here by their bones, and
    /// setting each pose down on its lowest vertex ([`PlantedFloor::rise`]).
    pub fn rigid(mut self, parts: &[Part], bones: &[Bone], contacts: Vec<Contact>) -> Self {
        let mut contacts = contacts;
        contacts.sort_by_key(|c| c.bone);
        let chained: Vec<usize> = self.chains.iter().flat_map(|c| c.bones.clone()).collect();
        self.trunk = PointSet::new(parts, bones, |w| {
            !w.iter().any(|(bone, _)| chained.contains(bone))
        });
        self.contacts = contacts;
        self.rise = true;
        self
    }
}

/// A moving part carried rigidly by its own bone, which keeps in contact
/// with the part it grows from: at least one of [`Contact::pairs`] keeps
/// its posed centres within [`Contact::reach`]. A pose that breaks every
/// pair has the part's turn scaled down, about its joint, until one pair
/// holds, by the clearing end of a [`BISECTION_STEPS`]-step bisection on
/// the share of the turn kept; with none of the turn kept the part sits on
/// its host as at rest, so the rule always holds.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Contact {
    /// The part's bone, whose turn the rule scales down.
    pub bone: usize,
    /// The bone its host rides: the parent of `bone`.
    pub host: usize,
    /// Points of the part and of its host at rest, in model space, two at
    /// a time: the centres of a voxel of the part and of a voxel of its
    /// host that share a face.
    pub pairs: Vec<[V3; 2]>,
    /// How far apart, in model units, a pair's posed points may lie.
    pub reach: f64,
    /// How far, in model units, the part comes forward (toward +z in its
    /// host's frame) once it has turned [`FLUSH_TURN`]° or more, and in
    /// proportion to the sine of half its turn below that: a part whose
    /// front is level with its host's then draws over the host where a
    /// turn in the drawing's plane takes it across. 0 for a part that stays
    /// in place.
    pub forward: f64,
    /// The largest turn, in degrees, the part may take: a larger one is
    /// scaled down to it before its contact is checked. A part with no
    /// joint cap opens a wedge at its root as it turns, which this keeps
    /// small; 180 for a part that may turn any way.
    pub most: f64,
}

/// The turn, in degrees, from which a part flush with its host's front
/// has come fully forward ([`Contact::forward`]).
pub const FLUSH_TURN: f64 = 12.0;

/// One limb's chain of bones, which the floor rule turns as a whole about
/// its root bone's joint.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Chain {
    /// The chain's bones, its root first.
    pub bones: Vec<usize>,
    /// The unit axis its root bone turns about, in the frame of the root
    /// bone's parent (at rest, model space), such that a positive turn
    /// lifts the tip: horizontal and square to the chain's rest direction
    /// from root to tip, or, when that direction's horizontal part is
    /// shorter than 1e-9 of its length, the model z axis, signed so the tip
    /// swings away from the mirror plane x = 0.
    pub axis: V3,
    /// The vertices the chain is checked by: every vertex any of its bones
    /// weights, each rest position once.
    pub points: PointSet,
}

impl Chain {
    /// The chain of `chain` (its root bone first) over a creature of
    /// `parts` on `bones`, whose tip rests at `tip` in model space.
    ///
    /// # Panics
    ///
    /// Panics when `chain` is empty or the tip is at the root's joint.
    pub fn new(parts: &[Part], bones: &[Bone], chain: Vec<usize>, tip: V3) -> Self {
        let root = bones[chain[0]].joint;
        let axis = lift_axis(root, tip);
        let points = PointSet::new(parts, bones, |w| w.iter().any(|(b, _)| chain.contains(b)));
        Self {
            bones: chain,
            axis,
            points,
        }
    }
}

/// The axis a chain from `root` to `tip` turns about to lift its tip; see
/// [`Chain::axis`].
///
/// # Panics
///
/// Panics when `tip` equals `root`.
pub fn lift_axis(root: V3, tip: V3) -> V3 {
    let d = sub(tip, root);
    let full = length(d);
    assert!(full > 0.0, "a chain's tip lies away from its root");
    let across = (d[0] * d[0] + d[2] * d[2]).sqrt();
    if across >= 1e-9 * full {
        // d × y: square to d and to the vertical. Turning d about it by a
        // small positive angle raises the tip by the angle times `across`.
        let a = cross(d, [0.0, 1.0, 0.0]);
        return scale(a, 1.0 / across).map(|v| v + 0.0);
    }
    // Straight up or down: turning about z moves the tip along x by
    // −d_y · sin(angle); away from the mirror plane is the side the root
    // lies on (+x on the plane itself).
    let out = if root[0] < 0.0 { -1.0 } else { 1.0 };
    let sense = if d[1] < 0.0 { out } else { -out };
    [0.0, 0.0, sense]
}

/// Vertices gathered for the floor checks; see the module documentation.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct PointSet {
    /// The points, gathered by the bones that weight them.
    pub groups: Vec<Group>,
}

/// The points of a [`PointSet`] that one set of bones weights, with the
/// boxes round all of them, so a pose looks at the cells only of a group
/// that might reach the floor.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Group {
    /// For each bone of the set: the bone, and the box, low corner then
    /// high corner, of the group's rest positions minus its joint.
    pub bones: Vec<(usize, [V3; 2])>,
    /// Whether every cell is convex ([`Cell::convex`]).
    pub convex: bool,
    /// The group's points split by where they lie at rest.
    pub cells: Vec<Cell>,
}

/// One cell of a [`Group`]: points sharing their bones and lying near one
/// another at rest.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Cell {
    /// Each point as its part index and its vertex index in that part.
    pub points: Vec<[u32; 2]>,
    /// For each bone some point gives a weight to: the bone, and the box,
    /// low corner then high corner, of the points' rest positions minus
    /// its joint.
    pub bones: Vec<(usize, [V3; 2])>,
    /// Whether every point's weights are at least 0 and sum to 1, so the
    /// boxes bound every posed point.
    pub convex: bool,
}

/// One vertex's bones and weights, and its rest position.
struct Weighted {
    at: [u32; 2],
    pulls: Vec<(usize, f64)>,
    rest: V3,
}

/// The bones and weights that pull vertex `v` of `part`, unused slots left
/// out.
fn pulls(part: &Part, v: usize) -> Vec<(usize, f64)> {
    match &part.skin {
        Skin::Rigid { bone } => vec![(*bone, 1.0)],
        Skin::Skinned { joints, weights } => joints[v]
            .iter()
            .zip(&weights[v])
            .filter(|(_, w)| **w != 0.0)
            .map(|(j, w)| (*j as usize, *w))
            .collect(),
    }
}

/// A cell of `points`, all weighted by the bones of `set`.
fn cell(points: &[Weighted], set: &[usize], bones: &[Bone]) -> Cell {
    let boxes = set
        .iter()
        .map(|&b| {
            let j = bones[b].joint;
            let (lo, hi) = bounds(points.iter().map(|w| sub(w.rest, j)));
            (b, [lo, hi])
        })
        .collect();
    let convex = points.iter().all(|w| {
        let sum: f64 = w.pulls.iter().map(|(_, x)| *x).sum();
        w.pulls.iter().all(|(_, x)| *x >= 0.0) && (sum - 1.0).abs() < 1e-12
    });
    Cell {
        points: points.iter().map(|w| w.at).collect(),
        bones: boxes,
        convex,
    }
}

/// Whether every box of `boxes`, carried by its bone, stays at or above
/// `under`.
fn above(boxes: &[(usize, [V3; 2])], world: &[M4], under: f64) -> bool {
    boxes
        .iter()
        .all(|(b, bx)| box_low(&world[*b], *bx) >= under)
}

impl PointSet {
    /// The vertices of `parts` whose bones and weights `keep` accepts, each
    /// rest position with its bones and weights once, gathered into cells.
    pub fn new(parts: &[Part], bones: &[Bone], keep: impl Fn(&[(usize, f64)]) -> bool) -> Self {
        let mut seen = std::collections::HashSet::new();
        // Points grouped by the bones that weight them, in first-seen order.
        let mut sets: Vec<(Vec<usize>, Vec<Weighted>)> = Vec::new();
        for (p, part) in parts.iter().enumerate() {
            for (v, rest) in part.mesh.positions.iter().enumerate() {
                let pulls = pulls(part, v);
                if !keep(&pulls) {
                    continue;
                }
                let key: Vec<u64> = rest
                    .iter()
                    .map(|x| x.to_bits())
                    .chain(pulls.iter().flat_map(|(b, w)| [*b as u64, w.to_bits()]))
                    .collect();
                if !seen.insert(key) {
                    continue;
                }
                let mut set: Vec<usize> = pulls.iter().map(|(b, _)| *b).collect();
                set.sort_unstable();
                let point = Weighted {
                    at: [p as u32, v as u32],
                    pulls,
                    rest: *rest,
                };
                match sets.iter_mut().find(|g| g.0 == set) {
                    Some(g) => g.1.push(point),
                    None => sets.push((set, vec![point])),
                }
            }
        }
        let mut groups = Vec::new();
        for (set, points) in sets {
            let whole = cell(&points, &set, bones);
            let (lo, hi) = bounds(points.iter().map(|w| w.rest));
            let index = |r: V3| -> [usize; 3] {
                [0, 1, 2].map(|k| {
                    let span = hi[k] - lo[k];
                    if span > 0.0 {
                        (((r[k] - lo[k]) / span * CELLS as f64) as usize).min(CELLS - 1)
                    } else {
                        0
                    }
                })
            };
            let mut split: Vec<([usize; 3], Vec<Weighted>)> = Vec::new();
            for w in points {
                let key = index(w.rest);
                match split.iter_mut().find(|c| c.0 == key) {
                    Some(c) => c.1.push(w),
                    None => split.push((key, vec![w])),
                }
            }
            groups.push(Group {
                bones: whole.bones,
                convex: whole.convex,
                cells: split
                    .iter()
                    .map(|(_, points)| cell(points, &set, bones))
                    .collect(),
            });
        }
        Self { groups }
    }

    /// The number of points.
    pub fn len(&self) -> usize {
        self.groups
            .iter()
            .flat_map(|g| &g.cells)
            .map(|c| c.points.len())
            .sum()
    }

    /// Whether the set holds no point.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether any point lies more than [`FLOOR_GIVE`] below the floor when
    /// the bones of `parts` on `bones` are posed by the model-space
    /// matrices `world`.
    pub fn crosses(&self, parts: &[Part], bones: &[Bone], world: &[M4]) -> bool {
        self.scan(parts, bones, world, -FLOOR_GIVE, true) < -FLOOR_GIVE
    }

    /// The lowest posed height of any point, when it is below `under`;
    /// otherwise some height at or above `under`. Groups and cells that
    /// cannot reach below `under` are passed over.
    pub fn lowest_below(&self, parts: &[Part], bones: &[Bone], world: &[M4], under: f64) -> f64 {
        self.scan(parts, bones, world, under, false)
    }

    /// [`Self::lowest_below`], stopping at the first point below `under`
    /// when `first` is set.
    fn scan(&self, parts: &[Part], bones: &[Bone], world: &[M4], under: f64, first: bool) -> f64 {
        let mut lowest = f64::INFINITY;
        for group in &self.groups {
            if group.convex && above(&group.bones, world, under) {
                continue;
            }
            for cell in &group.cells {
                if cell.convex && above(&cell.bones, world, under) {
                    continue;
                }
                for &[p, v] in &cell.points {
                    let part = &parts[p as usize];
                    let rest = part.mesh.positions[v as usize];
                    let y = posed_height(part, v as usize, rest, bones, world);
                    lowest = lowest.min(y);
                    if first && lowest < under {
                        return lowest;
                    }
                }
            }
        }
        lowest
    }
}

/// The posed height of vertex `v` of `part`, at rest position `rest`: the
/// sum over its bones of each weight times the height its bone carries it
/// to.
pub fn posed_height(part: &Part, v: usize, rest: V3, bones: &[Bone], world: &[M4]) -> f64 {
    let carry = |b: usize| {
        let l = sub(rest, bones[b].joint);
        let m = &world[b];
        m[1] * l[0] + m[5] * l[1] + m[9] * l[2] + m[13]
    };
    match &part.skin {
        Skin::Rigid { bone } => carry(*bone),
        Skin::Skinned { joints, weights } => {
            let mut y = 0.0;
            for (j, w) in joints[v].iter().zip(&weights[v]) {
                if *w != 0.0 {
                    y += w * carry(*j as usize);
                }
            }
            y
        }
    }
}

/// The low and high corners of a set of points; both infinite when empty.
fn bounds(points: impl Iterator<Item = V3>) -> (V3, V3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// The lowest height of a box relative to a bone's joint, carried by the
/// bone's matrix: a bound below every point in the box.
fn box_low(m: &M4, [lo, hi]: [V3; 2]) -> f64 {
    let pick = |a: f64, k: usize| (a * lo[k]).min(a * hi[k]);
    pick(m[1], 0) + pick(m[5], 1) + pick(m[9], 2) + m[13]
}

/// Applies a planted creature's floor rule to a built pose.
pub(super) fn constrain(floor: &PlantedFloor, b: &mut Build) {
    squash(floor, b);
    if floor.rise {
        set_down(floor, b);
    }
    for chain in &floor.chains {
        #[cfg(test)]
        tests::before_chain(chain, b);
        let _outcome = correct(chain, b);
        #[cfg(test)]
        tests::after_chain(chain, _outcome);
    }
    for contact in &floor.contacts {
        keep_contact(contact, b);
    }
    if floor.rise {
        raise_out(floor, b);
    } else {
        settle_whole(floor, b);
    }
}

/// Whether some pair of `contact` keeps its posed points within reach.
fn touches(contact: &Contact, b: &Build) -> bool {
    let bones = &b.robot.bones;
    let carry = |bone: usize, p: V3| m_apply(&b.world[bone], sub(p, bones[bone].joint));
    let reach = contact.reach * contact.reach;
    contact.pairs.iter().any(|[part, host]| {
        let d = sub(carry(contact.bone, *part), carry(contact.host, *host));
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] <= reach
    })
}

/// How far a part of `contact` turned by its local rotation `q` comes
/// forward; see [`Contact::forward`].
fn forward_push(contact: &Contact, q: Quat) -> f64 {
    if contact.forward <= 0.0 {
        return 0.0;
    }
    // The length of a unit quaternion's vector part is the sine of half
    // its turn.
    let half = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    let full = super::math::sin(0.5 * FLUSH_TURN * super::math::DEG);
    contact.forward * clamp(half / full, 0.0, 1.0)
}

/// Brings a turned flush part forward and scales a part's turn down until
/// it keeps in contact with its host; see [`Contact`].
fn keep_contact(contact: &Contact, b: &mut Build) {
    let bone = contact.bone;
    let posed = b.slots[bone];
    let apply = |b: &mut Build, f: f64| {
        let q = if f >= 1.0 {
            posed.q
        } else {
            q_slerp(IDENTITY, posed.q, f)
        };
        let push = forward_push(contact, q);
        let slot = Slot {
            q,
            t: [posed.t[0] * f, posed.t[1] * f, posed.t[2] * f + push],
            s: posed.s,
        };
        if slot.q != b.slots[bone].q || slot.t != b.slots[bone].t {
            b.slots[bone] = slot;
            b.update_from(bone);
        }
        touches(contact, b)
    };
    // A turn past the part's largest is first scaled down to it.
    let half = (posed.q[0] * posed.q[0] + posed.q[1] * posed.q[1] + posed.q[2] * posed.q[2]).sqrt();
    let mut limit = 1.0;
    if contact.most < 180.0 && half > 0.0 {
        let angle = 2.0 * avatar_svg::wild::math::atan2(half, posed.q[3].abs()) / super::math::DEG;
        if angle > contact.most {
            limit = contact.most / angle;
        }
    }
    if apply(b, limit) {
        return;
    }
    let (mut lo, mut hi) = (0.0, limit);
    for _ in 0..BISECTION_STEPS {
        let mid = 0.5 * (lo + hi);
        if apply(b, mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    apply(b, lo);
}

/// The lowest posed height of every point of `set`.
fn lowest_of(set: &PointSet, b: &Build) -> f64 {
    set.lowest_below(&b.robot.parts, &b.robot.bones, &b.world, f64::INFINITY)
}

/// Sets a rigidly carried creature down on what it stands on; see
/// [`PlantedFloor::rise`]. What it stands on is the lowest of its trunk
/// ([`PlantedFloor::trunk`]) and of each chain, a chain counting as no
/// lower than it hangs with its bones at rest: a part it stood on that a
/// pose lifts lets it down onto what is lowest next, while a part a pose
/// swings down does not lift it, but is turned back up by the chain step
/// if it crosses the floor. The root moves up or down until that lowest
/// point lies as high above the floor as the root's own lift before the
/// rule (a hop's height; 0 on the ground).
fn set_down(floor: &PlantedFloor, b: &mut Build) {
    let lift = b.slots[0].t[1];
    let mut support = lowest_of(&floor.trunk, b);
    for chain in &floor.chains {
        let posed = lowest_of(&chain.points, b);
        let saved: Vec<Slot> = chain.bones.iter().map(|&j| b.slots[j]).collect();
        for &j in &chain.bones {
            b.slots[j].q = IDENTITY;
            b.slots[j].t = [0.0; 3];
        }
        b.update_from(chain.bones[0]);
        let hanging = lowest_of(&chain.points, b);
        for (&j, slot) in chain.bones.iter().zip(saved) {
            b.slots[j] = slot;
        }
        b.update_from(chain.bones[0]);
        support = support.min(posed.max(hanging));
    }
    let shift = lift - support;
    if shift.abs() > RISE_ROUNDING {
        b.slots[0].t[1] += shift;
        b.update_from(0);
    }
}

/// Raises a rigidly carried creature by however far its lowest posed
/// vertex still lies below the floor once its chains are turned and its
/// parts kept in contact, beyond rounding.
fn raise_out(floor: &PlantedFloor, b: &mut Build) {
    let lowest = floor
        .whole
        .lowest_below(&b.robot.parts, &b.robot.bones, &b.world, -RISE_ROUNDING);
    if lowest < -RISE_ROUNDING {
        b.slots[0].t[1] -= lowest;
        b.update_from(0);
    }
}

/// How far, in model units, a rigidly carried creature's lowest vertex may
/// round away from its height before the root moves, as for the small
/// robots' rule: a chain of bone offsets summing to zero rounds to a few
/// 1e-17.
const RISE_ROUNDING: f64 = 1e-12;

/// Holds each of the trunk bone's scale factors within the squash cap.
fn squash(floor: &PlantedFloor, b: &mut Build) {
    let s = b.slots[floor.body].s;
    let held = s.map(|v| clamp(v, 1.0 - floor.squash, 1.0 + floor.squash));
    if held != s {
        b.slots[floor.body].s = held;
        b.update_from(floor.body);
    }
}

/// Whether a chain's points cross the floor in the pose built so far.
fn chain_crosses(chain: &Chain, b: &Build) -> bool {
    chain
        .points
        .crosses(&b.robot.parts, &b.robot.bones, &b.world)
}

/// What [`correct`] did to a chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outcome {
    /// Its points cleared the floor as posed.
    Clear,
    /// Its root bone turned by this many degrees.
    Turned(f64),
    /// The full turn did not clear: its bones took their rest rotations.
    Rest,
}

/// Turns a chain that crosses the floor until it clears; see the module
/// documentation.
fn correct(chain: &Chain, b: &mut Build) -> Outcome {
    if !chain_crosses(chain, b) {
        return Outcome::Clear;
    }
    let root = chain.bones[0];
    let q0 = b.slots[root].q;
    let turn = |b: &mut Build, degrees: f64| {
        let q = q_from_axis_angle(chain.axis, degrees * super::math::DEG);
        b.slots[root].q = q_mul(q, q0);
        b.update_from(root);
        !chain_crosses(chain, b)
    };
    if !turn(b, CHAIN_TURN) {
        for &bone in &chain.bones {
            b.slots[bone].q = IDENTITY;
        }
        b.update_from(root);
        return Outcome::Rest;
    }
    let (mut lo, mut hi) = (0.0, CHAIN_TURN);
    for _ in 0..BISECTION_STEPS {
        let mid = 0.5 * (lo + hi);
        if turn(b, mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    turn(b, hi);
    Outcome::Turned(hi)
}

/// Blends every bone toward rest, the root's height kept, until the whole
/// posed skin clears the floor; see the module documentation.
fn settle_whole(floor: &PlantedFloor, b: &mut Build) {
    let crosses = |b: &Build| {
        floor
            .whole
            .crosses(&b.robot.parts, &b.robot.bones, &b.world)
    };
    if !crosses(b) {
        return;
    }
    let posed: Vec<Slot> = b.slots.clone();
    let blend = |b: &mut Build, f: f64| {
        for (slot, from) in b.slots.iter_mut().zip(&posed) {
            *slot = toward_rest(from, f);
        }
        // The root keeps its height, so a creature in the air stays there.
        b.slots[0].t[1] = posed[0].t[1];
        b.update_from(0);
        !crosses(b)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..BISECTION_STEPS {
        let mid = 0.5 * (lo + hi);
        if blend(b, mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    blend(b, hi);
    #[cfg(test)]
    tests::after_whole(hi);
}

/// A bone's local offset from rest moved toward rest by `f`, 0 to 1.
fn toward_rest(slot: &Slot, f: f64) -> Slot {
    Slot {
        q: q_slerp(slot.q, REST.q, f),
        t: [0, 1, 2].map(|k| lerp(slot.t[k], REST.t[k], f)),
        s: [0, 1, 2].map(|k| lerp(slot.s[k], REST.s[k], f)),
    }
}

#[cfg(test)]
mod tests;
