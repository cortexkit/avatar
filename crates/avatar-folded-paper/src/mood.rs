use avatar_svg::Mood;

use crate::{
    decode::EyeGenes,
    genes::{self as at, Reader},
    geom::Point,
};

pub(crate) const ALL: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sleepy,
    Mood::Happy,
    Mood::Sad,
];

pub(crate) fn index(mood: Mood) -> usize {
    match mood {
        Mood::Neutral => 0,
        Mood::Working => 1,
        Mood::Waiting => 2,
        Mood::Blocked => 3,
        Mood::Sleepy => 4,
        Mood::Happy => 5,
        Mood::Sad => 6,
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Eye {
    Open,
    Down,
    Up,
    Worry,
    Shut,
    Joy,
    Sad,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Mouth {
    Calm,
    Small,
    Flat,
    Grin,
    Sad,
}

pub(crate) struct Pose {
    pub dx: f64,
    pub dy: f64,
    pub turn: f64,
    pub ear: f64,
    pub eye: Eye,
    pub mouth: Mouth,
}

pub(crate) fn pose(mood: Mood) -> Pose {
    let (dx, dy, turn, ear, eye, mouth) = match mood {
        Mood::Neutral => (0.0, 0.0, 0.0, 0.0, Eye::Open, Mouth::Calm),
        Mood::Working => (3.0, 15.0, 4.0, -5.0, Eye::Down, Mouth::Small),
        Mood::Waiting => (0.0, -3.0, -8.0, 9.0, Eye::Up, Mouth::Calm),
        Mood::Blocked => (0.0, 9.0, 0.0, -42.0, Eye::Worry, Mouth::Flat),
        Mood::Sleepy => (-8.0, 40.0, 9.0, -36.0, Eye::Shut, Mouth::Small),
        Mood::Happy => (0.0, -5.0, 0.0, 10.0, Eye::Joy, Mouth::Grin),
        Mood::Sad => (0.0, 20.0, -5.0, -50.0, Eye::Sad, Mouth::Sad),
    };
    Pose {
        dx,
        dy,
        turn,
        ear,
        eye,
        mouth,
    }
}

// The order connects the upper lid out from the nose and the lower lid back to it.
const OPEN: [Point; 8] = [
    [-0.74, -0.38],
    [-0.4, -0.94],
    [0.36, -0.92],
    [0.74, -0.32],
    [0.74, 0.42],
    [0.38, 0.98],
    [-0.38, 0.98],
    [-0.74, 0.42],
];
const UP: [Point; 8] = [
    [-0.82, -0.4],
    [-0.44, -1.08],
    [0.44, -1.08],
    [0.82, -0.4],
    [0.82, 0.42],
    [0.42, 1.04],
    [-0.42, 1.04],
    [-0.82, 0.42],
];
const DOWN: [Point; 8] = [
    [-0.8, -0.04],
    [-0.42, -0.3],
    [0.42, -0.3],
    [0.8, -0.04],
    [0.78, 0.84],
    [0.4, 1.32],
    [-0.4, 1.32],
    [-0.78, 0.84],
];
const WORRY: [Point; 8] = [
    [-0.78, -0.56],
    [-0.4, -0.68],
    [0.4, -0.34],
    [0.82, -0.04],
    [0.76, 0.46],
    [0.38, 0.98],
    [-0.38, 0.98],
    [-0.74, 0.42],
];
const SHUT: [Point; 8] = [
    [-1.0, 0.04],
    [-0.44, 0.36],
    [0.44, 0.36],
    [1.0, 0.04],
    [1.04, 0.28],
    [0.46, 0.64],
    [-0.46, 0.64],
    [-1.04, 0.28],
];
const JOY: [Point; 8] = [
    [-1.02, 0.3],
    [-0.42, -0.5],
    [0.42, -0.5],
    [1.02, 0.3],
    [0.9, 0.56],
    [0.34, -0.08],
    [-0.34, -0.08],
    [-0.9, 0.56],
];
const SAD: [Point; 8] = [
    [-0.76, -0.62],
    [-0.38, -0.56],
    [0.4, -0.16],
    [0.82, 0.16],
    [0.74, 0.56],
    [0.38, 1.0],
    [-0.38, 1.0],
    [-0.74, 0.42],
];

pub(crate) struct EyePlanes {
    pub ink: [Point; 8],
    pub lid: Option<[Point; 8]>,
    pub light: Option<[Point; 4]>,
    pub brow: Option<[Point; 4]>,
}

pub(crate) fn eye(
    kind: Eye,
    [cx, cy]: Point,
    radius: f64,
    side: f64,
    g: &EyeGenes,
    reader: Reader<'_>,
) -> EyePlanes {
    let (shape, [lx, ly, lr]) = match kind {
        Eye::Open => (OPEN, [-0.2, -0.32, 0.27]),
        Eye::Up => (UP, [-0.18, -0.5, 0.36]),
        Eye::Down => (DOWN, [0.02, 0.84, 0.34]),
        Eye::Worry => (WORRY, [-0.16, 0.04, 0.26]),
        Eye::Shut => (SHUT, [0.0, 0.5, 0.0]),
        Eye::Joy => (JOY, [0.0, -0.3, 0.0]),
        Eye::Sad => (SAD, [-0.14, 0.08, 0.26]),
    };
    let place = |[x, y]: Point| [cx + side * x * radius * g.width, cy + y * radius];
    let drop = match kind {
        Eye::Open => 1.0,
        Eye::Up => 0.35,
        _ => 0.0,
    };
    let lid_edge = |x| -1.02 + (g.lid + g.slant.abs() * 0.7) * drop + g.slant * drop * x;
    let own = if matches!(kind, Eye::Open | Eye::Up) {
        0.07
    } else {
        0.03
    };
    let ink: [Point; 8] = std::array::from_fn(|i| {
        let [x, y] = shape[i];
        let x = x + reader.s(at::EYE + 16 + i * 2) * own;
        let y = y + reader.s(at::EYE + 17 + i * 2) * own;
        [
            x,
            if i < 4 && drop != 0.0 {
                y.max(lid_edge(x))
            } else {
                y
            },
        ]
    });
    let low = matches!(kind, Eye::Down | Eye::Shut);
    let lid = (low || matches!(kind, Eye::Worry | Eye::Sad)).then(|| {
        std::array::from_fn(|i| {
            if i > 3 {
                place(ink[7 - i])
            } else if low {
                place([
                    OPEN[i][0] * 1.12,
                    OPEN[i][1] * if kind == Eye::Down { 0.8 } else { 0.92 },
                ])
            } else {
                place(ink[i])
            }
        })
    });
    let x = cx + (lx + g.light[0] * 0.05) * radius;
    // Keep the reflection below the top lid when it cuts into the eye.
    let light_floor = if drop != 0.0 {
        lid_edge(lx) + 0.42
    } else {
        -9.0
    };
    let y = cy + (ly + g.light[1] * 0.05).max(light_floor) * radius;
    let z = lr * radius;
    let light = (z != 0.0).then_some([
        [x - z, y - z * 0.7],
        [x + z * 0.7, y - z],
        [x + z, y + z * 0.6],
        [x - z * 0.5, y + z],
    ]);
    let brow = (kind == Eye::Worry)
        .then(|| [[-1.02, -1.42], [-0.94, -1.02], [1.04, -0.56], [1.14, -0.92]].map(place));
    EyePlanes {
        ink: ink.map(place),
        lid,
        light,
        brow,
    }
}

pub(crate) fn mouth(kind: Mouth, y: f64, w: f64, bend: f64) -> [Point; 6] {
    let v = |w, c| {
        [
            [128.0 - w, y],
            [128.0, y + c],
            [128.0 + w, y],
            [128.0 + w, y + 4.6],
            [128.0, y + c + 4.6],
            [128.0 - w, y + 4.6],
        ]
    };
    match kind {
        Mouth::Calm => v(w * 0.95, (w * 0.34).min(5.0) + bend * 1.4),
        Mouth::Small => v((w * 0.55).min(20.0), 0.5),
        Mouth::Flat => v(w * 0.7, -(w * 0.12).min(2.0)),
        Mouth::Sad => v(w * 0.8, -(w * 0.36).min(5.0)),
        Mouth::Grin => [
            [128.0 - w, y - 4.0],
            [128.0, y - 2.0],
            [128.0 + w, y - 4.0],
            [128.0 + w * 0.55, y + (w * 0.7).min(9.0)],
            [128.0, y + w.min(13.0)],
            [128.0 - w * 0.55, y + (w * 0.7).min(9.0)],
        ],
    }
}
