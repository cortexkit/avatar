//! The sewn-on parts, each built from its 2D form and set in depth by where
//! it is sewn on, how it leans and how the 2D layers it.
//!
//! - **Tubes** (ears, arms, wings, legs, tentacles, tails, horns, antlers
//!   and their tines, eye stalks) are swept along their 2D spines with
//!   their 2D half-widths across and a depth their kind's roundness gives
//!   ([`tube`]); a horn, a nub, a unicorn horn or a crest's spine ends in a
//!   point, so it is a cone. Felt fins (a frill's, a plate's, a sprout's
//!   leaves, a felt inner ear) are the same sweeps made thin.
//! - **Rounds**: a muzzle, a pig's snout, a bill and a knitted belly are
//!   stuffed bumps rising from the surface they are sewn on; a foot is a
//!   stub reaching forward under the body, its sole to the viewer; an eye
//!   ball, an eye bump and a pompom are balls.
//! - **Felt** cut to an outline (a patch, a pad, a toe bean) is a thin
//!   layer lying on what it is sewn to; a beak is a cone rising from the
//!   face over its outline; a joint button is a thin disc on its arm.
//!   These layers and the stuffed bumps are meshed finely enough, and laid
//!   just over the highest of the surface near each vertex, that the
//!   surface they are sewn on never shows through them.
//! - **Yarn** shown as itself (an antenna's or a sprout's stalk, a tuft's
//!   loops) is a thin tube along its strands.
//!
//! Each tube's spine keeps its 2D x and y; its z starts from where it is
//! sewn on and leans by its depth trait. Where the 2D draws it over the
//! piece it is sewn to, it lies on that piece's front wherever it crosses
//! the piece's outline; where the 2D draws a piece over it, it stays behind
//! that piece's front; and where the face's ink lies over it, it stays
//! behind the face piece's front, so nothing but the face's own surfaces
//! covers the face. A long arm that would reach below the floor runs
//! forward along it instead, so it rests on the floor in front of the toy
//! and keeps its length rather than sinking in, and whatever else reaches
//! below the floor is pressed onto it.
//!
//! A version 4 toy's parts grew: a tube's half-widths swell and end in a
//! point, a blunt end or a ball, and a round has the outline the 2D cuts it
//! to instead of an ellipse. They are built by the same rules, on the piece
//! as it is bent, at the place the 2D moves each part to as a whole, and
//! with as many columns as each one's size asks for ([`super::grown`]).

use avatar_knitted_toys::layout::{
    ArmKind, Bounds, CrownKind, EarKind, Form, Host, LegKind, Material as ToyMaterial, Part,
    PartKind, PatchKind, Placement, Side, SnoutKind, TailKind,
};
use avatar_svg::wild::math;

use super::depth::Depth;
use super::grown;
use super::pieces::Section;
use super::rings::{
    add, columns, cross, dot, ellipse_perimeter, loop_of, scale, sub, surface, unit, Ring, Shape,
};
use super::Space;
use crate::inflated::front::{back_of, Front};
use crate::mesh::{Mesh, MeshError};

/// How far, in canvas units, a felt layer stands out of the surface it is
/// sewn on.
pub const FELT_OUT: f64 = 0.5;

/// How far, in canvas units, a felt layer sinks into the surface it is sewn
/// on.
pub const FELT_IN: f64 = 0.6;

/// A felt fin's thickness, in canvas units.
pub const FIN: f64 = 0.9;

/// How far a tube drawn behind a piece stays behind its front, over the
/// tube's depth.
const UNDER: f64 = 1.08;

/// How far, in canvas units, the rim of a stuffed round (a snout, a bill, a
/// knitted belly) lies inside the surface it rises from, so the two never
/// lie on one another.
const BUMP_SINK: f64 = 0.15;

/// How far, in canvas units, past a tube's own round a piece it keeps
/// behind holds it back.
const BEHIND_MARGIN: f64 = 1.0;

/// The steepest a tube's spine is made to climb or dive in depth to meet
/// a bound, over its length.
const EASE: f64 = 0.7;

/// How steeply a grown tube may climb from its root to lie over what the 2D
/// draws under it, over its length.
const CLIMB: f64 = 4.0;

/// A tube's least half-width and depth, in canvas units.
const LEAST: f64 = 0.35;

/// The half-width of a grown tube's tip, in canvas units, up to which it ends
/// in a point.
const FINEST_TIP: f64 = 0.6;

/// The front and back of a mesh in toy space seen along z.
pub(super) struct Heights {
    front: Front,
    back: Front,
    /// The z of the rim of the surface's front-view silhouette, for a
    /// piece: its middle plane, where its front and back meet.
    rim: Option<f64>,
}

impl Heights {
    pub fn of(mesh: &Mesh, bounds: [f64; 4]) -> Self {
        let mut front = Front::new(bounds);
        front.add(mesh);
        Self {
            front,
            back: back_of(mesh, bounds),
            rim: None,
        }
    }

    /// The heights of a piece whose silhouette's rim lies at z `rim`.
    pub fn of_piece(mesh: &Mesh, bounds: [f64; 4], rim: f64) -> Self {
        Self {
            rim: Some(rim),
            ..Self::of(mesh, bounds)
        }
    }

    /// The rim's z, for a piece.
    pub fn rim(&self) -> Option<f64> {
        self.rim
    }

    /// The front's z at toy-space point `p`.
    pub fn front(&self, p: [f64; 2]) -> Option<f64> {
        self.front.at(p)
    }

    /// The back's z at toy-space point `p`.
    pub fn back(&self, p: [f64; 2]) -> Option<f64> {
        self.back.at(p).map(|z| -z)
    }
}

/// Where the face's ink lies on the canvas, on a grid of whole canvas
/// units: every mood's face at its resting mouth, as drawn and blinking,
/// and the neutral face talking.
pub(super) struct Ink {
    pub cells: Vec<bool>,
    pub edge: usize,
}

impl Ink {
    /// Whether canvas point (x, y) lies on or next to ink.
    pub fn at(&self, x: f64, y: f64) -> bool {
        let (i, j) = (x.floor(), y.floor());
        if i < 0.0 || j < 0.0 || i >= self.edge as f64 || j >= self.edge as f64 {
            return false;
        }
        self.cells[j as usize * self.edge + i as usize]
    }
}

/// A piece as the parts see it.
pub(super) struct PieceSeen {
    pub heights: Heights,
    pub section: Section,
    /// The widest half-width.
    pub widest: f64,
    pub draw_order: usize,
}

/// What every part is built with.
pub(super) struct Ctx<'a> {
    pub space: Space,
    pub depth: &'a Depth,
    pub parts: &'a [Part],
    pub pieces: Vec<PieceSeen>,
    pub face_piece: usize,
    pub ink: &'a Ink,
    /// The box each mounted eye's ink lies in, with the eye's side.
    pub eye_ink: &'a [(Side, Bounds)],
    /// The 3D row height in canvas units.
    pub row_height: f64,
    /// The most canvas units between columns round a tube's widest round.
    pub column_step: f64,
    /// Keep every `stride`-th spine point of a tube.
    pub stride: usize,
    /// The most canvas units between a sewn-on layer's rounds, and between
    /// its columns round its rim.
    pub layer_step: f64,
    /// For a grown toy, how far a round part's sides may cut inside the
    /// circle they stand for ([`grown::columns_round`]).
    pub slack: Option<f64>,
}

/// How a knitted part's rows fall, for its yarn.
#[derive(Clone, Debug)]
pub(super) struct KnitRows {
    /// The half-width of the round each 3D row lies on, from where the
    /// knitting starts.
    pub radii: Vec<f64>,
    /// The share of the part's length on the canvas at which each 3D row
    /// lies, for a tube of a grown toy; `None` where the rows share the length
    /// evenly.
    pub shares: Option<Vec<f64>>,
}

/// A part as built, in toy space.
pub(super) struct Built {
    pub mesh: Mesh,
    /// Its spine from where it is sewn on to its tip: a tube's, or a
    /// round's centre alone.
    pub spine: Vec<[f64; 3]>,
    /// Its rows, when it is knitted.
    pub rows: Option<KnitRows>,
    /// Its front and back, when another part is sewn on it.
    pub heights: Option<Heights>,
}

/// How a tube ends.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tip {
    Round,
    Point,
}

/// How deep a tube is across its spine.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Deep {
    /// Its half-width times this.
    Ratio(f64),
    /// This many canvas units, from its root to its tip.
    Thick(f64, f64),
}

/// Where a tube's spine lies in depth.
struct Placing<'a> {
    /// The spine's z at arclength `s` from the root, before the layering.
    z_at: &'a dyn Fn(f64) -> f64,
    /// What it lies on beyond `free` from its root, `sink` of its depth
    /// sunk in.
    over: Vec<&'a Heights>,
    free: f64,
    sink: f64,
    /// What it stays behind.
    under: Vec<&'a Heights>,
    /// Whether to keep clear of the face's ink. A grown toy's part that lies
    /// over a piece doesn't: its arms and fins end near the face more often,
    /// and one that went under the surface there would be lost from sight.
    /// The 2D draws the face over it, and so the part carries what little ink
    /// falls on it (see [`super::KnittedToysExtension::face_surfaces`]).
    clear_ink: bool,
    deep: Deep,
    tip: Tip,
    /// What it does where it reaches the floor.
    floor: Floor,
    /// For a grown ear of felt or its lining, what it is draped over.
    drape: Option<Drape<'a>>,
}

/// How a tube lies on a surface.
#[derive(Clone, Copy)]
struct Drape<'a> {
    on: &'a Heights,
    lies: Lies,
}

#[derive(Clone, Copy)]
enum Lies {
    /// On it all over, as thick up to its rim, as a felt lining is: this far,
    /// in canvas units, its front stands out.
    Felt(f64),
    /// On it all over and rounded, as a knitted lining is.
    Knitted(f64),
    /// Standing free, as a leaf of felt does, and bent forward over the
    /// surface where that would cut through it, by this many canvas units at
    /// most. Down a flank as steep as a wall it would be drawn out into a band
    /// otherwise; there the little that overlaps the wall goes into it.
    Wrapped(f64),
}

