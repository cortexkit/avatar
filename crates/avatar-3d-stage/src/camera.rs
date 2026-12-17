//! The stage camera: how a creature shown alone
//! ([`crate::StageView::Stage`]) is framed, from the host's orbit and zoom,
//! or fitted to its 2D picture ([`crate::Stage::set_picture`]).

use avatar_3d::model::camera::{frame_box, AZIMUTH, ELEVATION};
use avatar_3d::model::fit::{Margins, PictureFit, Square};
use avatar_3d::model::Model;
use avatar_3d::motion::Actor;
use avatar_3d_wgpu::frame::{rest_bounds, shadow};
use avatar_3d_wgpu::view::View;
use avatar_small_robots::Mood;

/// The yaw in degrees a Wild creature shown alone is seen from until the
/// host orbits the camera: further round than a robot's
/// [`AZIMUTH`], so the three-quarter view shows the depth a Wild body adds
/// to its 2D drawing. The pitch, field of view and frame are the robots'.
pub const WILD_AZIMUTH: f64 = 28.0;

/// The lowest pitch [`crate::Stage::orbit`] takes, in degrees: level with
/// the floor, so the eye never goes below it.
pub const MIN_PITCH: f64 = 0.0;

/// The highest pitch [`crate::Stage::orbit`] takes, in degrees, so the
/// ground shadow never covers the robot.
pub const MAX_PITCH: f64 = 60.0;

/// The nearest zoom [`crate::Stage::zoom`] takes: the framing distance,
/// at which the robot's reach box fills the frame to
/// [`avatar_3d::model::camera::FILL`].
pub const MIN_ZOOM: f64 = 1.0;

/// The farthest zoom [`crate::Stage::zoom`] takes: four times the framing
/// distance.
pub const MAX_ZOOM: f64 = 4.0;

/// Where the stage camera stands round a creature shown alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Orbit {
    /// Degrees round from the front (+z) toward +x, as [`View::orbit`]
    /// turns, once the host has turned the camera; `None` before, when
    /// each creature is seen from its own type's yaw ([`own_yaw`]).
    pub yaw: Option<f64>,
    /// Degrees above the floor's plane, from [`MIN_PITCH`] to
    /// [`MAX_PITCH`].
    pub pitch: f64,
    /// The camera's distance as a multiple of the framing distance, from
    /// [`MIN_ZOOM`] to [`MAX_ZOOM`].
    pub zoom: f64,
}

impl Default for Orbit {
    /// Each creature's own stage camera: its type's yaw, [`ELEVATION`],
    /// zoom 1.
    fn default() -> Self {
        Self {
            yaw: None,
            pitch: ELEVATION,
            zoom: MIN_ZOOM,
        }
    }
}

/// The yaw a creature shown alone is seen from until the host turns the
/// camera: [`WILD_AZIMUTH`] for a Wild creature, [`AZIMUTH`] for a robot,
/// a Wild++ creature, a Pixel critter, a Sprout or a Knitted toy.
pub(crate) fn own_yaw(model: &Model) -> f64 {
    if model.wild.is_some() {
        WILD_AZIMUTH
    } else {
        AZIMUTH
    }
}

impl Orbit {
    /// Turns the camera to `yaw` and `pitch` degrees, the pitch clamped to
    /// [`MIN_PITCH`]..[`MAX_PITCH`]. Both are finite.
    pub fn turn(&mut self, yaw: f64, pitch: f64) {
        self.yaw = Some(yaw);
        self.pitch = pitch.clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Sets the zoom to `zoom`, clamped to [`MIN_ZOOM`]..[`MAX_ZOOM`]. It
    /// is finite.
    pub fn zoom(&mut self, zoom: f64) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// The camera framing `model` on a frame of `aspect`: its reach box,
    /// framed by [`frame_box`] from this yaw (or the model's own,
    /// [`own_yaw`]) and pitch at this zoom. At the default orbit on a
    /// square frame it is a robot's own camera.
    pub fn view(&self, model: &Model, aspect: f64) -> View {
        let reach = model.reach();
        let yaw = self.yaw.unwrap_or_else(|| own_yaw(model));
        View::from(&frame_box(
            reach.lo, reach.hi, yaw, self.pitch, aspect, self.zoom,
        ))
    }
}

/// Where the host shows a creature's 2D picture in the stage's view: the
/// square's top-left corner and its edge, in view points (origin
/// top-left, y down), the units of [`crate::Stage::resize`]'s frame over
/// its scale, [`crate::Stage::tap`] and [`crate::Stage::anchors`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureSquare {
    /// The square's left edge, in view points from the view's left edge.
    pub x: f64,
    /// The square's top edge, in view points down from the view's top.
    pub y: f64,
    /// The square's edge in view points.
    pub edge: f64,
}

