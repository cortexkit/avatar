//! The geometry a [`super::Layout`] gives: the shapes of the body, the
//! shoots and their organs, the roots and the coat.
//!
//! Every point is in canvas units (see the [`super`] documentation for the
//! frame each kind of part is given in). Widths and lengths are canvas units
//! too. A direction is a unit vector, y down, so a heading of `(0.0, -1.0)`
//! points up the page.

use avatar_svg::Rgb;

use crate::maths::{hyp_or, min};

/// A point on the canvas, x then y, y down.
pub type Point = (f64, f64);

/// Which side of the mirror axis something grows on, as the viewer sees
/// it: right is toward larger canvas x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    /// On the axis.
    Centre,
    Right,
}

impl Side {
    /// The side a signed offset from the axis lies on.
    pub(crate) fn of(offset: f64) -> Side {
        if offset > 0.0 {
            Side::Right
        } else if offset < 0.0 {
            Side::Left
        } else {
            Side::Centre
        }
    }
}

/// One control point of a smooth outline: where it is and how round the
/// outline is there, from 1 (smooth) to 0 (a sharp corner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplinePoint {
    pub point: Point,
    pub tension: f64,
}

/// A smooth line or outline through control points, drawn as the 2D draws
/// it: a cardinal spline written as cubic Béziers, each handle a sixth of
/// the distance between the point's neighbours but at most 0.4 of the piece
/// it bends, times the point's tension.
#[derive(Clone, Debug, PartialEq)]
pub struct Spline {
    pub points: Vec<SplinePoint>,
    /// Whether the outline closes back to its first point.
    pub closed: bool,
}

/// The cubic pieces of a spline, each as its start, two handles and end.
fn pieces(points: &[SplinePoint], closed: bool) -> Vec<[Point; 4]> {
    let n = points.len();
    if n < 2 {
        return Vec::new();
    }
    let at = |i: usize| points[i].point;
    let mut tangents = Vec::with_capacity(n);
    for (i, here) in points.iter().enumerate() {
        let a = if closed {
            at((i + n - 1) % n)
        } else {
            at(i.saturating_sub(1))
        };
        let b = if closed {
            at((i + 1) % n)
        } else {
            at((i + 1).min(n - 1))
        };
        let p = here.point;
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = hyp_or(dx, dy, 1e-9);
        let t = here.tension;
        let len_in = ((p.0 - a.0) * (p.0 - a.0) + (p.1 - a.1) * (p.1 - a.1)).sqrt();
        let len_out = ((b.0 - p.0) * (b.0 - p.0) + (b.1 - p.1) * (b.1 - p.1)).sqrt();
        tangents.push([
            dx / len,
            dy / len,
            min(len / 6.0, 0.4 * len_in) * t,
            min(len / 6.0, 0.4 * len_out) * t,
        ]);
    }
    let count = if closed { n } else { n - 1 };
    (0..count)
        .map(|i| {
            let j = (i + 1) % n;
            let (p, q, tp, tq) = (at(i), at(j), tangents[i], tangents[j]);
            [
                p,
                (p.0 + tp[0] * tp[3], p.1 + tp[1] * tp[3]),
                (q.0 - tq[0] * tq[2], q.1 - tq[1] * tq[2]),
                q,
            ]
        })
        .collect()
}

impl Spline {
    /// The spline as a polyline: `per_piece` points along each cubic piece
    /// (at least one), starting at its start, then the last point of an open
    /// spline.
    pub fn polygon(&self, per_piece: usize) -> Vec<Point> {
        let per = per_piece.max(1);
        let mut out = Vec::new();
        for [p0, c1, c2, p1] in pieces(&self.points, self.closed) {
            for k in 0..per {
                let t = k as f64 / per as f64;
                let u = 1.0 - t;
                let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                out.push((
                    a * p0.0 + b * c1.0 + c * c2.0 + e * p1.0,
                    a * p0.1 + b * c1.1 + c * c2.1 + e * p1.1,
                ));
            }
        }
        if !self.closed {
            if let Some(last) = self.points.last() {
                out.push(last.point);
            }
        }
        out
    }
}

/// A disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub centre: Point,
    pub radius: f64,
}

