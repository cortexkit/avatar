//! Fitting a creature shown alone to its own 2D picture: the camera that
//! shows its rest pose where, and as large as, its 2D drawing shows it in
//! a square of the frame, and how far beyond that square everything it
//! does reaches.
//!
//! The camera stands on a fixed ray, at a yaw and pitch ([`Bearing`]),
//! looking back along it at the middle of the creature's rest pose,
//! through the stage's field of view ([`FOV_Y`]); only its distance
//! changes. Its distance gives the rest pose's projected silhouette the
//! height of the drawing's ink box mapped into the square, and a lens
//! shift ([`Camera::shift`]) then moves the whole image so the silhouette
//! takes the box's bottom and horizontal centre ([`fit`]); its width
//! follows the view. Because the eye never leaves the ray, the creature
//! looks the same wherever the square sits in the frame, as its 2D
//! picture does, and only the square's size against the frame's height
//! changes the perspective.
//!
//! Every quantity a fit or a projection needs is an extreme of a
//! linear-fractional function of a point's coordinates along the camera's
//! right, up and forward directions, so a set of points is kept as the
//! corners of two convex hulls, of (right, forward) and of (up, forward)
//! ([`Silhouette`]), and each extreme is exact. The distance is the root of
//! the silhouette's height, which falls as the eye backs off, found by
//! Newton's steps kept within a bracket; the shift then comes in closed
//! form.
//!
//! A frame may leave less room round the square than what the creature
//! does reaches ([`margins`]). Such a creature is shrunk to fit
//! ([`PictureFit::fit_within`]): the eye backs off along the same ray until
//! everything it reaches projects inside the frame, and the lens shift
//! keeps its rest pose's bottom and horizontal centre where the picture
//! puts them, so it is drawn a little smaller than its picture rather than
//! leaving the frame. The distance comes from a bisection of a fixed
//! number of steps ([`Fitted::shrunk_within`]), each step placing the
//! camera exactly.

use std::f64::consts::PI;

use avatar_small_robots::Mood;
use avatar_svg::wild::math;

use super::camera::{posed, Camera, FOV_Y};
use super::{Model, Picture};
use crate::motion::Actor;

/// The view heights [`margins`] holds the reach within: from the grown
/// square's height to this many times it, besides the far limit.
pub const LARGEST_VIEW: f64 = 4.0;

/// The view heights, as multiples of the grown square's height, that
/// [`margins`] fits the creature in.
pub const VIEW_SIZES: [f64; 7] = [1.0, 1.25, 1.5, 2.0, 2.5, 3.0, LARGEST_VIEW];

/// How far in front of the eye, as a share of the eye's distance from
/// the point it looks at, a fitted point must lie: the renderer's near
/// clip plane (`avatar_3d_wgpu::view::View::clip_range`).
const NEAR: f64 = 1.0 / 50.0;

/// How far, as a share of the square's edge, a creature's margins may
/// exceed the room a frame leaves round the square before
/// [`PictureFit::fit_within`] shrinks it: rounding only. A frame a whole
/// number of pixels high and wide, grown from the square by the margins,
/// can leave a side a rounding error short of them.
const ROUNDING: f64 = 1e-9;

/// The steps of the bisection [`Fitted::shrunk_within`] finds a shrunk
/// camera's distance by. Each halves the range of the eye's nearness (the
/// unshrunk distance over the distance tried) the answer lies in, so the
/// camera found is within 2^-48 of that range's width of the nearest that
/// holds the reach.
pub const SHRINK_STEPS: u32 = 48;

/// A square in a frame: the x and y of its top-left corner and its edge,
/// in the frame's units, with x to the right and y down from the frame's
/// top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Square {
    /// Its left edge's distance from the frame's left edge.
    pub x: f64,
    /// Its top edge's distance below the frame's top edge.
    pub y: f64,
    /// Its edge.
    pub edge: f64,
}

/// How far what a creature does reaches beyond its picture's square once
/// fitted, on each side, as a share of the square's edge: 0 or more.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margins {
    /// Above the square.
    pub top: f64,
    /// Left of the square.
    pub left: f64,
    /// Right of the square.
    pub right: f64,
    /// Below the square.
    pub bottom: f64,
}

impl Margins {
    /// The larger of the two on each side.
    pub fn max(self, other: Self) -> Self {
        Self {
            top: self.top.max(other.top),
            left: self.left.max(other.left),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// Whether no side of `self` lies further out than `other`'s.
    fn within(&self, other: &Self) -> bool {
        self.top <= other.top
            && self.left <= other.left
            && self.right <= other.right
            && self.bottom <= other.bottom
    }
}

/// The directions a camera at a yaw and pitch looks along, as the stage
/// camera's (`camera::frame_box`) are, and the point coordinates along
/// them are measured from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bearing {
    origin: [f64; 3],
    right: [f64; 3],
    up: [f64; 3],
    forward: [f64; 3],
}

impl Bearing {
    /// The camera seen from `yaw_deg` degrees round from the front (+z)
    /// toward +x and `pitch_deg` degrees above the floor, looking back
    /// toward the creature, with +y up, measuring from `origin`.
    ///
    /// # Panics
    ///
    /// Panics unless both angles are finite and the pitch is not straight
    /// up or down.
    pub fn new(yaw_deg: f64, pitch_deg: f64, origin: [f64; 3]) -> Self {
        assert!(
            yaw_deg.is_finite() && pitch_deg.is_finite(),
            "Bearing::new: the yaw and pitch must be finite, not {yaw_deg} and {pitch_deg}"
        );
        // Whole turns are taken off in degrees first, as frame_box does,
        // so `math::sin` and `math::cos` only see angles within one turn.
        let (az, el) = (
            (yaw_deg % 360.0) * PI / 180.0,
            (pitch_deg % 360.0) * PI / 180.0,
        );
        let level = math::cos(el);
        assert!(
            level != 0.0,
            "Bearing::new: a pitch of {pitch_deg} degrees looks straight along the camera's up"
        );
        let toward_eye = [math::sin(az) * level, math::sin(el), math::cos(az) * level];
        let forward = toward_eye.map(|v| -v);
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        Self {
            origin,
            right,
            up,
            forward,
        }
    }

