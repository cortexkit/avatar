//! The plaza ([`crate::StageView::Plaza`]): where each robot of the cast
//! stands when the whole cast is shown, laid out off the frame thread one
//! job at a time.
//!
//! A job's input is the frame's aspect and the robots eligible for the
//! plaza, in cast order: each key's shown robot, and a newly built robot
//! whose face set is drawable. It places them with
//! [`avatar_3d_wgpu::plaza::layout`], from each robot's footprint in its
//! neutral rest pose without the idle layer. A finished job whose aspect
//! is still the frame's is installed and places those of its robots that
//! are still eligible; one for another aspect is discarded. A robot is
//! drawn in the plaza only at a place the installed layout gives its
//! generation.

use std::sync::Arc;

use avatar_3d::motion::Actor;
use avatar_3d::robot::Robot;
use avatar_3d_wgpu::plaza::{self, Footprint, Plaza};
use avatar_3d_wgpu::view::View;
use avatar_small_robots::Mood;

/// Seconds of stage time from the start of one plaza layout job to the
/// earliest start of the next.
pub const LAYOUT_INTERVAL: f64 = 0.5;

/// A robot's footprint as the plaza lays it out: in its neutral rest pose,
/// without the idle layer.
pub fn rest_footprint(robot: &Robot) -> Footprint {
    let pose = Actor::new(robot, Mood::Neutral)
        .without_idle()
        .evaluate(0.0);
    plaza::footprint(robot, &pose)
}

/// One plaza layout to work out: the robots to place, and the frame they
/// stand in.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct LayoutRequest<'a> {
    /// The job's number, from 1: no other layout job of the stage has it.
    pub job: u64,
    /// Each robot's key and generation, in cast order. A key whose robot
    /// is being replaced lists the robot shown and the new one.
    pub robots: &'a [(String, u64)],
    /// Each robot's footprint ([`rest_footprint`]), in the same order.
    pub prints: &'a [Footprint],
    /// The frame's width in device pixels when the job started.
    pub width_px: u32,
    /// The frame's height in device pixels when the job started.
    pub height_px: u32,
}

impl LayoutRequest<'_> {
    /// The placement [`plaza::layout`] makes of the footprints, which
    /// [`crate::Builder::layout`] returns unless a builder replaces it.
    pub fn lay_out(&self) -> Plaza {
        plaza::layout(self.prints, self.width_px, self.height_px)
    }
}

/// A layout job, for the layout thread or to run inline.
pub(crate) struct LayoutJob {
    pub job: u64,
    /// The frame's width over height when the job started.
    pub aspect: f64,
    pub width_px: u32,
    pub height_px: u32,
    /// The robots to place, in cast order.
    pub robots: Vec<(String, u64)>,
    /// The same robots as built.
    pub bodies: Vec<Arc<Robot>>,
}

/// A finished layout job.
pub(crate) struct LaidOut {
    pub job: u64,
    pub aspect: f64,
    pub robots: Vec<(String, u64)>,
    /// `None` when the layout panicked, or gave another number of places
    /// than robots.
    pub plaza: Option<Plaza>,
}

/// What a layout job lays out: the frame's aspect and the robots.
#[derive(Clone, Debug, PartialEq)]
struct Input {
    aspect: f64,
    robots: Vec<(String, u64)>,
}

/// The layout frames draw the plaza with.
struct Installed {
    /// The plaza's camera, for the aspect the layout was made for.
    view: View,
    /// Where each robot it places stands, by key and generation.
    places: Vec<((String, u64), [f64; 3])>,
}

/// The frame thread's side of the plaza: the installed layout, and when
/// the next job may start.
#[derive(Default)]
pub(crate) struct Layouts {
    installed: Option<Installed>,
    /// The number of the job running, if any.
    running: Option<u64>,
    /// The input of the latest job started.
    last: Option<Input>,
    /// The stage time the latest job started at.
    started: Option<f64>,
    /// The number of the latest job started.
    jobs: u64,
}

impl Layouts {
    /// Takes a finished job. It is installed when it is the job running,
    /// it made a placement, and its aspect is the frame's `aspect`: it
    /// replaces the installed layout and places those of its robots that
    /// `eligible` still lists. Otherwise it is discarded.
    pub fn land(&mut self, done: LaidOut, aspect: f64, eligible: &[(String, u64)]) {
        if self.running != Some(done.job) {
            // A job from before a release.
            return;
        }
        self.running = None;
        let Some(placed) = done.plaza else {
            return;
        };
        if done.aspect != aspect {
            return;
        }
        let places = done
            .robots
            .into_iter()
            .zip(placed.offsets)
            .filter(|(robot, _)| eligible.contains(robot))
            .collect();
        self.installed = Some(Installed {
            view: placed.view,
            places,
        });
    }

    /// The job to start at stage time `t` for the robots `eligible` lists,
    /// on a frame of `width_px` × `height_px`: one starts when none runs,
    /// there are robots to place, the input differs from the latest job's,
    /// and [`LAYOUT_INTERVAL`] has passed since that job started.
    pub fn next_job(
        &mut self,
        t: f64,
        width_px: u32,
        height_px: u32,
        eligible: Vec<(String, u64, Arc<Robot>)>,
    ) -> Option<LayoutJob> {
        if self.running.is_some()
            || eligible.is_empty()
            || self.started.is_some_and(|s| t < s + LAYOUT_INTERVAL)
        {
            return None;
        }
        let aspect = f64::from(width_px) / f64::from(height_px);
        let (robots, bodies): (Vec<_>, Vec<_>) = eligible
            .into_iter()
            .map(|(key, generation, robot)| ((key, generation), robot))
            .unzip();
        let input = Input { aspect, robots };
        if self.last.as_ref() == Some(&input) {
            return None;
        }
        self.jobs += 1;
        self.running = Some(self.jobs);
        self.started = Some(t);
        let robots = input.robots.clone();
        self.last = Some(input);
        Some(LayoutJob {
            job: self.jobs,
            aspect,
            width_px,
            height_px,
            robots,
            bodies,
        })
    }

    /// Where the installed layout places the robot of `key` and
    /// `generation`, if it does.
    pub fn place(&self, key: &str, generation: u64) -> Option<[f64; 3]> {
        self.installed
            .as_ref()?
            .places
            .iter()
            .find(|((k, g), _)| k == key && *g == generation)
            .map(|(_, offset)| *offset)
    }

    /// Whether the plaza stays as it is on a frame of `width_px` ×
    /// `height_px` with the robots `eligible` lists: no job runs, and none
    /// is due, as there are no robots or the latest job laid out this
    /// aspect and these robots.
    pub fn steady(&self, width_px: u32, height_px: u32, eligible: &[(String, u64)]) -> bool {
        let aspect = f64::from(width_px) / f64::from(height_px);
        self.running.is_none()
            && (eligible.is_empty()
                || self
                    .last
                    .as_ref()
                    .is_some_and(|last| last.aspect == aspect && last.robots == eligible))
    }

    /// The plaza's camera on a frame of `aspect`, once a layout is
    /// installed. A layout made for the same aspect keeps its framing at
    /// any size; until a layout for a new aspect lands, the last one is
    /// seen through a frame of the new shape.
    pub fn view(&self, aspect: f64) -> Option<View> {
        self.installed.as_ref().map(|i| i.view.with_aspect(aspect))
    }

    /// Forgets the job running, after a release: its result, landing
    /// later, is discarded. The release dropped every robot, so the first
    /// layout after resume starts as soon as robots are eligible again,
    /// without waiting out the interval from the job before.
    pub fn release(&mut self) {
        self.running = None;
        self.started = None;
    }
}