/// What a tube does where it reaches the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Floor {
    /// Whatever reaches below the floor is pressed onto it.
    Press,
    /// A stretch reaching below the floor runs forward along it, so a long
    /// arm rests on the floor in front of the toy rather than sinking in.
    Run,
    /// It stands on the floor: pressed onto it, and, when its lowest point
    /// ends a little above it ([`SETTLE`]), lowered onto it.
    Settle,
}

/// How far above the floor, in canvas units, a leg's lowest point may end
/// and still be lowered onto it.
const SETTLE: f64 = 2.0;

fn canvas_normal(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt();
    if l > 0.0 {
        (-dy / l, dx / l)
    } else {
        (1.0, 0.0)
    }
}

/// The spine `spine` with `widths`, every `stride`-th point kept (the
/// first and last always), with points closer than a hundredth of a unit
/// to the one kept before dropped.
fn thin(spine: &[(f64, f64)], widths: &[f64], stride: usize) -> (Vec<(f64, f64)>, Vec<f64>) {
    let n = spine.len();
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut ws: Vec<f64> = Vec::new();
    for i in 0..n {
        if i % stride.max(1) != 0 && i != n - 1 {
            continue;
        }
        if let Some(&last) = out.last() {
            let (dx, dy) = (spine[i].0 - last.0, spine[i].1 - last.1);
            if dx * dx + dy * dy < 1e-4 {
                continue;
            }
        }
        out.push(spine[i]);
        ws.push(widths[i.min(widths.len() - 1)]);
    }
    (out, ws)
}

/// The radius of the circle through three points, infinite when they lie
/// on a line.
fn circumradius(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let (ab, bc, ca) = (sub(b, a), sub(c, b), sub(a, c));
    let n = cross(ab, sub(c, a));
    let area2 = dot(n, n).sqrt();
    if area2 <= 1e-12 {
        return f64::INFINITY;
    }
    (dot(ab, ab).sqrt() * dot(bc, bc).sqrt() * dot(ca, ca).sqrt()) / (2.0 * area2)
}

/// Lowers what ends a little above the floor onto it: when the lowest ring
/// point lies above the floor by no more than [`SETTLE`], every point below
/// `band` is stretched down, keeping its order, so the lowest lands on the
/// floor.
fn settle(rings: &mut [Ring], band: f64) {
    let low = lowest(rings);
    if low <= 0.0 || low > SETTLE {
        return;
    }
    let band = band.max(2.0 * SETTLE);
    let press = |y: &mut f64| {
        if *y < band {
            *y = band * (*y - low) / (band - low) + 0.0;
        }
    };
    for r in rings {
        match &mut r.shape {
            Shape::Pole(p) => press(&mut p[1]),
            Shape::Loop(ps) => ps.iter_mut().for_each(|p| press(&mut p[1])),
        }
    }
}

fn lowest(rings: &[Ring]) -> f64 {
    rings
        .iter()
        .flat_map(|r| match &r.shape {
            Shape::Pole(p) => vec![p[1]],
            Shape::Loop(ps) => ps.iter().map(|p| p[1]).collect(),
        })
        .fold(f64::INFINITY, f64::min)
}

/// Lowers what reaches below the floor onto it: every ring point below
/// `band` above the floor is pressed into the band, keeping its order, so
/// the lowest point lands on the floor. Nothing changes when nothing
/// reaches below it.
fn onto_floor(rings: &mut [Ring], band: f64) {
    let low = lowest(rings);
    if low >= 0.0 {
        return;
    }
    let band = band.max(1.0);
    let press = |y: &mut f64| {
        if *y < band {
            *y = band * (*y - low) / (band - low) + 0.0;
        }
    };
    for r in rings {
        match &mut r.shape {
            Shape::Pole(p) => press(&mut p[1]),
            Shape::Loop(ps) => ps.iter_mut().for_each(|p| press(&mut p[1])),
        }
    }
}

/// A tube's spine, canvas points from where it is sewn on to its tip, and
/// its half-width at each.
type Spine = (Vec<(f64, f64)>, Vec<f64>);

/// The 2D form's spine and half-widths, for a tube or strand.
fn spine_of(part: &Part) -> Option<Spine> {
    match &part.form {
        Form::Tube { spine, half_widths } => Some((spine.clone(), half_widths.clone())),
        Form::Strand { spine, half_width } => Some((spine.clone(), vec![*half_width; spine.len()])),
        _ => None,
    }
}