/// A limb drawn along an axis: a stem, a root, a body curl. The 2D draws it
/// as the axis thickened to `widths[i]` across at point `i`, cut square
/// where it starts and rounded at its tip.
#[derive(Clone, Debug, PartialEq)]
pub struct Tube {
    pub points: Vec<Point>,
    /// The whole width across at each point.
    pub widths: Vec<f64>,
}

/// A petal, a leaflet or a lobe: a closed shape of two cubics from `base`
/// to its far tip `length` along `direction` and back, reaching about
/// `half_width` either side of its middle. `roundness` runs from 0, pointed
/// at the far end, to 1, blunt there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub base: Point,
    pub direction: Point,
    pub length: f64,
    pub half_width: f64,
    pub roundness: f64,
}

impl Lens {
    /// The far tip.
    pub fn tip(&self) -> Point {
        (
            self.base.0 + self.direction.0 * self.length,
            self.base.1 + self.direction.1 * self.length,
        )
    }

    /// The closed outline as the 2D writes it: from the base, a cubic to
    /// the tip on one side and a cubic back on the other, each as its two
    /// handles and its end.
    pub fn cubics(&self) -> [[Point; 3]; 2] {
        let (d, at) = (self.direction, self.base);
        let n = (-d.1, d.0);
        let tip = self.tip();
        let k1 = 1.33 * self.half_width * (1.0 - 0.3 * self.roundness);
        let k2 = 1.33 * self.half_width;
        let fwd = self.length * 0.3;
        let back = self.length * 0.32 * (1.0 - self.roundness);
        let c = |s: f64| {
            (
                (
                    at.0 + d.0 * fwd + n.0 * k1 * s,
                    at.1 + d.1 * fwd + n.1 * k1 * s,
                ),
                (
                    tip.0 - d.0 * back + n.0 * k2 * s,
                    tip.1 - d.1 * back + n.1 * k2 * s,
                ),
            )
        };
        let (a, b) = (c(-1.0), c(1.0));
        [[a.0, a.1, tip], [b.1, b.0, at]]
    }
}

/// A line drawn by its stroke alone, with round caps and joins: a vein, a
/// tendril, a stalk.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<Point>,
    /// The stroke's whole width.
    pub width: f64,
}

/// Where something is drawn relative to the body and the stems. The 2D
/// draws the back roots, then what lies behind the stems (leaves, thorns,
/// tendrils and the coat), the stems, what lies in front of the stems but
/// behind the body (flowers and fruit), the body with its welded masses and
/// the front roots, the skin's marks, what lies over the body, and the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrawOrder {
    /// Behind the stems.
    BehindStems,
    /// In front of the stems, behind the body.
    BehindBody,
    /// Over the body and its skin, under the face.
    OverBody,
}

/// What an organ is, in the 2D's kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OrganKind {
    Leaf,
    Flower,
    Fruit,
    Thorn,
    Tendril,
}

/// One organ on a shoot, as the 2D draws it in one mood.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Organ {
    pub kind: OrganKind,
    /// The axis of the shoot ([`Shoot::axes`]) the organ grows on; `None`
    /// for one that grows at the shoot's foot before any stem.
    pub axis: Option<usize>,
    /// The point of that axis it grows from, or, from version 4 on, the end
    /// of the stretch between two points that it grows from: [`Self::base`]
    /// is then where on it.
    pub node: usize,
    /// Where the organ grows.
    pub base: Point,
    /// The heading the shoot gave it, before the organ's own wilt, lift or
    /// fold.
    pub heading: Point,
    /// Its size against the plant's organ size: the 2D's per-organ scale.
    pub size: f64,
    pub order: DrawOrder,
    /// Its main fill: the blade, the petals, the fruit's skin, the thorn;
    /// none for a tendril.
    pub fill: Option<Rgb>,
    pub shape: OrganShape,
}

/// The shape of an organ, in the 2D's own kinds.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum OrganShape {
    /// A simple leaf: ovate, lance, round, heart, lobed, toothed, spoon or
    /// strap.
    Blade(Blade),
    /// A trefoil, palmate or pinnate leaf.
    Leaflets(Leaflets),
    /// A fan leaf.
    Fan(Fan),
    Needles(Needles),
    /// The coiled young frond of a fern.
    Crozier(Crozier),
    Flower(Flower),
    Fruit(Fruit),
    Thorn(Thorn),
    Tendril(Line),
}