    /// A model point's coordinates along the camera's right, up and
    /// forward directions, from the origin.
    pub fn local(&self, p: [f64; 3]) -> [f64; 3] {
        let v = sub(p, self.origin);
        [dot(v, self.right), dot(v, self.up), dot(v, self.forward)]
    }

    /// The model point at these coordinates.
    fn model(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        [0, 1, 2].map(|k| self.origin[k] + x * self.right[k] + y * self.up[k] + z * self.forward[k])
    }
}

/// A set of points as a fit and a projection through a fitted camera need
/// them: the corners of the convex hull of their (right, forward)
/// coordinates and of their (up, forward) coordinates along a
/// [`Bearing`]. Every extreme across or up of the points' projection
/// through a camera looking along the bearing lies at one of those
/// corners, so it is the same as over every point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Silhouette {
    across: Vec<[f64; 2]>,
    upward: Vec<[f64; 2]>,
}

impl Silhouette {
    /// The silhouette of `points`, model points, seen along `bearing`.
    pub fn new(bearing: &Bearing, points: impl IntoIterator<Item = [f64; 3]>) -> Self {
        let (mut across, mut upward) = (Vec::new(), Vec::new());
        for p in points {
            let [x, y, z] = bearing.local(p);
            across.push([x, z]);
            upward.push([y, z]);
        }
        Self {
            across: hull(across),
            upward: hull(upward),
        }
    }

    /// The silhouette of `points`, model points, seen along `bearing`,
    /// the same as [`Silhouette::new`] makes, for a set of thousands of
    /// points, such as a mesh's vertices: in each plane the points that lie
    /// well inside the octagon of the extreme points are dropped first
    /// ([`outer`]), so the hull sorts only the few left. No such point is a
    /// corner of the hull, so the corners are those of every point.
    fn of_many(bearing: &Bearing, points: &[[f64; 3]]) -> Self {
        let (mut across, mut upward) = (
            Vec::with_capacity(points.len()),
            Vec::with_capacity(points.len()),
        );
        for p in points {
            let [x, y, z] = bearing.local(*p);
            across.push([x, z]);
            upward.push([y, z]);
        }
        Self {
            across: hull(outer(across)),
            upward: hull(outer(upward)),
        }
    }

    /// Whether it holds no point.
    pub fn is_empty(&self) -> bool {
        self.across.is_empty()
    }
}

/// Of `points`, those that may be corners of their convex hull: every
/// point but those lying inside each edge of the octagon whose corners are
/// the points furthest along ±x, ±y, ±(x + y) and ±(x − y), by more than a
/// billionth of the points' extent. Those corners are points of the set,
/// in turn round the hull, so a point inside every edge lies inside their
/// polygon, within the hull and off its boundary, and so is no corner of
/// it. The margin is far more than the rounding of the test, so no corner
/// is ever dropped.
fn outer(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    /// The directions, counter-clockwise from +x.
    const DIRECTIONS: [[f64; 2]; 8] = [
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
        [-1.0, 0.0],
        [-1.0, -1.0],
        [0.0, -1.0],
        [1.0, -1.0],
    ];
    let Some(&first) = points.first() else {
        return points;
    };
    let mut corners = [first; 8];
    let mut furthest = [f64::NEG_INFINITY; 8];
    let mut extent: f64 = 0.0;
    for &p in &points {
        for (k, d) in DIRECTIONS.iter().enumerate() {
            let along = p[0] * d[0] + p[1] * d[1];
            if along > furthest[k] {
                furthest[k] = along;
                corners[k] = p;
            }
        }
        extent = extent.max(p[0].abs()).max(p[1].abs());
    }
    let margin = 1e-9 * extent;
    // Each edge as its start, its direction and its length; an edge whose
    // ends are the same point has none.
    let edges: Vec<([f64; 2], [f64; 2], f64)> = (0..8)
        .filter_map(|k| {
            let (a, b) = (corners[k], corners[(k + 1) % 8]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let length = (d[0] * d[0] + d[1] * d[1]).sqrt();
            (length > 0.0).then_some((a, d, length))
        })
        .collect();
    if edges.len() < 3 {
        return points;
    }
    points
        .into_iter()
        .filter(|p| {
            !edges
                .iter()
                .all(|(a, d, length)| d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0]) > margin * length)
        })
        .collect()
}

/// A camera fitted to a picture's square, on a [`Bearing`]'s ray, for a
/// frame `width` by `height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    bearing: Bearing,
    /// The eye's distance behind the bearing's origin, along its forward.
    distance: f64,
    /// The lens shift: where the origin lands, off the frame's centre, in
    /// normalised device units (−1 to 1 across the frame, +y up).
    shift: [f64; 2],
    width: f64,
    height: f64,
    /// The focal length in frame units: half the frame's height over the
    /// tangent of half the field of view.
    focal: f64,
    /// Where the rest silhouette's horizontal middle and its lowest point
    /// land in the frame, x and y in frame units, y down: the ink box's
    /// horizontal centre and bottom mapped into the square.
    ground: [f64; 2],
    /// The rest silhouette's height as a share of the ink box's: 1 unless
    /// shrunk ([`Fitted::shrunk_within`]).
    scale: f64,
}