impl Ctx<'_> {
    /// The front of `heights` a sewn-on layer is laid over at canvas point
    /// (x, y): the highest within half a layer step of it, so the flat
    /// triangles between the layer's vertices stay over the surface's
    /// own, which may rise between them.
    fn lifted(&self, heights: &Heights, x: f64, y: f64) -> Option<f64> {
        let s = 0.5 * self.layer_step;
        [(0.0, 0.0), (-s, 0.0), (s, 0.0), (0.0, -s), (0.0, s)]
            .iter()
            .filter_map(|(dx, dy)| heights.front(self.toy(x + dx, y + dy)))
            .reduce(f64::max)
    }

    /// The fronts of the patches on the pieces that the 2D draws before
    /// `part`, which a grown toy's part lies over as it does over the piece: a
    /// heart on a belly, a paw resting on it.
    fn patches_under<'b>(&self, part: &Part, built: &'b [Option<Built>]) -> Vec<&'b Heights> {
        if self.slack.is_none() {
            return Vec::new();
        }
        self.parts
            .iter()
            .zip(built)
            .filter(|(p, _)| {
                p.draw_order < part.draw_order
                    && matches!(p.host, Host::Piece(_))
                    && matches!(p.kind, PartKind::Patch(_))
            })
            .filter_map(|(_, b)| b.as_ref().and_then(|b| b.heights.as_ref()))
            .collect()
    }

    /// Lays the rounds `rings` of a tube with the columns `table` over a
    /// surface.
    fn lay(&self, rings: &mut [Ring], table: &[[f64; 2]], drape: &Drape) {
        let place = |p: &mut [f64; 3], c: f64, middle: f64| {
            let [x, y] = self.space.canvas(*p);
            // Where the tube reaches past the surface it goes on as deep as
            // it was.
            let Some(under) = drape.on.front([p[0], p[1]]) else {
                return;
            };
            let over = self.lifted(drape.on, x, y).unwrap_or(under).max(under);
            let (share, out) = match drape.lies {
                Lies::Wrapped(most) => {
                    let forward = if c > 0.0 {
                        over + FELT_OUT - middle
                    } else {
                        under - FELT_IN - p[2]
                    };
                    p[2] += forward.clamp(0.0, most);
                    return;
                }
                Lies::Felt(out) => ((4.0 * c).min(1.0), out),
                Lies::Knitted(out) => (c, out),
            };
            p[2] = if c > 0.0 {
                under + (over - under + out) * share
            } else {
                under - FELT_IN * -c
            };
        };
        let last = rings.len() - 1;
        for (i, ring) in rings.iter_mut().enumerate() {
            match &mut ring.shape {
                // The two ends close on the surface itself.
                Shape::Pole(p) => place(p, if i == last { 1e-9 } else { 0.0 }, p[2]),
                Shape::Loop(points) => {
                    // The first column is the back and the one half round it
                    // the front.
                    let middle = 0.5 * (points[0][2] + points[points.len() / 2][2]);
                    for (p, &[_, c]) in points.iter_mut().zip(table) {
                        place(p, c, middle);
                    }
                }
            }
        }
    }

    /// How far from `centre` the ink of the eye mounted on `part` reaches,
    /// across or up: the radius its ball or bump needs to carry all of it.
    fn eye_reach(&self, part: &Part, centre: (f64, f64)) -> f64 {
        self.eye_ink
            .iter()
            .find(|(side, _)| *side == part.side)
            .map_or(0.0, |(_, b)| {
                (b.right - centre.0)
                    .max(centre.0 - b.left)
                    .max(b.bottom - centre.1)
                    .max(centre.1 - b.top)
            })
    }

    fn toy(&self, x: f64, y: f64) -> [f64; 2] {
        let p = self.space.at(x, y, 0.0);
        [p[0], p[1]]
    }

    /// The columns of a ball of radius `r`, and how many steps it has from
    /// its front to its back.
    fn ball_columns(&self, r: f64) -> (Vec<[f64; 2]>, usize) {
        match self.slack {
            Some(slack) => {
                let n = grown::columns_round(r, slack);
                (columns(n), n / 2)
            }
            None => {
                let n = ((16.0 / self.column_step).round() as usize).clamp(3, 6);
                (columns(4 * n), 6)
            }
        }
    }

    /// The columns of a layer reaching `size` from its middle.
    fn layer_columns(&self, size: f64) -> Vec<[f64; 2]> {
        let by_step = layer_columns(size, self.layer_step);
        match self.slack.map(|slack| grown::columns_round(size, slack)) {
            Some(n) if n > by_step.len() => columns(n),
            _ => by_step,
        }
    }

    /// The highest front of `heights` over canvas points `samples`.
    fn front_over(&self, heights: &Heights, samples: &[(f64, f64)]) -> Option<f64> {
        samples
            .iter()
            .filter_map(|&(x, y)| heights.front(self.toy(x, y)))
            .reduce(f64::max)
    }

    /// The lowest front of `heights` over canvas points `samples`.
    /// The lowest front of `heights` over canvas points `samples`; where
    /// some samples lie on a piece and some off it, they straddle its rim,
    /// so the rim's z, which lies between them, counts too.
    fn front_under(&self, heights: &Heights, samples: &[(f64, f64)]) -> Option<f64> {
        let fronts: Vec<Option<f64>> = samples
            .iter()
            .map(|&(x, y)| heights.front(self.toy(x, y)))
            .collect();
        let low = fronts.iter().flatten().copied().reduce(f64::min)?;
        Some(match heights.rim() {
            Some(rim) if fronts.iter().any(Option::is_none) => low.min(rim),
            _ => low,
        })
    }

    /// The fronts of the pieces the 2D draws after `part`, which it stays
    /// behind: its host when it is drawn behind it, and a stacked head
    /// over what is sewn on the body.
    fn later_pieces(&self, part: &Part) -> Vec<&Heights> {
        self.pieces
            .iter()
            .enumerate()
            .filter(|(k, p)| {
                p.draw_order > part.draw_order
                    && !(part.placement == Placement::Over && part.host == Host::Piece(*k))
            })
            .map(|(_, p)| &p.heights)
            .collect()
    }

    /// How far forward a grown tube's middle lies at least at canvas point
    /// `at`, to show on the surfaces `over`: `sink` of its half-depth `deep`
    /// in front of what is under its middle, and its rounded front, `reach`
    /// wide to either side along `across`, a little in front of what is under
    /// its sides. So on a steep flank it leans on the surface rather than
    /// stand off it as far as the highest under its width.
    fn on_top(
        &self,
        over: &[&Heights],
        at: (f64, f64),
        across: (f64, f64),
        reach: f64,
        deep: f64,
        sink: f64,
    ) -> f64 {
        let mut least = f64::NEG_INFINITY;
        for h in over {
            for k in [-0.85, -0.45, 0.0, 0.45, 0.85] {
                let (x, y) = (at.0 + across.0 * reach * k, at.1 + across.1 * reach * k);
                let Some(front) = h.front(self.toy(x, y)) else {
                    continue;
                };
                let above: f64 = if k == 0.0 {
                    sink
                } else {
                    0.3 - (1.0 - k * k).sqrt()
                };
                least = least.max(front + above * deep);
            }
        }
        least
    }

    /// Each spine point's z for a tube placed by `placing`.
    fn depths(&self, spine: &[(f64, f64)], ws: &[f64], ds: &[f64], placing: &Placing) -> Vec<f64> {
        let n = spine.len();
        let mut along = vec![0.0];
        for w in spine.windows(2) {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            along.push(along[along.len() - 1] + (dx * dx + dy * dy).sqrt());
        }
        let mut z: Vec<f64> = along.iter().map(|&s| (placing.z_at)(s)).collect();
        let mut lo = vec![f64::NEG_INFINITY; n];
        let mut hi = vec![f64::INFINITY; n];
        let face = &self.pieces[self.face_piece].heights;
        // A grown limb may be hardly longer than it is wide: some of it lies
        // on what it is sewn to all the same.
        let free = match self.slack {
            Some(_) => placing.free.min(0.35 * along[n - 1]),
            None => placing.free,
        };
        for i in 0..n {
            let nrm = canvas_normal(spine[i.saturating_sub(1)], spine[(i + 1).min(n - 1)]);
            let reach = ws[i];
            // Where the tube lies on a piece, just across its spine; where
            // it must keep behind one, a wider round of it, so the rim of
            // the piece, which the piece's height field may miss, holds it
            // back too.
            let across = |ks: &[f64], grow: f64| -> Vec<(f64, f64)> {
                let along = (
                    spine[(i + 1).min(n - 1)].0 - spine[i.saturating_sub(1)].0,
                    spine[(i + 1).min(n - 1)].1 - spine[i.saturating_sub(1)].1,
                );
                let l = (along.0 * along.0 + along.1 * along.1).sqrt().max(1e-9);
                let along = (along.0 / l, along.1 / l);
                let mut out = Vec::new();
                for k in ks {
                    for t in [-grow, 0.0, grow] {
                        out.push((
                            spine[i].0 + nrm.0 * (reach + grow) * k + along.0 * t,
                            spine[i].1 + nrm.1 * (reach + grow) * k + along.1 * t,
                        ));
                    }
                }
                out
            };
            let samples = across(&[-1.0, -0.5, 0.0, 0.5, 1.0], 0.0);
            let grow = match self.slack {
                Some(_) => BEHIND_MARGIN,
                None => BEHIND_MARGIN + ds[i],
            };
            let wide = across(&[-1.0, -0.5, 0.0, 0.5, 1.0], grow);
            if along[i] >= free && self.slack.is_some() {
                lo[i] = self.on_top(&placing.over, spine[i], nrm, reach, ds[i], placing.sink);
            } else if along[i] >= free {
                for h in &placing.over {
                    if let Some(f) = self.front_over(h, &samples) {
                        lo[i] = lo[i].max(f + placing.sink * ds[i]);
                    }
                    // Near where it is sewn on, it lies on the surface under
                    // its spine, not the highest under its width, so it
                    // touches a surface that falls away under it.
                    if along[i] <= free + ws[0] {
                        // The surface under the spine, or under the sample
                        // nearest it on the surface.
                        let nearest = [2, 1, 3, 0, 4].iter().find_map(|&k| {
                            h.front(self.toy(samples[3 * k + 1].0, samples[3 * k + 1].1))
                        });
                        if let Some(f) = nearest {
                            hi[i] = hi[i].min(f + placing.sink * ds[i]);
                        }
                    }
                }
            }
            for h in &placing.under {
                if let Some(f) = self.front_under(h, &wide) {
                    hi[i] = hi[i].min(f - UNDER * ds[i]);
                }
            }
            let clear_ink = placing.clear_ink && (self.slack.is_none() || placing.over.is_empty());
            if clear_ink && wide.iter().any(|&(x, y)| self.ink.at(x, y)) {
                if let Some(f) = self.front_under(face, &wide) {
                    hi[i] = hi[i].min(f - UNDER * ds[i]);
                }
            }
        }
        // A grown tube's root stays on what it is sewn to, however far
        // forward what the tube passes over farther along brings the rest.
        let mut kept = hi.clone();
        if let (Some(_), Some(host)) = (self.slack, placing.over.first()) {
            let front = host.front(self.toy(spine[0].0, spine[0].1));
            let root = front.map_or(z[0], |f| f.max(z[0])) + (placing.sink + 0.5) * ds[0];
            for i in 0..n {
                kept[i] = kept[i].min(root + CLIMB * along[i]);
            }
        }
        // The bounds eased along the spine, so a bound that starts where a
        // sample first crosses an outline makes a rounded ramp, not a step
        // or a kink the tube would fold over: away from where it binds, a
        // bound bends away along a parabola of radius `round` (the tube's
        // widest reach) until it climbs or dives at [`EASE`], then keeps
        // that slope.
        let round = 1.2 * ws.iter().chain(ds.iter()).copied().fold(1.0, f64::max);
        let ease = |d: f64| {
            let knee = round * EASE;
            if d <= knee {
                d * d / (2.0 * round)
            } else {
                knee * EASE / 2.0 + EASE * (d - knee)
            }
        };
        let eased_lo: Vec<f64> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| lo[j] - ease((along[i] - along[j]).abs()))
                    .fold(f64::NEG_INFINITY, f64::max)
            })
            .collect();
        let eased_hi: Vec<f64> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| hi[j] + ease((along[i] - along[j]).abs()))
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        let (lo, hi) = (eased_lo, eased_hi);
        let fix = |z: &mut [f64]| {
            for i in 0..n {
                z[i] = match self.slack {
                    // A grown arm may start right under a chin on a body that
                    // comes forward faster than the easing does. It keeps
                    // behind the chin where the chin is, and past it lies on
                    // the body rather than in it.
                    Some(_) => z[i].min(hi[i]).max(lo[i]).min(kept[i]),
                    None => z[i].max(lo[i]).min(hi[i]),
                };
            }
        };
        fix(&mut z);
        for _ in 0..8 {
            let before = z.clone();
            for i in 1..n.saturating_sub(1) {
                z[i] = 0.25 * (before[i - 1] + 2.0 * before[i] + before[i + 1]);
            }
            if n > 1 {
                z[n - 1] = 0.25 * (before[n - 2] + 3.0 * before[n - 1]);
            }
            fix(&mut z);
        }
        z
    }

    /// A tube along `spine` (canvas units, root first) with half-widths
    /// `widths`, placed by `placing`.
    fn tube(
        &self,
        spine: &[(f64, f64)],
        widths: &[f64],
        placing: &Placing,
        knit: bool,
    ) -> Result<Built, MeshError> {
        let (spine, ws) = match self.slack {
            Some(_) => grown::line(spine, widths)?,
            None => thin(spine, widths, self.stride),
        };
        let mut n = spine.len();
        if n < 2 {
            return Err(MeshError::TooFewPoints { needed: 2 });
        }
        let mut ws: Vec<f64> = ws.iter().map(|w| w.max(LEAST)).collect();
        let mut ds: Vec<f64> = match placing.deep {
            Deep::Ratio(r) => ws.iter().map(|w| (w * r).max(LEAST)).collect(),
            Deep::Thick(a, b) => (0..n)
                .map(|i| a + (b - a) * i as f64 / (n - 1) as f64)
                .collect(),
        };
        let z = self.depths(&spine, &ws, &ds, placing);
        let mut points: Vec<[f64; 3]> = spine
            .iter()
            .zip(&z)
            .map(|(&(x, y), &z)| self.space.at(x, y, z))
            .collect();
        let runs = placing.floor == Floor::Run && run_on_floor(&mut points, &ws, &ds);
        let stand = if runs {
            grown::Stand::Square
        } else {
            grown::Stand::Upright
        };
        let tip = match self.slack {
            None => placing.tip,
            // The 2D rounds every tip but the finest.
            Some(_) if ws[n - 1] <= FINEST_TIP => Tip::Point,
            Some(_) => Tip::Round,
        };
        if let Some(slack) = self.slack {
            let step = placing.drape.map_or(f64::INFINITY, |_| self.layer_step);
            grown::thinned(&mut points, &mut ws, &mut ds, slack, step, stand)?;
            n = points.len();
        } else {
            // A ring may reach no further across than the spine bends, or it
            // would fold over itself on the inside of the bend: each ring
            // keeps within the tightest bend of its own and its neighbours'
            // points.
            let bends: Vec<f64> = (0..n)
                .map(|i| {
                    let k = i.clamp(1, n.saturating_sub(2).max(1));
                    if n < 3 {
                        f64::INFINITY
                    } else {
                        circumradius(points[k - 1], points[k], points[k + 1])
                    }
                })
                .collect();
            for i in 0..n {
                let r = 0.85
                    * bends[i.saturating_sub(1)]
                        .min(bends[i])
                        .min(bends[(i + 1).min(n - 1)]);
                ws[i] = ws[i].min(r).max(LEAST.min(r));
                ds[i] = ds[i].min(r).max(LEAST.min(r));
            }
        }
        let ups = [0.0, 0.0, 1.0];
        let mut frames: Vec<([f64; 3], [f64; 3], [f64; 3])> = Vec::with_capacity(n);
        if self.slack.is_some() {
            let grown = grown::frames(&points, stand)?;
            frames.extend(grown.into_iter().map(|[t, v, u]| (t, v, u)));
        }
        for i in frames.len()..n {
            let t = unit(sub(points[(i + 1).min(n - 1)], points[i.saturating_sub(1)]))
                .ok_or(MeshError::Degenerate)?;
            let v = unit(sub(ups, scale(t, dot(t, ups))))
                .or_else(|| frames.last().map(|f| f.1))
                .unwrap_or([0.0, 1.0, 0.0]);
            let u = cross(t, v);
            frames.push((t, v, u));
        }
        let widest = ws.iter().copied().fold(0.0, f64::max);
        let deepest = ds.iter().copied().fold(0.0, f64::max);
        let around = ellipse_perimeter(widest, deepest);
        let cols = match self.slack {
            // The front half of a draped tube's columns follows the surface
            // under it, which takes more of them than the tube's own round.
            Some(slack) => match placing.drape {
                Some(_) => (4 * (widest / self.layer_step).ceil() as usize + 4).clamp(16, 32),
                None => grown::columns_round(widest.max(deepest), slack),
            },
            None => 4 * ((around / (4.0 * self.column_step)).round() as usize).clamp(2, 6),
        };
        let table = columns(cols);
        // The rings from the root: a closing pole sunk behind the root, a
        // ring at each spine point, and the tip.
        struct R {
            centre: [f64; 3],
            frame: ([f64; 3], [f64; 3], [f64; 3]),
            w: f64,
            d: f64,
        }
        let mut rs: Vec<R> = Vec::new();
        let t0 = match self.slack {
            Some(_) => unit(sub(points[1], points[0])).ok_or(MeshError::Degenerate)?,
            None => frames[0].0,
        };
        rs.push(R {
            centre: sub(points[0], scale(t0, 0.35 * ws[0].min(ds[0]))),
            frame: frames[0],
            w: 0.0,
            d: 0.0,
        });
        for i in 0..n {
            rs.push(R {
                centre: points[i],
                frame: frames[i],
                w: ws[i],
                d: ds[i],
            });
        }
        let (tn, _, _) = frames[n - 1];
        let (wn, dn) = (ws[n - 1], ds[n - 1]);
        match tip {
            Tip::Point => rs.push(R {
                centre: add(points[n - 1], scale(tn, (0.6 * wn).max(0.3))),
                frame: frames[n - 1],
                w: 0.0,
                d: 0.0,
            }),
            Tip::Round => {
                let reach = wn.max(dn);
                let steps = match self.slack {
                    Some(slack) => grown::columns_round(reach, slack) / 4,
                    None => 3,
                };
                for k in 1..=steps {
                    let a = std::f64::consts::FRAC_PI_2 * k as f64 / steps as f64;
                    let (s, c) = (math::sin(a), if k == steps { 0.0 } else { math::cos(a) });
                    rs.push(R {
                        centre: add(points[n - 1], scale(tn, reach * s)),
                        frame: frames[n - 1],
                        w: wn * c,
                        d: dn * c,
                    });
                }
            }
        }
        // Rows from the tip, along the front's middle line.
        let fronts: Vec<[f64; 3]> = rs
            .iter()
            .map(|r| add(r.centre, scale(r.frame.1, r.d)))
            .collect();
        let mut from_root = vec![0.0];
        for w in fronts.windows(2) {
            from_root.push(
                from_root[from_root.len() - 1] + dot(sub(w[1], w[0]), sub(w[1], w[0])).sqrt(),
            );
        }
        let total = from_root[from_root.len() - 1];
        let mut rings: Vec<Ring> = rs
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let row = (total - from_root[i]) / self.row_height;
                let perimeter = ellipse_perimeter(r.w, r.d) / self.row_height;
                let shape = if r.w <= 0.0 && r.d <= 0.0 {
                    Shape::Pole(r.centre)
                } else {
                    let (_, v, u) = r.frame;
                    Shape::Loop(loop_of(r.centre, u, v, [r.w, r.d, r.d], 0.0, &table))
                };
                Ring {
                    shape,
                    row,
                    perimeter,
                }
            })
            .collect();
        if let Some(drape) = &placing.drape {
            self.lay(&mut rings, &table, drape);
        }
        onto_floor(&mut rings, 3.0 * widest);
        if placing.floor == Floor::Settle {
            settle(&mut rings, 3.0 * widest);
        }
        let mesh = surface(&rings, knit, &|p| self.space.canvas(p))?;
        let rows_n = (total / self.row_height).ceil().max(1.0) as usize;
        let radii = (0..rows_n)
            .map(|k| {
                let at = total - (k as f64 + 0.5) * self.row_height;
                let i = from_root
                    .iter()
                    .rposition(|&s| s <= at)
                    .unwrap_or(0)
                    .min(rs.len() - 1);
                rs[i].w
            })
            .collect();
        // Where each row lies along the tube as the canvas shows it.
        let shares = self.slack.map(|_| {
            let mut flat = vec![0.0];
            for w in rs.windows(2) {
                let d = sub(w[1].centre, w[0].centre);
                flat.push(flat[flat.len() - 1] + (d[0] * d[0] + d[1] * d[1]).sqrt());
            }
            let long = flat[flat.len() - 1].max(1e-9);
            let share = |at: f64| {
                let i = from_root.iter().rposition(|&s| s <= at).unwrap_or(0);
                let i = i.min(rs.len() - 2);
                let step = (from_root[i + 1] - from_root[i]).max(1e-9);
                let t = ((at - from_root[i]) / step).clamp(0.0, 1.0);
                1.0 - (flat[i] + (flat[i + 1] - flat[i]) * t) / long
            };
            (0..rows_n)
                .map(|k| share(total - (k as f64 + 0.5) * self.row_height))
                .collect()
        });
        let spine3: Vec<[f64; 3]> = points;
        Ok(Built {
            mesh,
            spine: spine3,
            rows: knit.then_some(KnitRows { radii, shares }),
            heights: None,
        })
    }
}

