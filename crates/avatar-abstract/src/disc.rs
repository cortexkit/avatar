//! The outline of the print in each mood. The pattern lies inside it
//! unchanged.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use avatar_svg::wild::math::{atan2, cos, sin};
use avatar_svg::Mood;

use crate::path::{add, polar, turn, Contour, Step, P};

/// One piece of the print: what it shows of the disc, and where it lies.
pub struct Piece {
    pub outline: Contour,
    /// How far the piece is moved.
    pub shift: P,
}

pub struct Print {
    pub pieces: Vec<Piece>,
    /// The size of the pattern in the outline.
    pub scale: f64,
    /// Lines beside the print, and their width.
    pub beside: Vec<Contour>,
    pub beside_width: f64,
}

pub fn print(mood: Mood) -> Print {
    let whole = |outline: Contour, scale: f64| Print {
        pieces: vec![Piece {
            outline,
            shift: (0.0, 0.0),
        }],
        scale,
        beside: Vec::new(),
        beside_width: 0.0,
    };
    match mood {
        Mood::Neutral => whole(Contour::circle((0.0, 0.0), 1.0), 1.0),
        Mood::Working => {
            // A smaller print with something running round it.
            let mut print = whole(Contour::circle((0.0, 0.0), 0.78), 0.78);
            print.beside = vec![
                Contour::arc((0.0, 0.0), 0.945, -1.2, 2.5),
                Contour::arc((0.0, 0.0), 0.945, 3.05, 3.95),
            ];
            print.beside_width = 0.1;
            print
        }
        Mood::Happy => whole(petals(), 0.97),
        Mood::Waiting => whole(bubble(), 0.93),
        Mood::Blocked => Print {
            pieces: halves(),
            scale: 0.95,
            beside: Vec::new(),
            beside_width: 0.0,
        },
        Mood::Sad => whole(drop(), 0.98),
        Mood::Sleepy => whole(moon(), 1.0),
    }
}

/// A blossom: a rim of round petals.
fn petals() -> Contour {
    const COUNT: usize = 8;
    const PETAL: f64 = 0.31;
    let step = TAU / COUNT as f64;
    // Neighbouring petals meet in a valley halfway between them.
    let far = 1.0 - PETAL;
    let side = far * sin(step / 2.0);
    let valley = far * cos(step / 2.0) + (PETAL * PETAL - side * side).sqrt();
    let angle = |i: usize| step * i as f64 - FRAC_PI_2;
    let mut outline = Contour {
        start: polar(valley, angle(0) - step / 2.0),
        steps: Vec::new(),
        closed: true,
    };
    let half = atan2(valley * sin(step / 2.0), valley * cos(step / 2.0) - far);
    for i in 0..COUNT {
        let middle = angle(i);
        outline.arc_on(polar(far, middle), PETAL, middle - half, middle + half);
    }
    outline
}

/// A speech bubble: the disc with a tail at its lower left.
fn bubble() -> Contour {
    let (r, centre) = (0.93, (0.03, -0.05));
    let (from, to) = (2.62, 2.02 + TAU);
    let mut outline = Contour::arc(centre, r, from, to);
    let tip = (-0.83, 0.93);
    let back = add(centre, polar(r, to));
    let start = outline.start;
    let near = |p: P, t: f64| (p.0 + (tip.0 - p.0) * t, p.1 + (tip.1 - p.1) * t);
    outline.steps.push(Step::Cubic(
        near(back, 0.45),
        near(back, 0.8),
        near(back, 0.94),
    ));
    outline.steps.push(Step::Cubic(tip, tip, near(start, 0.94)));
    outline
        .steps
        .push(Step::Cubic(near(start, 0.75), near(start, 0.4), start));
    outline.closed = true;
    outline
}

/// The disc cut in two, the halves a little apart and out of step.
fn halves() -> Vec<Piece> {
    const TILT: f64 = -0.42;
    let along = polar(0.055, TILT);
    let apart = polar(0.05, TILT + FRAC_PI_2);
    [1.0, -1.0]
        .map(|side| {
            let from = if side > 0.0 { TILT } else { TILT + PI };
            let mut outline = Contour::arc((0.0, 0.0), 0.95, from, from + PI);
            outline.closed = true;
            Piece {
                outline,
                shift: (side * (apart.0 + along.0), side * (apart.1 + along.1)),
            }
        })
        .into()
}

/// A falling drop.
fn drop() -> Contour {
    let (r, centre) = (0.79, (0.0, 0.21));
    let lean = 0.62;
    let (from, to) = (-lean, PI + lean);
    let mut outline = Contour::arc(centre, r, from, to);
    let start = outline.start;
    let left = add(centre, polar(r, to));
    // The sides leave the circle along its tangent and meet at the top.
    let rise = 0.5;
    let up_left = add(left, polar(rise, to + FRAC_PI_2));
    let up_right = (-up_left.0, up_left.1);
    outline
        .steps
        .push(Step::Cubic(up_left, (-0.13, -0.86), (-0.05, -0.965)));
    outline
        .steps
        .push(Step::Cubic((-0.02, -1.0), (0.02, -1.0), (0.05, -0.965)));
    outline
        .steps
        .push(Step::Cubic((0.13, -0.86), up_right, start));
    outline.closed = true;
    outline
}

/// A waning moon: the disc without a circle at its upper right.
fn moon() -> Contour {
    let (r, centre) = (0.7, turn((0.53, 0.0), -0.65));
    // Both circles go through the moon's two tips.
    let d = (centre.0 * centre.0 + centre.1 * centre.1).sqrt();
    let across = (d * d + 1.0 - r * r) / (2.0 * d);
    let up = (1.0 - across * across).sqrt();
    let towards = atan2(centre.1, centre.0);
    let half = atan2(up, across);
    let mut outline = Contour::arc((0.0, 0.0), 1.0, towards + half, towards - half + TAU);
    let tip = |side: f64| {
        let p = polar(1.0, towards + side * half);
        atan2(p.1 - centre.1, p.0 - centre.0)
    };
    let (from, to) = (tip(-1.0), tip(1.0));
    // Back along the inner circle's far side, which faces away from it.
    let to = if to > from { to - TAU } else { to };
    outline.arc_on(centre, r, from, to);
    outline.closed = true;
    debug_assert!((cos(half) - across).abs() < 1e-6 && (sin(half) - up).abs() < 1e-6);
    outline
}