impl Fitted {
    /// The camera: at its distance from the bearing's origin along the
    /// bearing's ray, looking at the origin, with +y up, [`FOV_Y`], the
    /// frame's aspect, the lens shift, and the frame's height rounded to a
    /// whole number as its height in pixels.
    pub fn camera(&self) -> Camera {
        Camera {
            eye: self.bearing.model([0.0, 0.0, -self.distance]),
            target: self.bearing.origin,
            up: [0.0, 1.0, 0.0],
            fov_y_degrees: FOV_Y,
            aspect: self.width / self.height,
            height_px: self.height.round().clamp(0.0, f64::from(u32::MAX)) as u32,
            shift: self.shift,
        }
    }

    /// How tall the rest silhouette is drawn, as a share of the ink box's
    /// height mapped into the square: 1 for the camera [`fit`] places, less
    /// once shrunk ([`Fitted::shrunk_within`]).
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// This camera, or the camera that stands further back on the same ray
    /// until every point of `reach` projects inside the frame, `rest` being
    /// the silhouette this camera was fitted to ([`fit`]). The shrunk
    /// camera keeps the yaw, pitch and field of view, and its lens shift is
    /// worked out afresh, as [`fit`] works it out, so the rest silhouette
    /// keeps the bottom and horizontal centre the fit gave it and only its
    /// height shrinks, by [`Fitted::scale`].
    ///
    /// Unchanged, bit for bit, when `reach` already projects inside the
    /// frame. Otherwise the distance comes from a bisection of
    /// [`SHRINK_STEPS`] steps over the eye's nearness, this camera's
    /// distance over the distance tried: from 0, the eye infinitely far,
    /// where everything shrinks to the rest silhouette's ground point (its
    /// bottom at its horizontal centre), to 1, this camera. Each step places
    /// the camera exactly and checks the reach's projection against the
    /// frame, and the bisection keeps the nearer end that holds it, so the
    /// camera returned always holds the reach. Where how far the reach
    /// extends past the ground point only falls as the eye backs off, as
    /// it does unless part of the reach lies far behind the rest
    /// silhouette, that camera is the nearest that holds the reach, the
    /// least shrink, to within one step. Perspective makes a closed form
    /// awkward: the lens shift follows the rest silhouette's own extremes,
    /// so each side's limit is a root of a cubic in the distance for every
    /// set of points that can decide it.
    ///
    /// Unchanged too when no distance holds the reach, which happens when
    /// the ground point lies on or outside the frame's edge, such as with
    /// the picture's square partly outside the frame.
    pub fn shrunk_within(&self, rest: &Silhouette, reach: &Silhouette) -> Self {
        let holds = |fitted: &Self| {
            fitted.extent(reach).is_some_and(|[l, t, r, b]| {
                l >= 0.0 && t >= 0.0 && r <= fitted.width && b <= fitted.height
            })
        };
        let [x, y] = self.ground;
        let ground_inside = x > 0.0 && x < self.width && y > 0.0 && y < self.height;
        if holds(self) || !ground_inside || rest.is_empty() {
            return *self;
        }
        let height = spread(&rest.upward, self.distance);
        let (mut near, mut far) = (1.0, 0.0);
        let mut best = None;
        for _ in 0..SHRINK_STEPS {
            let nearness = 0.5 * (near + far);
            let distance = self.distance / nearness;
            let mut shrunk = place(
                rest,
                &self.bearing,
                distance,
                self.ground,
                [self.width, self.height],
                self.focal,
            );
            shrunk.scale = self.scale * spread(&rest.upward, distance) / height;
            if holds(&shrunk) {
                far = nearness;
                best = Some(shrunk);
            } else {
                near = nearness;
            }
        }
        best.unwrap_or(*self)
    }

    /// The box round `silhouette`'s points projected into the frame: left,
    /// top, right and bottom in frame units, y down. `None` when a point
    /// lies within the near clip distance of the eye or behind it.
    pub fn extent(&self, silhouette: &Silhouette) -> Option<[f64; 4]> {
        let d = self.distance;
        let [x0, y0] = [
            0.5 * self.width * (1.0 + self.shift[0]),
            0.5 * self.height * (1.0 - self.shift[1]),
        ];
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for &[x, z] in &silhouette.across {
            if z + d < NEAR * d {
                return None;
            }
            let px = x0 + self.focal * x / (z + d);
            lo[0] = lo[0].min(px);
            hi[0] = hi[0].max(px);
        }
        for &[y, z] in &silhouette.upward {
            if z + d < NEAR * d {
                return None;
            }
            let py = y0 - self.focal * y / (z + d);
            lo[1] = lo[1].min(py);
            hi[1] = hi[1].max(py);
        }
        (lo[0] <= hi[0]).then_some([lo[0], lo[1], hi[0], hi[1]])
    }
}