/// Runs a spine that reaches below the floor forward along it, from the
/// first point whose ring would dip below, so a long arm rests on the floor
/// in front of the toy and keeps its length rather than sinking in. Returns
/// whether the spine was run along the floor.
fn run_on_floor(points: &mut [[f64; 3]], ws: &[f64], ds: &[f64]) -> bool {
    let n = points.len();
    let reach = |i: usize| ws[i].max(ds[i]);
    let Some(k) = (0..n).find(|&i| points[i][1] - reach(i) < 0.0) else {
        return false;
    };
    if k < 1 {
        return false;
    }
    let steps: Vec<f64> = (0..n)
        .map(|i| {
            if i == 0 {
                0.0
            } else {
                let d = sub(points[i], points[i - 1]);
                (d[0] * d[0] + d[1] * d[1]).sqrt()
            }
        })
        .collect();
    for i in k..n {
        points[i][2] = points[i - 1][2] + steps[i];
        points[i][1] = reach(i) * 1.02;
    }
    for _ in 0..4 {
        let before = points.to_vec();
        for i in k.saturating_sub(3).max(1)..(k + 4).min(n - 1) {
            points[i][1] = 0.25 * (before[i - 1][1] + 2.0 * before[i][1] + before[i + 1][1]);
            points[i][2] = 0.25 * (before[i - 1][2] + 2.0 * before[i][2] + before[i + 1][2]);
        }
        for (i, p) in points.iter_mut().enumerate().skip(k) {
            p[1] = p[1].max(reach(i) * 1.02);
        }
    }
    true
}

/// The table's direction of column `k` across the canvas: x, then y down.
fn direction([s, c]: [f64; 2]) -> (f64, f64) {
    (s, -c)
}

/// The centroid of a closed outline.
fn centroid(outline: &[(f64, f64)]) -> (f64, f64) {
    let n = outline.len();
    let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
    for i in 0..n {
        let (p, q) = (outline[i], outline[(i + 1) % n]);
        let k = p.0 * q.1 - q.0 * p.1;
        a += k;
        cx += (p.0 + q.0) * k;
        cy += (p.1 + q.1) * k;
    }
    if a.abs() < 1e-12 {
        let k = n.max(1) as f64;
        return (
            outline.iter().map(|p| p.0).sum::<f64>() / k,
            outline.iter().map(|p| p.1).sum::<f64>() / k,
        );
    }
    (cx / (3.0 * a), cy / (3.0 * a))
}

/// How far from `c` along each column's direction `outline` reaches: the
/// farthest crossing of the ray, so an outline that is not star-shaped
/// about `c` is filled out to its farthest reach.
fn reaches(outline: &[(f64, f64)], c: (f64, f64), table: &[[f64; 2]]) -> Vec<f64> {
    let n = outline.len();
    table
        .iter()
        .map(|&sc| {
            let d = direction(sc);
            let mut best: f64 = 0.0;
            for i in 0..n {
                let (p, q) = (outline[i], outline[(i + 1) % n]);
                let e = (q.0 - p.0, q.1 - p.1);
                let den = d.0 * e.1 - d.1 * e.0;
                if den.abs() < 1e-12 {
                    continue;
                }
                let w = (p.0 - c.0, p.1 - c.1);
                let t = (w.0 * e.1 - w.1 * e.0) / den;
                let u = (w.0 * d.1 - w.1 * d.0) / den;
                if t > 0.0 && (0.0..=1.0).contains(&u) {
                    best = best.max(t);
                }
            }
            best.max(0.3)
        })
        .collect()
}