/// A simple leaf blade.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Blade {
    pub form: &'static str,
    /// The heading the blade leaves its stalk along, after the mood's wilt,
    /// lift and fold.
    pub direction: Point,
    /// Its length along the midrib: the plant's leaf length, times the
    /// organ's size and [`Self::perk`].
    pub length: f64,
    /// The widest the blade reaches either side of its midrib, times
    /// [`Self::shut`].
    pub half_width: f64,
    /// How much of its face a folded or wilted blade still shows: the 2D's
    /// `1 - 0.55 fold - 0.18 droop` (droop only when positive).
    pub shut: f64,
    /// How much longer a blade lifted to the light is: `1 - 0.08 droop` for a
    /// negative droop, else 1.
    pub perk: f64,
    /// How far the midrib turns from base to tip, in radians, clockwise.
    pub bend: f64,
    /// The short stalk from the stem to the blade, where there is one.
    pub stalk: Option<[Point; 2]>,
    pub outline: Spline,
    /// The midrib, base to tip, with the blade's edges at each inner point.
    pub midrib: Vec<Point>,
    pub right_edge: Vec<Point>,
    pub left_edge: Vec<Point>,
    /// The drawn midrib vein, a smooth line, where there is one.
    pub rib: Option<Vec<Point>>,
    /// The side veins, each from the midrib toward an edge.
    pub veins: Vec<[Point; 2]>,
    /// The pale patch down the middle, where there is one.
    pub pale: Option<Lens>,
}

/// One leaflet of a compound leaf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    pub lens: Lens,
    /// How far it is turned from the line it grows from (the leaf's heading,
    /// or the rachis where a pinnate leaflet leaves it), in radians,
    /// clockwise: the leaflet's opening.
    pub angle: f64,
}

/// A trefoil, palmate or pinnate leaf.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Leaflets {
    pub form: &'static str,
    pub direction: Point,
    pub length: f64,
    /// The stalk, or a pinnate leaf's rachis, drawn as a smooth line.
    pub stalk: Line,
    pub leaflets: Vec<Leaflet>,
    /// The vein down each leaflet, where the leaf has veins.
    pub ribs: Vec<[Point; 2]>,
}

/// A fan leaf: one blade spread round its base.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Fan {
    pub direction: Point,
    pub length: f64,
    /// How far the fan opens either side of its heading, in radians.
    pub opening: f64,
    pub outline: Spline,
    pub ribs: Vec<[Point; 2]>,
}

/// A spray of needles from one point.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Needles {
    pub direction: Point,
    pub length: f64,
    /// How far the outer needles spread either side of the heading, in
    /// radians, before the blade's bend.
    pub spread: f64,
    /// Each needle from its base to its tip.
    pub needles: Vec<[Point; 2]>,
    /// The needle's stroke, and its edge drawn under it.
    pub width: f64,
    pub edge_width: f64,
}

/// A crozier: a coil drawn as two strokes, a thick one from the base and a
/// thinner one to the tip.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Crozier {
    pub direction: Point,
    pub length: f64,
    /// How tightly it coils: 1 at rest, up to 1.6 for the night.
    pub coil: f64,
    /// The two runs, each with its fill stroke's width.
    pub runs: Vec<Line>,
    /// How much wider each run's edge, drawn under it, is than the run.
    pub edge: f64,
}

/// One head of petals round a centre.
#[derive(Clone, Debug, PartialEq)]
pub struct FlowerHead {
    pub centre: Point,
    pub petals: Vec<Lens>,
    /// The flower's centre disc, where it draws one.
    pub disc: Option<Disc>,
}

/// A flower shut to a bud: the closed petals and two sepals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bud {
    pub bud: Lens,
    pub sepals: [Lens; 2],
}

/// A rose: a ball of petals with a swirl drawn on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Rose {
    pub ball: Disc,
    pub swirl: Spline,
}

/// A flower as one mood draws it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Flower {
    /// `daisy`, `star`, `tulip`, `bell`, `cluster`, `aster` or `rose`.
    pub form: &'static str,
    /// Where the flower sits: its node, lifted clear of the ground if need
    /// be.
    pub base: Point,
    pub direction: Point,
    /// How far open it is, 0 to 1.1; a flower under 0.2 is a bud.
    pub openness: f64,
    /// Whether this side of a pair flowers late, opening a third as far.
    pub late: bool,
    /// The closed bud, when the flower is drawn as one; every other field
    /// below is then empty.
    pub bud: Option<Bud>,
    /// The heads of petals: one, or three for a cluster; a tulip's three
    /// petals stand from its base.
    pub heads: Vec<FlowerHead>,
    /// A bell's outline.
    pub bell: Option<Spline>,
    pub rose: Option<Rose>,
    /// A rose's own outline round [`Rose::ball`]'s centre, where it is not
    /// that disc: from version 4 on.
    pub rim: Option<Spline>,
}