/// The camera on `bearing`'s ray that shows `rest`, a creature's rest
/// silhouette, in a frame `width` by `height` with the height, the bottom
/// and the horizontal centre of `ink`, its picture's ink box as shares of
/// the square ([`Picture::ink_in_square`]: left, top, right, bottom),
/// mapped into `square`. The field of view is [`FOV_Y`]; the eye stays on
/// the ray and looks at the bearing's origin, its distance sets the
/// height, and its lens shift places the image.
///
/// `None` when no camera can: the frame, the square or the ink box has no
/// height, `rest` has no points or does not straddle the origin up and
/// down, or the silhouette could only take that height with the eye
/// within the near clip distance of a point.
pub fn fit(
    rest: &Silhouette,
    bearing: &Bearing,
    ink: [f64; 4],
    width: f64,
    height: f64,
    square: Square,
) -> Option<Fitted> {
    let valid = [width, height, square.x, square.y, square.edge]
        .iter()
        .chain(&ink)
        .all(|v| v.is_finite())
        && width > 0.0
        && height > 0.0
        && square.edge > 0.0
        && ink[3] > ink[1];
    if !valid || rest.is_empty() {
        return None;
    }
    let focal = 0.5 * height / tan(0.5 * FOV_Y);
    let distance = solve_distance(&rest.upward, (ink[3] - ink[1]) * square.edge / focal)?;
    let ground = [
        square.x + 0.5 * (ink[0] + ink[2]) * square.edge,
        square.y + ink[3] * square.edge,
    ];
    Some(place(
        rest,
        bearing,
        distance,
        ground,
        [width, height],
        focal,
    ))
}

/// The camera on `bearing`'s ray `distance` behind its origin, in a frame
/// `size` (width, height) with focal length `focal` in frame units, whose
/// lens shift puts `rest`'s horizontal middle and lowest point at
/// `ground`, x and y in frame units, y down. Its scale is 1.
fn place(
    rest: &Silhouette,
    bearing: &Bearing,
    distance: f64,
    ground: [f64; 2],
    [width, height]: [f64; 2],
    focal: f64,
) -> Fitted {
    // Where the lowest point and the middle across land with no shift,
    // relative to the frame's centre, in frame units.
    let lowest = rest
        .upward
        .iter()
        .map(|&[y, z]| y / (z + distance))
        .fold(f64::INFINITY, f64::min);
    let (left, right) = rest
        .across
        .iter()
        .map(|&[x, z]| x / (z + distance))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    let [centre, bottom] = ground;
    let shift = [
        (centre - 0.5 * width - focal * 0.5 * (left + right)) / (0.5 * width),
        (0.5 * height - focal * lowest - bottom) / (0.5 * height),
    ];
    Fitted {
        bearing: *bearing,
        distance,
        shift,
        width,
        height,
        focal,
        ground,
        scale: 1.0,
    }
}

/// How far apart the highest and the lowest of `points`' projections lie,
/// `y / (z + distance)` for each point's (up, forward) coordinates
/// `(y, z)`: the height of their projection over the focal length.
fn spread(points: &[[f64; 2]], distance: f64) -> f64 {
    let (lo, hi) = points
        .iter()
        .map(|&[y, z]| y / (z + distance))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    hi - lo
}

/// The eye's distance `d` behind the origin at which the highest and the
/// lowest of `points`' projections, `y / (z + d)` for each point's
/// (up, forward) coordinates `(y, z)`, lie `height` apart. With the
/// origin between the highest and lowest point, that spread falls as the
/// eye backs off, so the distance is its one root: Newton's steps solve it,
/// kept within a bracket that halves when a step would leave it. `None`
/// when the points do not straddle the origin, or the spread is still
/// short of `height` with the eye at the near clip distance.
fn solve_distance(points: &[[f64; 2]], height: f64) -> Option<f64> {
    let ys = points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[0]), hi.max(p[0]))
        });
    if !(ys.0 < 0.0 && ys.1 > 0.0 && height > 0.0) {
        return None;
    }
    // The spread and its slope at `d`.
    let at = |d: f64| {
        let (mut lo, mut hi) = ((f64::INFINITY, 0.0), (f64::NEG_INFINITY, 0.0));
        for &[y, z] in points {
            let v = y / (z + d);
            if v < lo.0 {
                lo = (v, -y / ((z + d) * (z + d)));
            }
            if v > hi.0 {
                hi = (v, -y / ((z + d) * (z + d)));
            }
        }
        (hi.0 - lo.0, hi.1 - lo.1)
    };
    let nearest = points.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    // The nearest the eye may come: every point at least the near clip
    // distance in front of it.
    let mut lo = (-nearest / (1.0 - NEAR)).max(0.0) * (1.0 + 1e-9) + f64::MIN_POSITIVE;
    if at(lo).0 < height {
        return None;
    }
    let mut hi = lo.max(1.0);
    while at(hi).0 > height {
        hi *= 2.0;
        if !hi.is_finite() {
            return None;
        }
    }
    let mut d = 0.5 * (lo + hi);
    for _ in 0..200 {
        let (spread, slope) = at(d);
        if spread == height {
            return Some(d);
        }
        if spread > height {
            lo = d;
        } else {
            hi = d;
        }
        let step = d + (height - spread) / slope;
        let next = if step > lo && step < hi {
            step
        } else {
            0.5 * (lo + hi)
        };
        if next == d {
            return Some(d);
        }
        d = next;
    }
    Some(d)
}