/// A loop at share `f` of the reach from `c` in each column's direction,
/// at the depth `z(x, y)` gives.
fn flat_loop(
    space: &Space,
    c: (f64, f64),
    reach: &[f64],
    table: &[[f64; 2]],
    f: f64,
    z: &dyn Fn(f64, f64) -> f64,
) -> Vec<[f64; 3]> {
    table
        .iter()
        .zip(reach)
        .map(|(&sc, &r)| {
            let d = direction(sc);
            let (x, y) = (c.0 + d.0 * r * f, c.1 + d.1 * r * f);
            space.at(x, y, z(x, y))
        })
        .collect()
}

/// A plate lying on a surface: its front `out` above the surface, its back
/// `inside` below it, over the region `reach` gives about `c` (in the
/// directions of `table`'s columns), its front rising by `rise(f)` at
/// share `f` of the way from its middle to its rim. Its front's inner
/// rounds lie over `surface_z`, which may stand a little above the surface
/// (see [`Ctx::lifted`]); its rim and its back lie on and under the
/// surface itself, `under_z`, so the rim meets the surface. The front's
/// rounds lie no more than `step` apart, so the front follows the surface
/// under it closely enough that the surface never shows through between
/// its vertices; the back, sunk in the surface, is worked in two rounds.
#[allow(clippy::too_many_arguments)]
fn layer(
    space: &Space,
    c: (f64, f64),
    reach: &[f64],
    table: &[[f64; 2]],
    surface_z: &dyn Fn(f64, f64) -> f64,
    under_z: &dyn Fn(f64, f64) -> f64,
    out: f64,
    inside: f64,
    rise: &dyn Fn(f64) -> f64,
    step: f64,
    row_step: f64,
) -> Vec<Ring> {
    let size = reach.iter().copied().fold(0.0, f64::max);
    let rounds = ((size / step).ceil() as usize).max(2);
    let mut rings = vec![Ring {
        shape: Shape::Pole(space.at(c.0, c.1, surface_z(c.0, c.1) + out + rise(0.0))),
        row: 0.0,
        perimeter: 0.0,
    }];
    for k in 1..=rounds {
        let f = k as f64 / rounds as f64;
        let on: &dyn Fn(f64, f64) -> f64 = if k == rounds { under_z } else { surface_z };
        let ps = flat_loop(space, c, reach, table, f, &|x, y| on(x, y) + out + rise(f));
        rings.push(Ring {
            shape: Shape::Loop(ps),
            row: f * size / row_step,
            perimeter: 2.0 * std::f64::consts::PI * f * size / row_step,
        });
    }
    let rim = size / row_step;
    for f in [1.0, 0.5] {
        let ps = flat_loop(space, c, reach, table, f, &|x, y| under_z(x, y) - inside);
        rings.push(Ring {
            shape: Shape::Loop(ps),
            row: rim + (1.0 - f) * size / row_step,
            perimeter: 2.0 * std::f64::consts::PI * f * size / row_step,
        });
    }
    rings.push(Ring {
        shape: Shape::Pole(space.at(c.0, c.1, under_z(c.0, c.1) - inside)),
        row: 2.0 * rim,
        perimeter: 0.0,
    });
    rings
}

/// The columns of a layer reaching `size` from its middle: no more than
/// `step` apart round its rim, from 8 to 64 of them.
fn layer_columns(size: f64, step: f64) -> Vec<[f64; 2]> {
    let around = 2.0 * std::f64::consts::PI * size;
    columns(4 * ((around / (4.0 * step)).ceil() as usize).clamp(2, 16))
}

/// A ball about canvas point `c` at depth `zc`, `rx` across, `ry` up and
/// `rz` deep, worked from its front.
fn ball(
    space: &Space,
    c: (f64, f64),
    zc: f64,
    [rx, ry, rz]: [f64; 3],
    columns: &(Vec<[f64; 2]>, usize),
    row_step: f64,
) -> Vec<Ring> {
    deep_ball(space, c, zc, [rx, ry, rz, rz], columns, row_step)
}

/// A ball as [`ball`] makes, reaching `front` toward the viewer and `back`
/// away from it, with the columns and the steps from front to back that
/// [`Ctx::ball_columns`] gives.
fn deep_ball(
    space: &Space,
    c: (f64, f64),
    zc: f64,
    [rx, ry, front, back]: [f64; 4],
    (table, k): &(Vec<[f64; 2]>, usize),
    row_step: f64,
) -> Vec<Ring> {
    let k = *k;
    let centre = space.at(c.0, c.1, zc);
    let mut rings = Vec::new();
    let mut along = 0.0;
    let mut last = add(centre, [0.0, 0.0, front]);
    for i in 0..=k {
        let b = std::f64::consts::PI * i as f64 / k as f64;
        let (s, co) = (
            if i == k { 0.0 } else { math::sin(b) },
            if 2 * i == k { 0.0 } else { math::cos(b) },
        );
        let rz = if co >= 0.0 { front } else { back };
        let at = add(centre, [0.0, 0.0, rz * co]);
        let point = add(at, [0.0, ry * s, 0.0]);
        along += dot(sub(point, last), sub(point, last)).sqrt();
        last = point;
        let shape = if i == 0 || i == k {
            Shape::Pole(at)
        } else {
            Shape::Loop(loop_of(
                at,
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [rx * s, ry * s, ry * s],
                0.0,
                table,
            ))
        };
        rings.push(Ring {
            shape,
            row: along / row_step,
            perimeter: ellipse_perimeter(rx * s, ry * s) / row_step,
        });
    }
    rings
}

/// The z a ball of radius `r` about canvas point `c` needs for its front to
/// stand at least a little in front of `heights` over the disc of radius
/// `cover` about its centre, and at least `least`.
fn cover_z(cx: &Ctx, heights: &Heights, c: (f64, f64), r: f64, cover: f64, least: f64) -> f64 {
    let mut z = least;
    for ring in 0..=4 {
        let rho = cover * ring as f64 / 4.0;
        let count = if ring == 0 { 1 } else { 12 };
        for k in 0..count {
            let a = std::f64::consts::TAU * k as f64 / count as f64;
            let (x, y) = (c.0 + rho * math::cos(a), c.1 + rho * math::sin(a));
            if let Some(f) = heights.front(cx.toy(x, y)) {
                let t = (rho / r).min(0.999);
                z = z.max(f + 0.4 - r * (1.0 - t * t).sqrt());
            }
        }
    }
    z
}

/// The digits a part's name ends in, as a number: which of a set it is.
fn index_in(name: &str) -> usize {
    let digits: String = name
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().unwrap_or(0)
}