impl PictureSquare {
    /// Whether every value is finite and the edge above 0.
    pub(crate) fn valid(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.edge.is_finite() && self.edge > 0.0
    }
}

/// How far a creature's reach extends beyond its picture's square when it
/// is fitted to it, above, left, right and below, each as a share of the
/// square's edge (0 or more): [`crate::Stage::picture_margins`].
pub type PictureMargins = Margins;

/// The yaw in degrees a creature fitted to its picture
/// ([`crate::Stage::set_picture`]) is seen from, whatever its type:
/// straight on, as its 2D picture faces, so the creature that takes the
/// picture's place faces the same way. Without a picture each type keeps
/// its own yaw ([`own_yaw`]).
const PICTURE_YAW: f64 = 0.0;

/// The pitch in degrees a creature fitted to its picture is seen from:
/// level, as its 2D picture is drawn, straight on rather than from above.
/// From the stage camera's pitch, [`ELEVATION`], the creature that takes
/// the picture's place would look down at the floor: its face would land
/// lower than the drawing's, by about 4 to 8% of the drawing's height,
/// and the top of its head would show where the drawing shows none.
/// Level, its face lands within about 1% of the drawing's on average. The
/// eye still stands at the height of the middle of the rest pose, above
/// the floor, so the ground shadow shows as a thin ellipse. Without a
/// picture the stage camera keeps [`ELEVATION`] and the host's orbit.
const PICTURE_PITCH: f64 = 0.0;

/// A creature shown alone fitted to its own 2D picture, as the stage fits
/// it: [`PictureFit`] seen from straight on ([`PICTURE_YAW`]) and level
/// ([`PICTURE_PITCH`]), as its picture is drawn, with its
/// reach the corners of its reach box
/// ([`Model::reach`]) and of the box its ground shadow may cover. That box
/// is the shadow's rest disc ([`shadow`], under the neutral rest pose)
/// grown across and in depth by as much as the reach box reaches past the
/// rest vertices' box ([`rest_bounds`]) on that side, which holds the disc
/// wherever the creature's motion carries it. Works out the model's
/// picture and reach box if they are not yet, so it belongs on a worker.
/// `None` for a model with no picture ([`Model::picture`]).
pub fn picture_fit(model: &Model) -> Option<PictureFit> {
    let pose = Actor::new(model, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    let disc = shadow(model, &pose);
    let [lo, hi] = rest_bounds(model);
    let reach = model.reach();
    let span = |k: usize, radius: f64| {
        [
            disc.centre[k] - radius + (reach.lo[k] - lo[k]).min(0.0),
            disc.centre[k] + radius + (reach.hi[k] - hi[k]).max(0.0),
        ]
    };
    let (x, z) = (span(0, disc.radii[0]), span(2, disc.radii[1]));
    let corners = [
        [x[0], 0.0, z[0]],
        [x[1], 0.0, z[0]],
        [x[0], 0.0, z[1]],
        [x[1], 0.0, z[1]],
    ];
    PictureFit::new(model, PICTURE_YAW, PICTURE_PITCH, &corners)
}

/// The stage camera of a creature fitted to its picture shown in `square`
/// of a frame `width_px` by `height_px` device pixels at `scale` device
/// pixels per point: the camera [`PictureFit::fit_within`] places, with the
/// picture taken as drawn at the square's edge in device pixels, rounded
/// to the nearest whole pixel (which places a Pixel critter's cells as
/// the rasterizer does). It is [`PictureFit::fit`]'s camera unless the
/// frame leaves less room round the square than the creature's margins
/// need on some side; then the creature stands smaller than its picture,
/// on the picture's ground line and centred on its ink box, by the least
/// shrink that keeps its whole reach in the frame, as long as that ground
/// point lies inside the frame. `None` when the creature cannot be fitted
/// there at all, such as in a frame with no area or a square much taller
/// than the frame.
pub fn picture_view(
    fit: &PictureFit,
    width_px: u32,
    height_px: u32,
    scale: f64,
    square: PictureSquare,
) -> Option<View> {
    let in_px = Square {
        x: square.x * scale,
        y: square.y * scale,
        edge: square.edge * scale,
    };
    let picture_px =
        (in_px.edge.round() >= 1.0).then(|| in_px.edge.round().min(f64::from(u32::MAX)) as u32);
    let fitted = fit.fit_within(f64::from(width_px), f64::from(height_px), in_px, picture_px)?;
    Some(View::from(&fitted.camera()))
}