/// How far `reach`, the points everything a creature does reaches,
/// extends beyond its picture's square when its rest silhouette `rest` is
/// fitted along `bearing` to `ink`, the ink box as shares of the square:
/// the most on each side over every view the margins promise, so that a
/// host whose view holds the square grown by these margins keeps every
/// point of `reach` in view.
///
/// A fitted camera stands on the bearing's ray and places the square by
/// its lens shift, so the creature's image is the same wherever the square
/// sits and however wide the view is; only the eye's distance changes it,
/// which the view's height against the square's edge sets, and a taller
/// view moves the eye back and flattens the perspective a little. The
/// margins are the most each side needs over views from the grown square's
/// height to [`LARGEST_VIEW`] times it, sampled at [`VIEW_SIZES`], and the
/// far limit, where the eye stands so far off that the projection is
/// parallel. Because the views depend on the margins, the margins are
/// grown until they hold for the views of their own grown square.
///
/// `None` when the creature cannot be fitted in one of those views
/// ([`fit`]).
pub fn margins(
    rest: &Silhouette,
    reach: &Silhouette,
    bearing: &Bearing,
    ink: [f64; 4],
) -> Option<Margins> {
    let far = far_margins(rest, reach, ink)?;
    let mut held = far;
    // Each round fits in the views of the margins held so far; the
    // margins only grow, and a round that grows none ends it.
    for _ in 0..64 {
        let grown = [1.0 + held.left + held.right, 1.0 + held.top + held.bottom];
        let mut needed = far;
        for k in VIEW_SIZES {
            let square = Square {
                x: held.left,
                y: held.top,
                edge: 1.0,
            };
            let fitted = fit(rest, bearing, ink, grown[0], k * grown[1], square)?;
            let [l, t, r, b] = fitted.extent(reach)?;
            needed = needed.max(Margins {
                top: square.y - t,
                left: square.x - l,
                right: r - (square.x + 1.0),
                bottom: b - (square.y + 1.0),
            });
        }
        if needed.within(&held) {
            return Some(held);
        }
        held = held.max(needed);
    }
    Some(held)
}

/// The margins in the far limit, where the projection is parallel along
/// the bearing: the rest silhouette scaled to the ink box's height, its
/// bottom on the box's bottom and its middle across on the box's middle.
fn far_margins(rest: &Silhouette, reach: &Silhouette, ink: [f64; 4]) -> Option<Margins> {
    let range = |points: &[[f64; 2]]| {
        points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[0]), hi.max(p[0]))
            })
    };
    let (rest_x, rest_y) = (range(&rest.across), range(&rest.upward));
    let (reach_x, reach_y) = (range(&reach.across), range(&reach.upward));
    let scale = (ink[3] - ink[1]) / (rest_y.1 - rest_y.0);
    if !(scale.is_finite() && scale > 0.0) || reach.is_empty() {
        return None;
    }
    let middle = 0.5 * (rest_x.0 + rest_x.1);
    let across = |x: f64| 0.5 * (ink[0] + ink[2]) + scale * (x - middle);
    let down = |y: f64| ink[3] - scale * (y - rest_y.0);
    Some(Margins {
        top: (-down(reach_y.1)).max(0.0),
        left: (-across(reach_x.0)).max(0.0),
        right: (across(reach_x.1) - 1.0).max(0.0),
        bottom: (down(reach_y.0) - 1.0).max(0.0),
    })
}

/// Every vertex of `model` in its neutral rest pose: the pose an actor in
/// the neutral mood holds at its start with the idle layer off, each
/// vertex carried as [`posed`] carries it.
pub fn rest_points(model: &Model) -> Vec<[f64; 3]> {
    let pose = Actor::new(model, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    model
        .parts
        .iter()
        .flat_map(|part| {
            let pose = &pose;
            (0..part.mesh.positions.len()).map(move |i| posed(model, part, i, pose))
        })
        .collect()
}

/// A creature fitted to its own picture, as plain data: everything a
/// camera fitted to the picture and the margins need, worked out once.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureFit {
    /// The creature's picture.
    pub picture: Picture,
    /// The directions the camera looks along.
    pub bearing: Bearing,
    /// The rest pose's silhouette ([`rest_points`]).
    pub rest: Silhouette,
    /// The silhouette of the reach box's corners and the extra points
    /// given.
    pub reach: Silhouette,
    /// [`margins`] of the reach, or `None` when they could not be fitted.
    pub margins: Option<Margins>,
    /// The pitch in degrees the camera looks from, which
    /// [`PictureFit::turned`] keeps.
    pitch: f64,
    /// The reach box's corners and the extra points given, in model space,
    /// which [`PictureFit::turned`] sees from another yaw.
    reach_points: Vec<[f64; 3]>,
}