/// Builds part `index` of `parts`, with the parts built so far.
pub(super) fn build(cx: &Ctx, index: usize, built: &[Option<Built>]) -> Result<Built, MeshError> {
    let part = &cx.parts[index];
    let d = cx.depth;
    let face = &cx.pieces[cx.face_piece];
    let body = &cx.pieces[0];
    let knit = matches!(part.material, ToyMaterial::Knit(_)) && part.knit.is_some();
    let host_piece = match part.host {
        Host::Piece(k) => Some(&cx.pieces[k]),
        Host::Part(_) => None,
    };
    let host_part = match part.host {
        Host::Part(k) => built[k].as_ref(),
        Host::Piece(_) => None,
    };
    let host_heights: Option<&Heights> = match part.host {
        Host::Piece(k) => Some(&cx.pieces[k].heights),
        Host::Part(k) => built[k].as_ref().and_then(|b| b.heights.as_ref()),
    };
    let later = cx.later_pieces(part);
    let tilt = math::tan(d.top_tilt.to_radians());
    let row = cx.row_height;
    let space = &cx.space;
    let w0 = spine_of(part).map_or(1.0, |(_, w)| w[0]);
    let half_depth = |p: &PieceSeen| p.section.front * p.widest;
    let tube_of = |placing: Placing| {
        let (spine, ws) = spine_of(part).ok_or(MeshError::TooFewPoints { needed: 2 })?;
        cx.tube(&spine, &ws, &placing, knit)
    };
    let top_tube = |deep: Deep, tip: Tip| {
        let free = 1.3 * w0;
        let zoff = face.section.zoff;
        tube_of(Placing {
            z_at: &move |s: f64| zoff - tilt * (s - free).max(0.0),
            over: vec![&face.heights],
            free,
            sink: 0.35,
            under: later.clone(),
            clear_ink: true,
            deep,
            tip,
            floor: Floor::Press,
            drape: None,
        })
    };
    // What stands on a grown crown may bend down over the head, which the 2D
    // draws under it.
    let on_head = || -> Vec<&Heights> { cx.slack.map(|_| &face.heights).into_iter().collect() };
    let mut out = match part.kind {
        PartKind::Ear(kind) => {
            let (spine, ws) = spine_of(part).ok_or(MeshError::TooFewPoints { needed: 2 })?;
            let root = cx.toy(spine[0].0, spine[0].1);
            let zoff = face.section.zoff;
            let z0 = match (face.heights.front(root), face.heights.back(root)) {
                (Some(f), _) if d.ear_set >= 0.0 => zoff + d.ear_set * (f - zoff),
                (_, Some(b)) if d.ear_set < 0.0 => zoff + d.ear_set * (zoff - b),
                _ => zoff,
            };
            let lean = math::tan(d.ear_lean.to_radians());
            let free = 1.4 * w0;
            let felt = matches!(part.material, ToyMaterial::Felt { .. });
            let deep = if felt {
                Deep::Thick(FIN, 0.5 * FIN)
            } else {
                Deep::Ratio(match kind {
                    EarKind::Gills => 0.6,
                    EarKind::Tentacles | EarKind::Ram => 0.9,
                    _ => d.ear_flat,
                })
            };
            let is_over = part.placement == Placement::Over;
            let drape = (cx.slack.is_some() && felt && is_over).then_some(Drape {
                on: &face.heights,
                lies: Lies::Wrapped(ws.iter().copied().fold(0.0, f64::max)),
            });
            let over = if is_over && drape.is_none() {
                vec![&face.heights]
            } else {
                Vec::new()
            };
            let tip = if ws[ws.len() - 1] <= 0.6 {
                Tip::Point
            } else {
                Tip::Round
            };
            tube_of(Placing {
                z_at: &move |s: f64| z0 - lean * (s - free).max(0.0),
                over,
                free,
                sink: 0.3,
                under: later.clone(),
                clear_ink: drape.is_none(),
                deep,
                tip,
                floor: Floor::Press,
                drape,
            })?
        }
        PartKind::InnerEar => {
            let host = host_part.ok_or(MeshError::Degenerate)?;
            let z0 = host.spine[0][2];
            let felt = matches!(part.material, ToyMaterial::Felt { .. });
            let over: Vec<&Heights> = host_heights.into_iter().collect();
            let drape = cx.slack.and(host_heights).map(|on| Drape {
                on,
                lies: if felt {
                    Lies::Felt(FELT_OUT)
                } else {
                    Lies::Knitted(2.0 * FELT_OUT)
                },
            });
            tube_of(Placing {
                z_at: &move |_| z0,
                over: if drape.is_some() { Vec::new() } else { over },
                free: 0.0,
                sink: 0.1,
                under: Vec::new(),
                clear_ink: false,
                deep: if felt {
                    Deep::Thick(0.6 * FIN, 0.4 * FIN)
                } else {
                    Deep::Ratio(0.3)
                },
                tip: Tip::Round,
                floor: Floor::Press,
                drape,
            })?
        }
        PartKind::Crown(CrownKind::AntlerTine) => {
            let host = host_part.ok_or(MeshError::Degenerate)?;
            let (spine, _) = spine_of(part).ok_or(MeshError::TooFewPoints { needed: 2 })?;
            let root = cx.toy(spine[0].0, spine[0].1);
            let nearest = host
                .spine
                .iter()
                .min_by(|a, b| {
                    let da =
                        (a[0] - root[0]) * (a[0] - root[0]) + (a[1] - root[1]) * (a[1] - root[1]);
                    let db =
                        (b[0] - root[0]) * (b[0] - root[0]) + (b[1] - root[1]) * (b[1] - root[1]);
                    da.total_cmp(&db)
                })
                .copied()
                .unwrap_or([0.0; 3]);
            let z0 = nearest[2] - 0.25 * w0;
            tube_of(Placing {
                z_at: &move |s: f64| z0 - tilt * s,
                over: on_head(),
                free: 0.0,
                sink: 0.0,
                under: Vec::new(),
                clear_ink: true,
                deep: Deep::Ratio(1.0),
                tip: Tip::Point,
                floor: Floor::Press,
                drape: None,
            })?
        }
        PartKind::Crown(CrownKind::Plate) => {
            let zoff = face.section.zoff;
            let behind = 0.35 * half_depth(face);
            // A grown crown may be too narrow to reach as far back as that:
            // there a plate is sewn on where the crown still is.
            let holds = cx.slack.and_then(|_| {
                let (spine, _) = spine_of(part)?;
                face.heights.back(cx.toy(spine[0].0, spine[0].1))
            });
            let z0 = match (cx.slack, holds) {
                (None, _) => zoff - behind,
                (Some(_), Some(back)) => (zoff - behind).max(back + FIN).min(zoff),
                (Some(_), None) => zoff,
            };
            tube_of(Placing {
                z_at: &move |_| z0,
                over: Vec::new(),
                free: 0.0,
                sink: 0.0,
                under: later.clone(),
                clear_ink: true,
                deep: Deep::Thick(1.6 * FIN, 0.5 * FIN),
                tip: Tip::Point,
                floor: Floor::Press,
                drape: None,
            })?
        }
        PartKind::Crown(CrownKind::SproutLeaf) => {
            let host = host_part.ok_or(MeshError::Degenerate)?;
            let z0 = host.spine[host.spine.len() - 1][2];
            tube_of(Placing {
                z_at: &move |s: f64| z0 - tilt * s,
                over: on_head(),
                free: 0.0,
                sink: 0.0,
                under: Vec::new(),
                clear_ink: true,
                deep: Deep::Thick(FIN, 0.6 * FIN),
                tip: Tip::Point,
                floor: Floor::Press,
                drape: None,
            })?
        }
        PartKind::Crown(CrownKind::Antenna | CrownKind::SproutStalk) => {
            let zoff = face.section.zoff;
            tube_of(Placing {
                z_at: &move |s: f64| zoff - tilt * (s - 2.0).max(0.0),
                over: on_head(),
                free: 2.0 + 1.3 * w0,
                sink: 0.0,
                under: Vec::new(),
                clear_ink: true,
                deep: Deep::Ratio(1.0),
                tip: Tip::Round,
                floor: Floor::Press,
                drape: None,
            })?
        }
        PartKind::Crown(CrownKind::AntennaBall) => {
            let Form::Pompom { centre, radius } = part.form else {
                return Err(MeshError::Degenerate);
            };
            let zc = host_part.map_or(face.section.zoff, |h| h.spine[h.spine.len() - 1][2]);
            let zc = on_head()
                .into_iter()
                .fold(zc, |zc, h| cover_z(cx, h, centre, radius, 0.9 * radius, zc));
            let rings = ball(
                space,
                centre,
                zc,
                [radius; 3],
                &cx.ball_columns(radius),
                row,
            );
            finish(
                space,
                rings,
                false,
                vec![space.at(centre.0, centre.1, zc)],
                None,
            )?
        }
        PartKind::Crown(CrownKind::Tuft) => {
            let Form::Loops { loops, width } = &part.form else {
                return Err(MeshError::Degenerate);
            };
            let k = loops.len();
            let mut meshes = Vec::new();
            let mut spine = Vec::new();
            for (i, l) in loops.iter().enumerate() {
                let dz = (i as f64 - 0.5 * (k as f64 - 1.0)) * width * 1.6;
                let zoff = face.section.zoff + dz;
                let ws = vec![0.5 * width; l.len()];
                let b = cx.tube(
                    l,
                    &ws,
                    &Placing {
                        z_at: &move |_| zoff,
                        over: Vec::new(),
                        free: 0.0,
                        sink: 0.0,
                        under: Vec::new(),
                        clear_ink: true,
                        deep: Deep::Ratio(1.0),
                        tip: Tip::Round,
                        floor: Floor::Press,
                        drape: None,
                    },
                    false,
                )?;
                if i == 0 {
                    spine = b.spine.clone();
                }
                meshes.push(b.mesh);
            }
            Built {
                mesh: join(meshes),
                spine,
                rows: None,
                heights: None,
            }
        }
        PartKind::Crown(_) => {
            let ws = spine_of(part).map_or(vec![1.0], |s| s.1);
            let tip = if ws[ws.len() - 1] <= 0.6 * ws[0] {
                Tip::Point
            } else {
                Tip::Round
            };
            top_tube(Deep::Ratio(1.0), tip)?
        }
        PartKind::EyeStalk => {
            let zoff = face.section.zoff + 0.25 * half_depth(face);
            tube_of(Placing {
                z_at: &move |_| zoff,
                over: vec![&face.heights],
                free: 0.0,
                sink: 0.35,
                under: Vec::new(),
                clear_ink: true,
                deep: Deep::Ratio(1.0),
                tip: Tip::Round,
                floor: Floor::Press,
                drape: None,
            })?
        }
        PartKind::EyeBall => {
            let Form::Round { centre, rx, ry } = part.form else {
                return Err(MeshError::Degenerate);
            };
            let reach = cx.eye_reach(part, centre);
            let (rx, ry) = (rx.max(reach), ry.max(reach));
            let r = rx.max(ry);
            // The ball's middle stands no further back than the front of
            // its stalk's tip, so the stalk never shows in front of the
            // ball's rim, where the eye's ink reaches.
            let stalk_front = match part.host {
                Host::Part(k) => spine_of(&cx.parts[k]).map_or(0.0, |(_, ws)| ws[ws.len() - 1]),
                Host::Piece(_) => 0.0,
            };
            let tip_z = host_part.map_or(face.section.zoff, |h| h.spine[h.spine.len() - 1][2]);
            let zc = cover_z(cx, &face.heights, centre, r, 0.9 * r, tip_z + stalk_front);
            // Its back reaches past the middle of its stalk's tip, so the
            // ball stays on its stalk however far forward the face pushes it:
            // deep enough that, as far back as the tip, the ball is still
            // wide enough to reach it.
            let tip_at = host_part.map_or([0.0; 3], |h| h.spine[h.spine.len() - 1]);
            let at = space.at(centre.0, centre.1, zc);
            let (dx, dy) = (tip_at[0] - at[0], tip_at[1] - at[1]);
            let rho = (dx * dx + dy * dy).sqrt();
            let reach = ((rho - 0.5 * stalk_front).max(0.0) / r).min(0.9);
            let back = r.max((zc - tip_z) / (1.0 - reach * reach).sqrt() + 0.25 * r);
            let rings = deep_ball(
                space,
                centre,
                zc,
                [rx, ry, r, back],
                &cx.ball_columns(r),
                row,
            );
            finish(
                space,
                rings,
                knit,
                vec![space.at(centre.0, centre.1, zc)],
                Some(rows_of_ball(r, row)),
            )?
        }
        PartKind::EyeBump => {
            let Form::Round { centre, rx, ry } = part.form else {
                return Err(MeshError::Degenerate);
            };
            let reach = cx.eye_reach(part, centre);
            let (rx, ry) = (rx.max(reach), ry.max(reach));
            let r = rx.max(ry);
            let host = host_piece.unwrap_or(face);
            let at = cx.toy(centre.0, centre.1);
            let f = host.heights.front(at).unwrap_or(host.section.zoff);
            let least = f + d.eye_bulge * r - r;
            let zc = cover_z(cx, &host.heights, centre, r, 0.85 * r, least);
            // Its back reaches into the piece under its middle.
            let back = r.max(zc - f + 0.25 * r);
            let rings = deep_ball(
                space,
                centre,
                zc,
                [rx, ry, r, back],
                &cx.ball_columns(r),
                row,
            );
            finish(
                space,
                rings,
                knit,
                vec![space.at(centre.0, centre.1, zc)],
                Some(rows_of_ball(r, row)),
            )?
        }
        PartKind::Arm(kind) => {
            let zoff = body.section.zoff;
            let under = later.clone();
            if kind == ArmKind::Wing {
                let sweep = math::tan(d.wing_sweep.to_radians());
                let z0 = zoff - 0.1 * body.section.back * body.widest;
                let free = 1.5 * w0;
                tube_of(Placing {
                    z_at: &move |s: f64| z0 - sweep * (s - 1.2 * w0).max(0.0),
                    over: [&body.heights]
                        .into_iter()
                        .chain(cx.patches_under(part, built))
                        .collect(),
                    free,
                    sink: 0.35,
                    under,
                    clear_ink: true,
                    deep: Deep::Ratio(0.42),
                    tip: Tip::Round,
                    floor: Floor::Press,
                    drape: None,
                })?
            } else {
                let reach = math::tan(d.arm_reach.to_radians());
                tube_of(Placing {
                    z_at: &move |s: f64| zoff + reach * s,
                    over: [&body.heights]
                        .into_iter()
                        .chain(cx.patches_under(part, built))
                        .collect(),
                    free: 0.0,
                    sink: 0.4,
                    under,
                    clear_ink: true,
                    deep: Deep::Ratio(d.limb_round),
                    tip: Tip::Round,
                    floor: Floor::Run,
                    drape: None,
                })?
            }
        }
        PartKind::Leg(LegKind::Foot) => {
            let Form::Round { centre, rx, ry } = part.form else {
                return Err(MeshError::Degenerate);
            };
            if cx.slack.is_some() {
                grown_foot(cx, body, part, centre, rx.min(ry), knit)?
            } else {
                foot(cx, body, centre, rx, ry, knit)?
            }
        }
        PartKind::Leg(kind) => {
            let zoff = body.section.zoff;
            let hd = half_depth(body);
            let (z0, splay) = if kind == LegKind::Tentacle {
                let dir = [1.0, -1.0, 0.0][index_in(&part.name) % 3];
                (
                    zoff + dir * d.tentacle_splay * hd * 0.55,
                    dir * 0.3 * d.tentacle_splay,
                )
            } else {
                (zoff + d.leg_set * hd, 0.0)
            };
            tube_of(Placing {
                z_at: &move |s: f64| z0 + splay * s,
                over: Vec::new(),
                free: 0.0,
                sink: 0.0,
                under: vec![&body.heights],
                clear_ink: true,
                deep: Deep::Ratio(d.limb_round),
                tip: Tip::Round,
                floor: Floor::Settle,
                drape: None,
            })?
        }
        PartKind::FootPad | PartKind::ToeBean | PartKind::Patch(_)
            if matches!(part.form, Form::Cut) =>
        {
            let mut on: Vec<&Heights> = host_heights.into_iter().collect();
            if host_piece.is_some() {
                on.extend(cx.patches_under(part, built));
            }
            felt(cx, part, &on, host_piece.map_or(0.0, |p| p.section.zoff))?
        }
        PartKind::Patch(PatchKind::JointButton) => {
            let Form::Disc { centre, radius } = part.form else {
                return Err(MeshError::Degenerate);
            };
            // A flat button standing clear of the surface under all of it,
            // its back reaching into that surface everywhere. A grown toy's
            // short arm may start deep enough in the body that the body is
            // what lies under the button.
            let body_too = cx.slack.map(|_| &body.heights);
            let under: Vec<f64> = (0..=8)
                .filter_map(|k| {
                    let (x, y) = if k == 0 {
                        centre
                    } else {
                        let a = std::f64::consts::TAU * f64::from(k) / 8.0;
                        (
                            centre.0 + radius * math::cos(a),
                            centre.1 + radius * math::sin(a),
                        )
                    };
                    host_heights
                        .into_iter()
                        .chain(body_too)
                        .filter_map(|h| h.front(cx.toy(x, y)))
                        .reduce(f64::max)
                })
                .collect();
            let top = under.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let low = under.iter().copied().fold(f64::INFINITY, f64::min);
            let (host_front, depth) = if under.is_empty() {
                (body.section.zoff, 0.6)
            } else {
                (top, 0.6 + (top - low))
            };
            let table = cx.layer_columns(radius);
            let reach = vec![radius; table.len()];
            let rings = layer(
                space,
                centre,
                &reach,
                &table,
                &|_, _| host_front,
                &|_, _| host_front,
                0.4,
                depth,
                &|_| 0.0,
                cx.layer_step,
                row,
            );
            finish(
                space,
                rings,
                false,
                vec![space.at(centre.0, centre.1, host_front)],
                None,
            )?
        }
        PartKind::Patch(_) => {
            // A knitted belly: a flat round rising a little from the body.
            let Form::Round { centre, rx, ry } = part.form else {
                return Err(MeshError::Degenerate);
            };
            let h = (0.09 * rx.min(ry)).max(0.8);
            bump(
                cx,
                &body.heights,
                body.section.zoff,
                part,
                centre,
                rx,
                ry,
                h,
                1.2,
                knit,
            )?
        }
        PartKind::Tail(TailKind::Pompom) => {
            let (centre, radius) = match part.form {
                Form::Pompom { centre, radius } => (centre, radius),
                Form::Round { centre, rx, .. } => (centre, rx),
                _ => return Err(MeshError::Degenerate),
            };
            let zc = body.section.zoff - 0.55 * radius;
            let columns = cx.ball_columns(radius);
            let mut rings = ball(space, centre, zc, [radius; 3], &columns, row);
            if cx.slack.is_some() {
                // A grown pompom's yarn stands out farther in some places.
                let far = reaches(&part.outline, centre, &columns.0);
                for ring in &mut rings {
                    if let Shape::Loop(points) = &mut ring.shape {
                        let c = space.at(centre.0, centre.1, 0.0);
                        for (p, far) in points.iter_mut().zip(&far) {
                            for k in 0..2 {
                                p[k] = c[k] + (p[k] - c[k]) * far / radius;
                            }
                        }
                    }
                }
            }
            finish(
                space,
                rings,
                false,
                vec![space.at(centre.0, centre.1, zc)],
                None,
            )?
        }
        PartKind::Tail(_) => {
            let (spine, _) = spine_of(part).ok_or(MeshError::TooFewPoints { needed: 2 })?;
            let root = cx.toy(spine[0].0, spine[0].1);
            let z0 = match body.heights.back(root) {
                Some(b) => b + 0.55 * w0,
                None => body.section.zoff - 0.45 * body.section.back * body.widest,
            };
            let back = math::sin(d.tail_back.to_radians());
            tube_of(Placing {
                z_at: &move |s: f64| z0 - back * s,
                over: Vec::new(),
                free: 0.0,
                sink: 0.0,
                under: vec![&body.heights],
                clear_ink: true,
                deep: Deep::Ratio(0.92),
                tip: Tip::Round,
                floor: Floor::Press,
                drape: None,
            })?
        }
        PartKind::Snout(SnoutKind::Beak) => beak(cx, part, &face.heights, face.section.zoff)?,
        PartKind::Snout(kind) => {
            let Form::Round { centre, rx, ry } = part.form else {
                return Err(MeshError::Degenerate);
            };
            let h = d.snout_out * rx.min(ry) * if kind == SnoutKind::Bill { 0.55 } else { 1.0 };
            bump(
                cx,
                &face.heights,
                face.section.zoff,
                part,
                centre,
                rx,
                ry,
                h,
                0.5 * h + 1.0,
                knit,
            )?
        }
        _ => return Err(MeshError::Degenerate),
    };
    if out.rows.is_none() && knit {
        out.rows = Some(KnitRows {
            radii: vec![1.0],
            shares: None,
        });
    }
    Ok(out)
}

