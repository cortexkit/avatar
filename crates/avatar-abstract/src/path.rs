//! Outlines in the disc's own space: its centre is (0, 0), its edge lies at
//! distance 1, and y points down.

use std::f64::consts::{FRAC_PI_4, PI, TAU};

use avatar_svg::wild::math::{cos, sin, tan};
use avatar_svg::Rgb;

pub type P = (f64, f64);

#[derive(Clone, Copy, Debug)]
pub enum Step {
    Line(P),
    Cubic(P, P, P),
}

#[derive(Clone, Debug)]
pub struct Contour {
    pub start: P,
    pub steps: Vec<Step>,
    pub closed: bool,
}

/// One ink: outlines that are filled, or lines of one width.
#[derive(Clone, Debug)]
pub struct Layer {
    pub contours: Vec<Contour>,
    pub ink: Rgb,
    /// The lines' width in disc units; `None` fills the outlines.
    pub width: Option<f64>,
    pub round: bool,
}

impl Layer {
    pub fn fill(ink: Rgb, contours: Vec<Contour>) -> Self {
        Self {
            contours,
            ink,
            width: None,
            round: true,
        }
    }

    pub fn lines(ink: Rgb, width: f64, contours: Vec<Contour>) -> Self {
        Self {
            contours,
            ink,
            width: Some(width),
            round: true,
        }
    }
}

pub fn polar(r: f64, angle: f64) -> P {
    (r * cos(angle), r * sin(angle))
}

pub fn add(a: P, b: P) -> P {
    (a.0 + b.0, a.1 + b.1)
}

pub fn turn(p: P, angle: f64) -> P {
    let (c, s) = (cos(angle), sin(angle));
    (p.0 * c - p.1 * s, p.0 * s + p.1 * c)
}

impl Contour {
    pub fn circle(centre: P, r: f64) -> Self {
        let mut circle = Self::arc(centre, r, 0.0, TAU);
        circle.closed = true;
        circle
    }

    /// Part of a circle, from one angle to another, as an open line.
    pub fn arc(centre: P, r: f64, from: f64, to: f64) -> Self {
        let mut arc = Self {
            start: add(centre, polar(r, from)),
            steps: Vec::new(),
            closed: false,
        };
        arc.arc_on(centre, r, from, to);
        arc
    }

    /// Goes on along a circle, whose point at `from` is where the outline
    /// stands.
    pub fn arc_on(&mut self, centre: P, r: f64, from: f64, to: f64) {
        let pieces = ((to - from).abs() / FRAC_PI_4 - 1e-9).ceil().max(1.0);
        let step = (to - from) / pieces;
        let handle = 4.0 / 3.0 * tan(step / 4.0) * r;
        for i in 0..pieces as usize {
            let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
            let (p, q) = (polar(r, a), polar(r, b));
            let along = |angle: f64, by: f64| polar(by, angle + PI / 2.0);
            let (c, d) = (along(a, handle), along(b, handle));
            self.steps.push(Step::Cubic(
                add(centre, add(p, c)),
                add(centre, (q.0 - d.0, q.1 - d.1)),
                add(centre, q),
            ));
        }
    }

    pub fn polygon(points: &[P], closed: bool) -> Self {
        Self {
            start: points[0],
            steps: points[1..].iter().map(|&p| Step::Line(p)).collect(),
            closed,
        }
    }

    /// A soft line through every point (Catmull-Rom).
    pub fn smooth(points: &[P], closed: bool) -> Self {
        let n = points.len();
        let at = |i: isize| {
            if closed {
                points[i.rem_euclid(n as isize) as usize]
            } else {
                points[i.clamp(0, n as isize - 1) as usize]
            }
        };
        let last = if closed { n } else { n - 1 };
        let steps = (0..last as isize)
            .map(|i| {
                let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
                Step::Cubic(
                    (b.0 + (c.0 - a.0) / 6.0, b.1 + (c.1 - a.1) / 6.0),
                    (c.0 - (d.0 - b.0) / 6.0, c.1 - (d.1 - b.1) / 6.0),
                    c,
                )
            })
            .collect();
        Self {
            start: points[0],
            steps,
            closed,
        }
    }

    pub fn map(&self, f: impl Fn(P) -> P) -> Self {
        Self {
            start: f(self.start),
            steps: self
                .steps
                .iter()
                .map(|step| match *step {
                    Step::Line(p) => Step::Line(f(p)),
                    Step::Cubic(a, b, c) => Step::Cubic(f(a), f(b), f(c)),
                })
                .collect(),
            closed: self.closed,
        }
    }
}
