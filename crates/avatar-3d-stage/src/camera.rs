//! The stage camera: how a robot shown alone ([`crate::StageView::Stage`])
//! is framed, from the host's orbit and zoom.

use avatar_3d::robot::camera::{frame_box, AZIMUTH, ELEVATION};
use avatar_3d::robot::Robot;
use avatar_3d_wgpu::view::View;

/// The lowest pitch [`crate::Stage::orbit`] takes, in degrees: level with
/// the floor, so the eye never goes below it.
pub const MIN_PITCH: f64 = 0.0;

/// The highest pitch [`crate::Stage::orbit`] takes, in degrees, so the
/// ground shadow never covers the robot.
pub const MAX_PITCH: f64 = 60.0;

/// The nearest zoom [`crate::Stage::zoom`] takes: the framing distance,
/// at which the robot's reach box fills the frame to
/// [`avatar_3d::robot::camera::FILL`].
pub const MIN_ZOOM: f64 = 1.0;

/// The farthest zoom [`crate::Stage::zoom`] takes: four times the framing
/// distance.
pub const MAX_ZOOM: f64 = 4.0;

/// Where the stage camera stands round a robot shown alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Orbit {
    /// Degrees round from the front (+z) toward +x, as
    /// [`View::orbit`] turns.
    pub yaw: f64,
    /// Degrees above the floor's plane, from [`MIN_PITCH`] to
    /// [`MAX_PITCH`].
    pub pitch: f64,
    /// The camera's distance as a multiple of the framing distance, from
    /// [`MIN_ZOOM`] to [`MAX_ZOOM`].
    pub zoom: f64,
}

impl Default for Orbit {
    /// The robot's own stage camera: [`AZIMUTH`], [`ELEVATION`], zoom 1.
    fn default() -> Self {
        Self {
            yaw: AZIMUTH,
            pitch: ELEVATION,
            zoom: MIN_ZOOM,
        }
    }
}

impl Orbit {
    /// Turns the camera to `yaw` and `pitch` degrees, the pitch clamped to
    /// [`MIN_PITCH`]..[`MAX_PITCH`]. Both are finite.
    pub fn turn(&mut self, yaw: f64, pitch: f64) {
        self.yaw = yaw;
        self.pitch = pitch.clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Sets the zoom to `zoom`, clamped to [`MIN_ZOOM`]..[`MAX_ZOOM`]. It
    /// is finite.
    pub fn zoom(&mut self, zoom: f64) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// The camera framing `robot` on a frame of `aspect`: its reach box,
    /// framed by [`frame_box`] from this yaw and pitch at this zoom. At the
    /// default orbit on a square frame it is the robot's own camera.
    pub fn view(&self, robot: &Robot, aspect: f64) -> View {
        let reach = robot.reach();
        View::from(&frame_box(
            reach.lo, reach.hi, self.yaw, self.pitch, aspect, self.zoom,
        ))
    }
}