/// One berry on its stalk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Berry {
    pub stalk: [Point; 2],
    pub ball: Disc,
    /// The highlight drawn on it.
    pub shine: Disc,
}

/// A fruit.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Fruit {
    /// `berry`, `pair`, `drop` or `bean`.
    pub form: &'static str,
    /// Where it hangs from, lifted clear of the ground if need be.
    pub base: Point,
    /// The way it hangs.
    pub direction: Point,
    /// A berry, or the two of a pair.
    pub berries: Vec<Berry>,
    /// Each berry's own outline round its ball's centre, in the order of
    /// [`Self::berries`]: from version 4 on. Empty where each berry is its
    /// disc.
    pub rims: Vec<Spline>,
    /// A drop's or a bean's outline.
    pub outline: Option<Spline>,
}

/// A thorn on a stem: a triangle from its two base corners and its tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thorn {
    /// The first base corner, the tip and the second base corner.
    pub outline: [Point; 3],
}

/// One stem of a shoot.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Axis {
    pub tube: Tube,
    /// The axis this one branches from, and the point of it where it does;
    /// `None` for the shoot's own axis.
    pub parent: Option<(usize, usize)>,
    /// Whether the axis is welded to the body: the 2D draws a welded shoot's
    /// own axis as a mass of the body, under the body's one outline, rather
    /// than as a stem behind it.
    pub welded: bool,
    pub fill: Rgb,
}

/// One shoot on one side, as a mood grows it. The two of a pair are grown
/// separately and are not mirror images.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Shoot {
    /// Where it grows: `apex` (a stem on top that continues the body),
    /// `stalk` (the stalk a fruit hung from), `ear` or `arm` (a pair), or
    /// `tail`.
    pub place: &'static str,
    pub side: Side,
    /// Whether it is one of a pair, an `arm` or `ear` shoot grown on both
    /// sides.
    pub paired: bool,
    /// Whether the site is welded to the body; its own axis is then drawn
    /// as a body mass ([`Axis::welded`]).
    pub welded: bool,
    /// Whether this side of a pair flowers late.
    pub late: bool,
    pub axes: Vec<Axis>,
    pub organs: Vec<Organ>,
    /// What the shoot holds: the organs (indices into [`Self::organs`])
    /// growing from the tip of its own axis.
    pub held: Vec<usize>,
}

/// A body curl: a short limb welded under the body's outline, one-sided, as
/// a taproot's and a pod's tip curls.
#[derive(Clone, Debug, PartialEq)]
pub struct Curl {
    pub side: Side,
    pub tube: Tube,
}

/// A rosette's lobes in one mood, each welded to the body, and the crease
/// down each.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Lobes {
    pub lobes: Vec<Lens>,
    /// Each lobe's crease, a straight stroke.
    pub creases: Vec<[Point; 2]>,
    pub crease_width: f64,
}

/// The body: its outline and what is welded to it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Body {
    /// One of [`crate::BODY_KINDS`].
    pub kind: &'static str,
    /// The closed outline, mirror-symmetric about [`Self::axis_x`] unless it
    /// is a lopsided body as drawn ([`super::Layout::drawn_body`]).
    pub outline: Spline,
    pub axis_x: f64,
    /// The top and bottom of the even outline.
    pub top: f64,
    pub bottom: f64,
    /// The discs welded to it: a tuber's knobs, a berry's drupelets, a
    /// shrub's lobes.
    pub discs: Vec<Disc>,
    pub curls: Vec<Curl>,
    /// A rosette's lobes and creases at rest.
    pub lobes: Option<Lobes>,
}

/// One part of a root's support span.
#[derive(Clone, Debug, PartialEq)]
pub enum RootPiece {
    Tube(Tube),
    Disc(Disc),
}