/// The rows of a ball of radius `r` worked from its front.
fn rows_of_ball(r: f64, row: f64) -> KnitRows {
    let n = ((std::f64::consts::PI * r / row).ceil() as usize).max(1);
    KnitRows {
        radii: (0..n)
            .map(|k| {
                let b = std::f64::consts::PI * (k as f64 + 0.5) / n as f64;
                r * math::sin(b)
            })
            .collect(),
        shares: None,
    }
}

/// A built part from its rings.
fn finish(
    space: &Space,
    mut rings: Vec<Ring>,
    knit: bool,
    spine: Vec<[f64; 3]>,
    rows: Option<KnitRows>,
) -> Result<Built, MeshError> {
    let band = 3.0;
    onto_floor(&mut rings, band);
    let mesh = surface(&rings, knit, &|p| space.canvas(p))?;
    Ok(Built {
        mesh,
        spine,
        rows: if knit { rows } else { None },
        heights: None,
    })
}

/// Several closed meshes as one.
fn join(meshes: Vec<Mesh>) -> Mesh {
    let mut out = meshes[0].clone();
    for m in &meshes[1..] {
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&m.positions);
        out.normals.extend_from_slice(&m.normals);
        out.projection.extend_from_slice(&m.projection);
        out.triangles
            .extend(m.triangles.iter().map(|t| t.map(|i| i + base)));
        out.textured_front.extend_from_slice(&m.textured_front);
        if let (Some(a), Some(b)) = (out.knit.as_mut(), m.knit.as_ref()) {
            a.extend_from_slice(b);
        }
    }
    out
}

