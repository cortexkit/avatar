//! The stage camera: how a creature shown alone
//! ([`crate::StageView::Stage`]) is framed, from the host's orbit and zoom.

use avatar_3d::model::camera::{frame_box, AZIMUTH, ELEVATION};
use avatar_3d::model::Model;
use avatar_3d_wgpu::view::View;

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