/// What a root stands on: the disc on the floor and everything beyond it on
/// that root (a foot, toes, a curl, a nub, a skirt root's upward curl). A
/// mood moves none of it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct SupportSpan {
    pub floor: Disc,
    pub beyond: Vec<RootPiece>,
}

/// One root or leg as a mood draws it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Root {
    pub side: Side,
    /// Whether it is drawn behind everything, a shade darker: a quad's hind
    /// pair, a stilt's second pair.
    pub back: bool,
    /// `skirt` for a skirt root; otherwise the foot: `foot`, `toes`, `curl`
    /// or `nub`.
    pub foot: &'static str,
    /// Where it leaves the body.
    pub hip: Point,
    /// Where it bends, between hip and ankle.
    pub knee: Point,
    /// Where it meets its floor disc.
    pub ankle: Point,
    /// The leg from hip to ankle.
    pub leg: Tube,
    pub support: SupportSpan,
}

/// One element of the coat at a site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoatElement {
    /// Where it starts, a little inside the outline.
    pub root: Point,
    pub direction: Point,
    pub tip: Point,
    /// Half its width at the root: a thorn's or a bract's; 0 for a spine or
    /// a strand of fuzz, which are lines of [`Coat::line_width`].
    pub half_width: f64,
}

/// One place on the outline the coat grows from.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct CoatSite {
    pub side: Side,
    pub point: Point,
    /// The outline's outward normal there.
    pub normal: Point,
    /// The site's length against the coat's.
    pub length_factor: f64,
    pub elements: Vec<CoatElement>,
}

/// What grows along the edge of the body, as one mood draws it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Coat {
    /// `thorns`, `bracts`, `spines` or `fuzz`.
    pub kind: &'static str,
    /// The coat's length at rest.
    pub base_length: f64,
    /// Its length in this mood, the mood's bristle applied (half as much for
    /// fuzz).
    pub length: f64,
    /// The stroke a spine or a strand of fuzz is drawn with, or a thorn's or
    /// bract's outline.
    pub line_width: f64,
    pub fill: Option<Rgb>,
    /// The sites on the right, then their mirror images on the left.
    pub sites: Vec<CoatSite>,
}

/// One eye of the face as a mood draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub centre: Point,
    /// Half the eye's drawn width and height.
    pub half_width: f64,
    pub half_height: f64,
    /// Whether the mood draws it open, so that a blink shuts it.
    pub open: bool,
}

/// Maps the 2D's own coordinates to the canvas: `origin + scale * p`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub(crate) origin: Point,
    pub(crate) scale: f64,
}

impl Frame {
    pub(crate) fn point(&self, p: [f64; 2]) -> Point {
        (
            self.origin.0 + self.scale * p[0],
            self.origin.1 + self.scale * p[1],
        )
    }

    pub(crate) fn len(&self, l: f64) -> f64 {
        self.scale * l
    }

    pub(crate) fn points(&self, pts: &[[f64; 2]]) -> Vec<Point> {
        pts.iter().map(|&p| self.point(p)).collect()
    }

    pub(crate) fn segment(&self, s: [[f64; 2]; 2]) -> [Point; 2] {
        [self.point(s[0]), self.point(s[1])]
    }

    pub(crate) fn disc(&self, c: [f64; 2], r: f64) -> Disc {
        Disc {
            centre: self.point(c),
            radius: self.len(r),
        }
    }

    pub(crate) fn lens(&self, at: [f64; 2], dir: [f64; 2], len: f64, wid: f64, round: f64) -> Lens {
        Lens {
            base: self.point(at),
            direction: (dir[0], dir[1]),
            length: self.len(len),
            half_width: self.len(wid),
            roundness: round,
        }
    }

    pub(crate) fn tube(&self, axis: &[[f64; 3]]) -> Tube {
        Tube {
            points: axis.iter().map(|p| self.point([p[0], p[1]])).collect(),
            widths: axis.iter().map(|p| self.len(p[2])).collect(),
        }
    }

    pub(crate) fn spline(&self, pts: &[crate::geometry::Pt], closed: bool) -> Spline {
        Spline {
            points: pts
                .iter()
                .map(|p| SplinePoint {
                    point: self.point([p.x, p.y]),
                    tension: p.t.unwrap_or(1.0),
                })
                .collect(),
            closed,
        }
    }
}

/// A direction as a point pair.
pub(crate) fn dir(v: [f64; 2]) -> Point {
    (v[0], v[1])
}