impl PictureFit {
    /// The fit of `model` seen from `yaw_deg` and `pitch_deg`: its
    /// [`Model::picture`], its [`rest_points`] and the corners of its
    /// [`Model::reach`] box with `extra` points (a ground shadow's, say),
    /// and their [`margins`] with the ink box spanning the whole canvas
    /// as the picture's own. Works out the picture and the reach box if
    /// they are not yet. `None` when the model has no picture.
    pub fn new(model: &Model, yaw_deg: f64, pitch_deg: f64, extra: &[[f64; 3]]) -> Option<Self> {
        let picture = model.picture()?;
        let points = rest_points(model);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if points.is_empty() {
            return None;
        }
        let origin = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1]), 0.0];
        let bearing = Bearing::new(yaw_deg, pitch_deg, origin);
        let rest = Silhouette::new(&bearing, points);
        let box_ = model.reach();
        let corners = (0..8).map(|i| {
            [0, 1, 2].map(|k| {
                if i >> k & 1 == 0 {
                    box_.lo[k]
                } else {
                    box_.hi[k]
                }
            })
        });
        let reach_points: Vec<[f64; 3]> = corners.chain(extra.iter().copied()).collect();
        let reach = Silhouette::new(&bearing, reach_points.iter().copied());
        let margins = margins(&rest, &reach, &bearing, picture.ink_in_square(None));
        Some(Self {
            picture,
            bearing,
            rest,
            reach,
            margins,
            pitch: pitch_deg,
            reach_points,
        })
    }

    /// The same creature's fit seen from `yaw_deg` degrees instead, at the
    /// same pitch and looking at the same point: the rest pose's and the
    /// reach's silhouettes and their margins worked out afresh along the
    /// turned bearing, as [`PictureFit::new`] works them out at that yaw.
    /// `model` is the model this fit was made of; its rest vertices are
    /// posed again ([`rest_points`]). Quick enough for a frame: for a
    /// creature of a few thousand vertices, posing them and taking their
    /// silhouette ([`Silhouette::of_many`]) is the most of it.
    ///
    /// # Panics
    ///
    /// Panics unless `yaw_deg` is finite.
    pub fn turned(&self, model: &Model, yaw_deg: f64) -> Self {
        let bearing = Bearing::new(yaw_deg, self.pitch, self.bearing.origin);
        let rest = Silhouette::of_many(&bearing, &rest_points(model));
        let reach = Silhouette::new(&bearing, self.reach_points.iter().copied());
        let margins = margins(&rest, &reach, &bearing, self.picture.ink_in_square(None));
        Self {
            picture: self.picture,
            bearing,
            rest,
            reach,
            margins,
            pitch: self.pitch,
            reach_points: self.reach_points.clone(),
        }
    }

    /// The camera that fits the rest pose to the picture shown in
    /// `square` of a frame `width` by `height` ([`fit`]), the picture drawn
    /// `picture_px` pixels across ([`Picture::ink_in_square`]).
    pub fn fit(
        &self,
        width: f64,
        height: f64,
        square: Square,
        picture_px: Option<u32>,
    ) -> Option<Fitted> {
        let ink = self.picture.ink_in_square(picture_px);
        fit(&self.rest, &self.bearing, ink, width, height, square)
    }

    /// The camera [`PictureFit::fit`] places, shrunk when the frame leaves
    /// less room round the square than the creature's margins need on some
    /// side (by more than rounding), or when the margins could not be
    /// worked out: then it stands back until every point of the reach
    /// projects inside the frame, the least it must, and the rest pose is
    /// drawn smaller than its picture, on the picture's ground line and
    /// centred on its ink box ([`Fitted::shrunk_within`]). A creature whose
    /// margins fit the room, or whose reach the frame holds as fitted,
    /// keeps [`PictureFit::fit`]'s camera bit for bit, and so does one
    /// whose rest pose's bottom centre lies on or outside the frame's edge,
    /// which no shrink brings the reach inside. `None` when
    /// [`PictureFit::fit`] is.
    pub fn fit_within(
        &self,
        width: f64,
        height: f64,
        square: Square,
        picture_px: Option<u32>,
    ) -> Option<Fitted> {
        let fitted = self.fit(width, height, square, picture_px)?;
        let edge = square.edge;
        // The room the frame leaves on each side of the square, as a share
        // of its edge, with the rounding allowed.
        let room = Margins {
            top: square.y / edge + ROUNDING,
            left: square.x / edge + ROUNDING,
            right: (width - square.x) / edge - 1.0 + ROUNDING,
            bottom: (height - square.y) / edge - 1.0 + ROUNDING,
        };
        Some(match self.margins {
            Some(margins) if margins.within(&room) => fitted,
            _ => fitted.shrunk_within(&self.rest, &self.reach),
        })
    }
}

/// The corners of the convex hull of `points`, by Andrew's monotone
/// chain, leaving out points on an edge.
fn hull(mut points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len() + 1);
    for pass in 0..2 {
        let start = out.len();
        let ordered: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
            Box::new(points.iter())
        } else {
            Box::new(points.iter().rev())
        };
        for &p in ordered {
            while out.len() >= start + 2 && turn(out[out.len() - 2], out[out.len() - 1], p) <= 0.0 {
                out.pop();
            }
            out.push(p);
        }
        // Each chain's last point is the other's first.
        out.pop();
    }
    out
}