/// A stuffed round rising `h` from the surface `heights` gives (or `zoff`
/// off it) over the ellipse about `c`, or over the outline of the grown toy's
/// `part`, sunk `sink` into it, worked from its middle.
#[allow(clippy::too_many_arguments)]
fn bump(
    cx: &Ctx,
    heights: &Heights,
    zoff: f64,
    part: &Part,
    c: (f64, f64),
    rx: f64,
    ry: f64,
    h: f64,
    sink: f64,
    knit: bool,
) -> Result<Built, MeshError> {
    let table = cx.layer_columns(rx.max(ry));
    let reach: Vec<f64> = if cx.slack.is_some() {
        reaches(&part.outline, c, &table)
    } else {
        table
            .iter()
            .map(|&sc| {
                let d = direction(sc);
                1.0 / ((d.0 / rx) * (d.0 / rx) + (d.1 / ry) * (d.1 / ry)).sqrt()
            })
            .collect()
    };
    let base = |x: f64, y: f64| cx.lifted(heights, x, y).unwrap_or(zoff);
    let under = |x: f64, y: f64| heights.front(cx.toy(x, y)).unwrap_or(zoff);
    let rings = layer(
        &cx.space,
        c,
        &reach,
        &table,
        &base,
        &under,
        -BUMP_SINK,
        sink,
        &|f| h * (1.0 - f * f * f * f),
        cx.layer_step,
        cx.row_height,
    );
    let size = rx.max(ry);
    let rows = KnitRows {
        radii: (0..((size / cx.row_height).ceil() as usize).max(1))
            .map(|k| (k as f64 + 0.5) * cx.row_height)
            .collect(),
        shares: None,
    };
    finish(
        &cx.space,
        rings,
        knit,
        vec![cx.space.at(c.0, c.1, base(c.0, c.1) + h)],
        Some(rows),
    )
}

/// The middle of `outline`, its columns for a layer and how far it reaches
/// along each.
fn cut(cx: &Ctx, outline: &[(f64, f64)]) -> ((f64, f64), Vec<[f64; 2]>, Vec<f64>) {
    let c = centroid(outline);
    let size = reaches(outline, c, &columns(16))
        .into_iter()
        .fold(0.0, f64::max);
    let table = cx.layer_columns(size);
    let reach = reaches(outline, c, &table);
    (c, table, reach)
}

/// A thin felt layer cut to `part`'s outline, lying on the highest of `on`.
fn felt(cx: &Ctx, part: &Part, on: &[&Heights], zoff: f64) -> Result<Built, MeshError> {
    let (c, table, reach) = cut(cx, &part.outline);
    let highest = |zs: &mut dyn Iterator<Item = f64>| zs.reduce(f64::max).unwrap_or(zoff);
    let base = |x: f64, y: f64| highest(&mut on.iter().filter_map(|h| cx.lifted(h, x, y)));
    let under = |x: f64, y: f64| highest(&mut on.iter().filter_map(|h| h.front(cx.toy(x, y))));
    let rings = layer(
        &cx.space,
        c,
        &reach,
        &table,
        &base,
        &under,
        FELT_OUT,
        FELT_IN,
        &|_| 0.0,
        cx.layer_step,
        cx.row_height,
    );
    finish(
        &cx.space,
        rings,
        false,
        vec![cx.space.at(c.0, c.1, base(c.0, c.1))],
        None,
    )
}

/// A beak: a cone rising from the face over its outline.
fn beak(cx: &Ctx, part: &Part, heights: &Heights, zoff: f64) -> Result<Built, MeshError> {
    let (c, table, reach) = cut(cx, &part.outline);
    let size = reach.iter().copied().fold(0.0, f64::max);
    let h = cx.depth.snout_out * size;
    let base = |x: f64, y: f64| cx.lifted(heights, x, y).unwrap_or(zoff);
    let under = |x: f64, y: f64| heights.front(cx.toy(x, y)).unwrap_or(zoff);
    let rings = layer(
        &cx.space,
        c,
        &reach,
        &table,
        &base,
        &under,
        -BUMP_SINK,
        1.0 + 0.3 * size,
        &|f| h * (1.0 - f),
        cx.layer_step,
        cx.row_height,
    );
    finish(
        &cx.space,
        rings,
        false,
        vec![cx.space.at(c.0, c.1, base(c.0, c.1) + h)],
        None,
    )
}

/// How far forward the sole of a foot over the ellipse about `c`, `fa` across
/// and `fb` up, stands from under `body`, and how long the foot is from there
/// back.
fn sole(cx: &Ctx, body: &PieceSeen, c: (f64, f64), fa: f64, fb: f64) -> (f64, f64) {
    let mut zf = f64::NEG_INFINITY;
    for k in 0..9 {
        let (x, y) = if k == 0 {
            c
        } else {
            let a = std::f64::consts::TAU * k as f64 / 8.0;
            (c.0 + 0.8 * fa * math::cos(a), c.1 + 0.8 * fb * math::sin(a))
        };
        if let Some(f) = body.heights.front(cx.toy(x, y)) {
            zf = zf.max(f);
        }
    }
    if zf == f64::NEG_INFINITY {
        zf = body.section.zoff + 0.6 * body.section.front * body.widest;
    }
    let sole = zf + cx.depth.foot_out * fb * 0.6 + 0.6;
    let length = (1.2 * fb).max(sole - body.section.zoff + 0.3 * fb);
    (sole, length)
}

/// A grown toy's foot: as [`foot`] makes one, over the outline of `part`
/// about `c`, with the edge of its sole rounded finely enough to look round.
/// `small` is the foot's smaller half-width.
fn grown_foot(
    cx: &Ctx,
    body: &PieceSeen,
    part: &Part,
    c: (f64, f64),
    small: f64,
    knit: bool,
) -> Result<Built, MeshError> {
    /// Where between the rim and the middle the sole's edge starts to turn,
    /// how far back it turns to over the foot's smaller half-width, and how
    /// many steps it turns in.
    const EDGE: f64 = 0.7;
    const BACK: f64 = 0.55;
    const TURNS: usize = 6;
    /// How much farther forward the middle of the sole is than where its edge
    /// starts to turn, over the foot's smaller half-width.
    const DOME: f64 = 0.08;
    let size = reaches(&part.outline, c, &columns(16))
        .into_iter()
        .fold(0.0, f64::max);
    let slack = cx.slack.unwrap_or(grown::SLACK);
    let table = columns(grown::columns_round(size, slack));
    let reach = reaches(&part.outline, c, &table);
    let (sole, length) = sole(cx, body, c, size, small);
    // (share of the outline, z) from the sole's middle back.
    let dome = DOME * small;
    let flat = 1.0 - EDGE;
    let mut steps = vec![(0.0, sole + dome)];
    for k in 0..=TURNS {
        let a = std::f64::consts::FRAC_PI_2 * k as f64 / TURNS as f64;
        let (s, co) = (math::sin(a), if k == TURNS { 0.0 } else { math::cos(a) });
        steps.push((flat + EDGE * s, sole - BACK * small * (1.0 - co)));
    }
    steps.extend([
        (1.0, sole - length + 0.35 * small),
        (0.75, sole - length + 0.05 * small),
        (0.0, sole - length),
    ]);
    let around = |f: f64| std::f64::consts::TAU * f * size;
    let mut along = 0.0;
    let mut rings = Vec::new();
    for (k, &(f, z)) in steps.iter().enumerate() {
        if k > 0 {
            let (pf, pz) = steps[k - 1];
            let (dr, dz) = ((f - pf) * small, z - pz);
            along += (dr * dr + dz * dz).sqrt();
        }
        let shape = if f == 0.0 {
            Shape::Pole(cx.space.at(c.0, c.1, z))
        } else {
            Shape::Loop(flat_loop(&cx.space, c, &reach, &table, f, &|_, _| z))
        };
        rings.push(Ring {
            shape,
            row: along / cx.row_height,
            perimeter: around(f) / cx.row_height,
        });
    }
    let rows = KnitRows {
        radii: (0..((size / cx.row_height).ceil() as usize).max(1))
            .map(|k| (k as f64 + 0.5) * cx.row_height)
            .collect(),
        shares: None,
    };
    let spine = vec![cx.space.at(c.0, c.1, sole)];
    finish(&cx.space, rings, knit, spine, Some(rows))
}

/// A foot: a stub reaching forward from under the body over the 2D
/// ellipse, its sole to the viewer, so the round the 2D draws reads as the
/// sole of a stuffed foot the toy sits on.
fn foot(
    cx: &Ctx,
    body: &PieceSeen,
    c: (f64, f64),
    fa: f64,
    fb: f64,
    knit: bool,
) -> Result<Built, MeshError> {
    let (sole, length) = sole(cx, body, c, fa, fb);
    let n = 4
        * ((2.0 * std::f64::consts::PI * fa.max(fb) / (4.0 * cx.column_step)).round() as usize)
            .clamp(3, 6);
    let table = columns(n);
    let centre = |z: f64| cx.space.at(c.0, c.1, z);
    // (share of the ellipse, z) from the sole's middle back.
    let steps = [
        (0.0, sole),
        (0.55, sole),
        (0.9, sole - 0.05 * fb),
        (1.0, sole - 0.25 * fb),
        (1.0, sole - length + 0.35 * fb),
        (0.75, sole - length + 0.05 * fb),
        (0.0, sole - length),
    ];
    let mut along = 0.0;
    let mut rings = Vec::new();
    for (k, &(f, z)) in steps.iter().enumerate() {
        if k > 0 {
            let (pf, pz) = steps[k - 1];
            let (dr, dz) = ((f - pf) * fb, z - pz);
            along += (dr * dr + dz * dz).sqrt();
        }
        let shape = if f == 0.0 {
            Shape::Pole(centre(z))
        } else {
            Shape::Loop(loop_of(
                centre(z),
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [fa * f, fb * f, fb * f],
                0.0,
                &table,
            ))
        };
        rings.push(Ring {
            shape,
            row: along / cx.row_height,
            perimeter: ellipse_perimeter(fa * f, fb * f) / cx.row_height,
        });
    }
    let rows = KnitRows {
        radii: (0..((fa.max(fb) / cx.row_height).ceil() as usize).max(1))
            .map(|k| (k as f64 + 0.5) * cx.row_height)
            .collect(),
        shares: None,
    };
    finish(&cx.space, rings, knit, vec![centre(sole)], Some(rows))
}