/// The tangent of an angle in degrees, from `math::sin` and `math::cos`.
fn tan(degrees: f64) -> f64 {
    let a = degrees * PI / 180.0;
    math::sin(a) / math::cos(a)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box of points 2 wide, 3 high and 1 deep standing on the floor.
    fn block() -> Vec<[f64; 3]> {
        (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { -1.0 } else { 1.0 },
                    if i & 2 == 0 { 0.0 } else { 3.0 },
                    if i & 4 == 0 { -0.5 } else { 0.5 },
                ]
            })
            .collect()
    }

    /// The box round `points` projected through `camera` into a frame
    /// `width` by `height`, as the camera's own projection places them.
    fn projected(camera: &Camera, points: &[[f64; 3]], width: f64, height: f64) -> [f64; 4] {
        let mut out = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in points {
            let q = camera.project(*p);
            let (x, y) = ((q[0] + 1.0) * 0.5 * width, (1.0 - q[1]) * 0.5 * height);
            out = [out[0].min(x), out[1].min(y), out[2].max(x), out[3].max(y)];
        }
        out
    }

    #[test]
    fn a_fitted_rest_pose_takes_the_inks_height_bottom_and_centre_anywhere_in_the_frame() {
        let points = block();
        let bearing = Bearing::new(28.0, 12.0, [0.0, 1.5, 0.0]);
        let rest = Silhouette::new(&bearing, points.clone());
        let ink = [0.2, 0.1, 0.7, 0.95];
        for (width, height, square) in [
            (
                300.0,
                400.0,
                Square {
                    x: 6.0,
                    y: 60.0,
                    edge: 288.0,
                },
            ),
            (
                900.0,
                300.0,
                Square {
                    x: 0.0,
                    y: 12.0,
                    edge: 288.0,
                },
            ),
            (
                1200.0,
                1600.0,
                Square {
                    x: 900.0,
                    y: 1300.0,
                    edge: 288.0,
                },
            ),
        ] {
            let fitted = fit(&rest, &bearing, ink, width, height, square).unwrap();
            let camera = fitted.camera();
            let [l, t, r, b] = projected(&camera, &points, width, height);
            let want_top = square.y + ink[1] * square.edge;
            let want_bottom = square.y + ink[3] * square.edge;
            let want_centre = square.x + 0.5 * (ink[0] + ink[2]) * square.edge;
            assert!((t - want_top).abs() < 1e-6, "top {t} for {want_top}");
            assert!(
                (b - want_bottom).abs() < 1e-6,
                "bottom {b} for {want_bottom}"
            );
            assert!(
                (0.5 * (l + r) - want_centre).abs() < 1e-6,
                "centre {} for {want_centre}",
                0.5 * (l + r)
            );
            let extent = fitted.extent(&rest).unwrap();
            for (k, v) in [l, t, r, b].into_iter().enumerate() {
                assert!(
                    (extent[k] - v).abs() < 1e-6,
                    "{extent:?} against {:?}",
                    [l, t, r, b]
                );
            }
        }
    }

    /// Points by xorshift from `seed`, each coordinate in 0..1.
    fn scatter(seed: u32, count: usize) -> Vec<[f64; 3]> {
        let mut x = seed | 1;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            f64::from(x) / f64::from(u32::MAX)
        };
        (0..count).map(|_| [next(), next(), next()]).collect()
    }

    #[test]
    fn a_silhouette_of_many_points_has_the_corners_of_all_of_them() {
        // Points filling a box, with its corners twice over; points on an
        // ellipsoid, every one near the outline; and a few points.
        let mut filled: Vec<[f64; 3]> = scatter(7, 4000)
            .into_iter()
            .map(|[x, y, z]| [2.0 * x - 1.0, 3.0 * y, z - 0.5])
            .collect();
        filled.extend(block());
        filled.extend(block());
        let shell: Vec<[f64; 3]> = scatter(11, 4000)
            .into_iter()
            .filter_map(|p| {
                let v = p.map(|c| 2.0 * c - 1.0);
                let length = dot(v, v).sqrt();
                (length > 0.1).then(|| {
                    [
                        v[0] / length,
                        1.5 + 1.5 * v[1] / length,
                        0.4 * v[2] / length,
                    ]
                })
            })
            .collect();
        let few = block()[..3].to_vec();
        for points in [&filled, &shell, &few] {
            for yaw in [0.0, 7.5, 11.0, 28.0, -40.0] {
                let bearing = Bearing::new(yaw, 12.0, [0.0, 1.5, 0.0]);
                assert_eq!(
                    Silhouette::of_many(&bearing, points),
                    Silhouette::new(&bearing, points.iter().copied()),
                    "{} points from {yaw}",
                    points.len()
                );
            }
        }
        // Most of the points filling the box are dropped before the hull.
        let bearing = Bearing::new(11.0, 12.0, [0.0, 1.5, 0.0]);
        let across: Vec<[f64; 2]> = filled
            .iter()
            .map(|p| {
                let [x, _, z] = bearing.local(*p);
                [x, z]
            })
            .collect();
        let kept = outer(across).len();
        assert!(kept < filled.len() / 4, "{kept} of {} kept", filled.len());
    }

    #[test]
    fn the_hull_keeps_the_corners_and_drops_the_inside_and_the_edges() {
        let points = vec![
            [0.0, 0.0],
            [2.0, 0.0],
            [1.0, 0.0],
            [2.0, 2.0],
            [0.0, 2.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        let mut corners = hull(points);
        corners.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        assert_eq!(
            corners,
            vec![[0.0, 0.0], [0.0, 2.0], [2.0, 0.0], [2.0, 2.0]]
        );
    }

    #[test]
    fn margins_hold_the_reach_in_every_view_they_promise() {
        let points = block();
        let bearing = Bearing::new(11.0, 12.0, [0.0, 1.5, 0.0]);
        let rest = Silhouette::new(&bearing, points);
        // A reach box wider, taller and deeper than the rest pose.
        let reach_points: Vec<[f64; 3]> = (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { -2.6 } else { 2.4 },
                    if i & 2 == 0 { 0.0 } else { 3.6 },
                    if i & 4 == 0 { -0.9 } else { 1.2 },
                ]
            })
            .collect();
        let reach = Silhouette::new(&bearing, reach_points.clone());
        let ink = [0.25, 0.1, 0.75, 0.9];
        let m = margins(&rest, &reach, &bearing, ink).unwrap();
        // The reach box stands on the floor as the rest pose does, so it
        // may need no room below the square, whose bottom lies below the
        // ink's.
        assert!(m.left > 0.0 && m.right > 0.0 && m.top > 0.0, "{m:?}");
        let grown = [1.0 + m.left + m.right, 1.0 + m.top + m.bottom];
        for kw in [1.0, 1.1, 1.7, 3.3, 4.0] {
            for kh in [1.0, 1.4, 2.2, 3.9] {
                let (width, height) = (kw * grown[0] * 288.0, kh * grown[1] * 288.0);
                for fx in [0.0, 0.3, 0.5, 1.0] {
                    for fy in [0.0, 0.6, 1.0] {
                        let square = Square {
                            x: (m.left + fx * (kw - 1.0) * grown[0]) * 288.0,
                            y: (m.top + fy * (kh - 1.0) * grown[1]) * 288.0,
                            edge: 288.0,
                        };
                        let fitted = fit(&rest, &bearing, ink, width, height, square).unwrap();
                        let [l, t, r, b] =
                            projected(&fitted.camera(), &reach_points, width, height);
                        let slack = 1e-6;
                        assert!(l >= square.x - m.left * 288.0 - slack, "left {l}");
                        assert!(t >= square.y - m.top * 288.0 - slack, "top {t}");
                        assert!(r <= square.x + (1.0 + m.right) * 288.0 + slack, "right {r}");
                        assert!(
                            b <= square.y + (1.0 + m.bottom) * 288.0 + slack,
                            "bottom {b}"
                        );
                    }
                }
            }
        }
    }

    /// A reach box wider, taller, deeper and lower than [`block`]'s rest
    /// pose, as a creature's reach is round its rest pose.
    fn reach_box() -> Vec<[f64; 3]> {
        (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { -2.6 } else { 2.4 },
                    if i & 2 == 0 { -0.6 } else { 3.6 },
                    if i & 4 == 0 { -0.9 } else { 1.2 },
                ]
            })
            .collect()
    }

    #[test]
    fn a_fit_whose_reach_leaves_the_frame_shrinks_on_its_ground_point_until_the_reach_fits() {
        let points = block();
        let bearing = Bearing::new(11.0, 12.0, [0.0, 1.5, 0.0]);
        let rest = Silhouette::new(&bearing, points.clone());
        let reach_points = reach_box();
        let reach = Silhouette::new(&bearing, reach_points.clone());
        let ink = [0.25, 0.1, 0.75, 0.9];
        let m = margins(&rest, &reach, &bearing, ink).unwrap();
        let needed = [m.top, m.left, m.right, m.bottom];
        assert!(needed.iter().all(|v| *v > 0.05), "{m:?}");
        let edge = 288.0;
        // Half the margins on one side, then on all four, and the margins
        // and a little more on the others.
        let one = |side: usize| std::array::from_fn(|k| k == side);
        for short in [one(0), one(1), one(2), one(3), [true; 4]] {
            let room: [f64; 4] = std::array::from_fn(|k| {
                if short[k] {
                    0.5 * needed[k]
                } else {
                    needed[k] + 0.1
                }
            });
            let square = Square {
                x: room[1] * edge,
                y: room[0] * edge,
                edge,
            };
            let width = (1.0 + room[1] + room[2]) * edge;
            let height = (1.0 + room[0] + room[3]) * edge;
            let fitted = fit(&rest, &bearing, ink, width, height, square).unwrap();
            let shrunk = fitted.shrunk_within(&rest, &reach);
            let scale = shrunk.scale();
            assert!(scale > 0.5 && scale < 1.0, "{short:?}: scale {scale}");

            let camera = shrunk.camera();
            let [l, t, r, b] = projected(&camera, &reach_points, width, height);
            let slack = 1e-9 * edge;
            assert!(
                l >= -slack && t >= -slack && r <= width + slack && b <= height + slack,
                "{short:?}: the reach spans {:?} in {width} by {height}",
                [l, t, r, b]
            );
            // The least shrink: the reach reaches the frame's edge.
            let gap = l.min(t).min(width - r).min(height - b);
            assert!(gap < 1e-6 * edge, "{short:?}: the reach stops {gap} short");

            // The rest pose keeps the ink box's bottom and centre and is
            // `scale` of its height.
            let [l, t, r, b] = projected(&camera, &points, width, height);
            let want_bottom = square.y + ink[3] * edge;
            let want_centre = square.x + 0.5 * (ink[0] + ink[2]) * edge;
            let want_height = scale * (ink[3] - ink[1]) * edge;
            assert!((b - want_bottom).abs() < 1e-6, "{short:?}: bottom {b}");
            assert!(
                (0.5 * (l + r) - want_centre).abs() < 1e-6,
                "{short:?}: centre {}",
                0.5 * (l + r)
            );
            assert!(
                ((b - t) - want_height).abs() < 1e-6,
                "{short:?}: height {} for {want_height}",
                b - t
            );
        }

        // A frame that holds the reach keeps the fit bit for bit, and so
        // does one whose ground point lies on its bottom edge, where no
        // shrink brings the reach inside.
        let roomy = Square {
            x: (m.left + 0.1) * edge,
            y: (m.top + 0.1) * edge,
            edge,
        };
        let (width, height) = (
            (1.2 + m.left + m.right + 0.1) * edge,
            (1.2 + m.top + m.bottom) * edge,
        );
        let fitted = fit(&rest, &bearing, ink, width, height, roomy).unwrap();
        assert_eq!(fitted.shrunk_within(&rest, &reach), fitted);
        assert_eq!(fitted.scale(), 1.0);
        let height = roomy.y + ink[3] * edge;
        let fitted = fit(&rest, &bearing, ink, width, height, roomy).unwrap();
        assert!(fitted.extent(&reach).unwrap()[3] > height);
        assert_eq!(fitted.shrunk_within(&rest, &reach), fitted);
    }
}
