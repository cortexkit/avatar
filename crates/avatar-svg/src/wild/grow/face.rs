//! The grown face: version 5's eyes, brows and mouth, each kind with its own
//! amounts.
//!
//! The kinds stay, and so does the size of the eyes, because a face is what
//! people know a creature by. What moves is what a hand drawing the same
//! face twice would vary: how large the shine is and where it sits, how far
//! the pupils look in, where a lid cuts, how long and how bowed a brow is,
//! how far one corner of the mouth is lifted, and where the tooth stands.
//! Every amount in the middle of its range draws version 5's face.
//!
//! The moods lay their lids, squints and brows over these eyes as they do
//! over version 5's ([`super::super::face_features`]).

use super::genes::{Genes, FACE};
use crate::wild::face::{wonk_factor, EyeFrame, EyeInk, EyeKind, MouthKind};
use crate::wild::{render, GENOME_LEN};
use crate::{Primitive, StrokeCap, StrokeJoin};

/// How the eyes vary within their kind. Lengths are shares of the eye's
/// radius; the other numbers multiply version 5's amount.
#[derive(Clone, Copy, Debug)]
pub struct EyeForm {
    /// How tall an eye is, and how wide.
    pub tall: f64,
    pub wide: f64,
    /// The size of the pupil in a white, and of a small second eye.
    pub pupil: f64,
    /// How far the pupils look in towards the nose and down.
    pub inward: f64,
    pub down: f64,
    /// The size of the shine, and how far it moves right and down.
    pub shine: f64,
    pub shine_at: (f64, f64),
    /// How far a built-in lid hangs lower, and how far its outer end does.
    pub lid: f64,
    pub droop: f64,
    /// The weight of an eye that is a line.
    pub line: f64,
}

/// How the brows vary, over any mood's.
#[derive(Clone, Copy, Debug)]
pub struct BrowForm {
    pub long: f64,
    pub weight: f64,
    /// How much higher the brow sits, how much lower its inner end is than
    /// its outer end, and how far its middle bows up, as shares of the
    /// eye's radius.
    pub lift: f64,
    pub slope: f64,
    pub bow: f64,
}

/// How the mouth varies within its kind.
#[derive(Clone, Copy, Debug)]
pub struct MouthForm {
    pub wide: f64,
    pub curve: f64,
    pub weight: f64,
    /// How far the right corner is lifted over the left one, how far the
    /// deepest point sits to the right and how far the whole mouth sits
    /// lower, as shares of the eye's radius.
    pub corner: f64,
    pub skew: f64,
    pub low: f64,
    /// Where the tooth or the fangs stand, from -1 to 1 of their reach, and
    /// how wide and long they are.
    pub tooth_at: f64,
    pub tooth: (f64, f64),
}

/// The grown amounts of one face.
#[derive(Clone, Copy, Debug)]
pub struct FaceForm {
    pub eyes: EyeForm,
    pub brows: BrowForm,
    pub mouth: MouthForm,
    /// How much wider apart the eyes are than version 5's, as a multiple,
    /// and how much lower, as a share of the creature's height.
    pub apart: f64,
    pub lower: f64,
}

impl FaceForm {
    /// Bytes 0 to 10 of the region are the eyes', 12 to 16 the brows', 20 to
    /// 28 the mouth's and 32 and 33 the eyes' place.
    pub(super) fn read(bytes: &[u8; GENOME_LEN]) -> Self {
        let g = Genes::new(bytes, FACE);
        let around = |i: usize, reach: f64| 1.0 + reach * g.centred(i);
        Self {
            eyes: EyeForm {
                tall: around(0, 0.08),
                wide: around(1, 0.05),
                pupil: around(2, 0.13),
                inward: g.lin(3, -0.05, 0.19),
                down: 0.09 * g.centred(4),
                shine: g.lin(5, 0.72, 1.42),
                shine_at: (0.12 * g.centred(6), 0.12 * g.centred(7)),
                lid: 0.15 * g.centred(8),
                droop: 0.13 * g.centred(9),
                line: around(10, 0.2),
            },
            brows: BrowForm {
                long: around(12, 0.2),
                weight: around(13, 0.28),
                lift: g.lin(14, -0.08, 0.14),
                slope: 0.13 * g.centred(15),
                bow: g.lin(16, -0.08, 0.36),
            },
            mouth: MouthForm {
                wide: around(20, 0.14),
                curve: around(21, 0.3),
                weight: around(22, 0.2),
                corner: 0.2 * g.centred(23),
                skew: 0.22 * g.centred(24),
                low: 0.12 * g.centred(25),
                tooth_at: g.centred(26),
                tooth: (g.lin(27, 0.72, 1.35), g.lin(28, 0.7, 1.35)),
            },
            apart: around(32, 0.05),
            lower: 0.013 * g.centred(33),
        }
    }
}

/// The radius of the eye on the left (`side` -1) or the right (1), and how
/// far below the eye line its middle is, both as shares of the face's eye
/// radius: what a mood's lid or squint must cover. `wonk` is the creature's
/// own difference between its two eyes.
pub(crate) fn disc(form: &EyeForm, kind: EyeKind, wonk: f64, side: f64) -> (f64, f64) {
    match kind {
        EyeKind::Uneven if side < 0.0 => (1.25 * form.wide, 0.0),
        EyeKind::Uneven => (0.62 * form.pupil, 0.15 + form.down),
        _ => (wonk_factor(kind, wonk, side > 0.0), 0.0),
    }
}

/// How far above its middle an eye of `kind` reaches, as a share of the
/// face's eye radius, with the light disc behind it when it has one.
pub(super) fn eye_top(kind: EyeKind, backed: bool) -> f64 {
    match (kind, backed) {
        (EyeKind::HappyArc, _) => 0.7,
        (EyeKind::HalfLid, false) => 0.45,
        (EyeKind::DotShine, false) => 1.05,
        (EyeKind::DotShine | EyeKind::HalfLid, true) => 1.25,
        (EyeKind::Lidded, _) => 1.35,
        (EyeKind::Uneven, false) => 1.3,
        (EyeKind::Uneven, true) => 1.5,
    }
}

/// The shine on a pupil of radius `r` at (`x`, `y`), placed and sized as
/// version 5 has it, `at` right and up and `size` across.
fn shine(form: &EyeForm, x: f64, y: f64, r: f64, at: (f64, f64), size: f64) -> Primitive {
    render::filled(
        render::circle(
            x + r * (at.0 + form.shine_at.0),
            y - r * (at.1 - form.shine_at.1),
            r * size * form.shine,
        ),
        "white",
        0.9,
        None,
        "wild-eye-highlight",
    )
}

fn disc_of(x: f64, y: f64, rx: f64, ry: f64, fill: &str, label: &str) -> Primitive {
    render::filled(render::ellipse(x, y, rx, ry), fill, 1.0, None, label)
}

/// The eyes of `kind` in frame `f`, with the light disc behind them that a
/// dark body needs.
pub(crate) fn eyes(
    form: &EyeForm,
    kind: EyeKind,
    f: &EyeFrame,
    ink: EyeInk<'_>,
    wonk: f64,
) -> Vec<Primitive> {
    let mut out = Vec::new();
    let sides = [(f.lx, -1.0), (f.rx, 1.0)];
    let size = |side: f64| disc(form, kind, wonk, side);
    if let Some(white) = ink.sclera {
        for (x, side) in sides {
            let (k, down) = size(side);
            // How much larger than the pupil the disc behind it is.
            let grow = match kind {
                EyeKind::DotShine => 1.22,
                EyeKind::HalfLid => 1.18,
                EyeKind::Uneven if side < 0.0 => 1.18,
                EyeKind::Uneven => 1.25,
                EyeKind::Lidded | EyeKind::HappyArc => continue,
            };
            let r = f.r * k * grow;
            out.push(disc_of(
                x,
                f.y + f.r * down,
                r,
                r * form.tall.max(1.0),
                white,
                "wild-eye-sclera-backing",
            ));
        }
    }
    // A pupil moves only where there is a white behind it to move in.
    let gaze = if ink.sclera.is_some() { 0.6 } else { 0.0 };
    for (x, side) in sides {
        let (k, down) = size(side);
        let r = f.r * k;
        let y = f.y + f.r * down;
        match kind {
            EyeKind::DotShine => {
                let px = x - side * gaze * form.inward * r;
                out.push(disc_of(
                    px,
                    y,
                    r,
                    r * form.tall,
                    ink.pupil,
                    "wild-eye-pupil",
                ));
                out.push(shine(form, px, y, r, (0.32, 0.35), 0.3));
            }
            EyeKind::Uneven => {
                let px = x - side * gaze * 0.6 * form.inward * r;
                let shine_at = if side < 0.0 {
                    (0.32, 0.35)
                } else {
                    (0.32, 0.37)
                };
                out.push(disc_of(
                    px,
                    y,
                    r,
                    r * form.tall,
                    ink.pupil,
                    "wild-eye-pupil",
                ));
                out.push(shine(form, px, y, r, shine_at, 0.29));
            }
            EyeKind::Lidded => out.extend(lidded(form, x, y, r, side, &ink)),
            EyeKind::HappyArc => {
                let half = r * form.wide * 1.02;
                let tip = side * form.droop * r;
                let from = (x - half, y + r * 0.2 - tip);
                let to = (x + half, y + r * 0.2 + tip);
                // The lid's gene lifts or lowers the top of a closed eye.
                let top = (x, y - r * (0.9 - 1.9 * form.lid));
                out.push(render::stroked(
                    render::path(
                        vec![
                            render::move_to(from.0, from.1),
                            render::quadratic_to(from, top, to),
                        ],
                        false,
                    ),
                    render::stroke(
                        ink.ink,
                        3.4 * form.line,
                        StrokeCap::Round,
                        StrokeJoin::Miter,
                    ),
                    "wild-eye-arc",
                ));
            }
            EyeKind::HalfLid => {
                // The lid cuts the eye off along a chord.
                let cut = (-0.25 + form.lid).clamp(-0.42, -0.08);
                let half = (1.0 - cut * cut).sqrt() * 0.96;
                let from = (x - r * half, y + r * cut);
                let to = (x + r * half, y + r * cut);
                let mut segments = vec![render::move_to(from.0, from.1)];
                segments.extend(render::arc_to(from, r, r, 0.0, true, false, to));
                out.push(render::filled(
                    render::path(segments, true),
                    ink.pupil,
                    1.0,
                    None,
                    "wild-eye-pupil",
                ));
                let reach = r * (half + 0.09) * form.wide;
                let tip = side * 0.6 * form.droop * r;
                let line = y + r * (cut - 0.05);
                out.push(render::stroked(
                    render::path(
                        vec![
                            render::move_to(x - reach, line - tip),
                            render::line_to(x + reach, line + tip),
                        ],
                        false,
                    ),
                    render::stroke(
                        ink.pupil,
                        2.6 * form.line,
                        StrokeCap::Round,
                        StrokeJoin::Miter,
                    ),
                    "wild-eye-lid-line",
                ));
            }
        }
    }
    out
}

/// One white eye with a pupil and a lid over its top.
fn lidded(form: &EyeForm, x: f64, y: f64, r: f64, side: f64, ink: &EyeInk<'_>) -> Vec<Primitive> {
    let rw = r * 1.1 * form.wide;
    let rh = r * 1.25 * form.tall;
    let pupil = r * 0.78 * form.pupil.min(1.06);
    // The pupil stays inside the white.
    let room = (rw - pupil - 0.06 * r).max(0.0);
    let px = x - side * (form.inward * r).clamp(-room, room);
    let py = y + rh * 0.08 + form.down * r;
    let mut out = vec![
        render::filled(
            render::ellipse(x, y, rw, rh),
            "white",
            1.0,
            Some(render::stroke(
                ink.accent,
                2.0,
                StrokeCap::Butt,
                StrokeJoin::Miter,
            )),
            "wild-eye-sclera",
        ),
        disc_of(px, py, pupil, pupil, ink.pupil, "wild-eye-pupil"),
        shine(form, px, py, r, (0.28, 0.3), 0.22),
    ];
    // The lid: from the top of the white down to an arc of its own.
    let edge = -0.1 + 0.8 * form.lid;
    let start = (x - rw, y + rh * edge);
    let end = (x + rw, y + rh * edge);
    let lower_right = (x + rw, y + rh * (edge - 0.18));
    let lower_left = (x - rw, y + rh * (edge - 0.18));
    let mut segments = vec![render::move_to(start.0, start.1)];
    segments.extend(render::arc_to(start, rw, rh, 0.0, false, true, end));
    segments.push(render::line_to(lower_right.0, lower_right.1));
    segments.extend(render::arc_to(
        lower_right,
        rw,
        rh * 0.9,
        0.0,
        false,
        false,
        lower_left,
    ));
    out.push(render::filled(
        render::path(segments, true),
        ink.accent,
        0.5,
        None,
        "wild-eye-lid",
    ));
    out
}

/// How a pair of brows moves from its usual place to fit on the body:
/// lengths in shares of the eye's radius.
#[derive(Clone, Copy, Debug)]
pub struct BrowFit {
    /// How much lower the brows sit, and how much nearer to each other.
    pub down: f64,
    pub inward: f64,
    /// Their length, as a share of the usual.
    pub long: f64,
}

/// The curve of the brow over the eye at (`x`, `y`) of radius `r`, on the
/// left (`side` -1) or right (1), from the mood's offsets of its inner and
/// outer end and their lift ([`crate::wild::mood`]): its inner end, the
/// point it bows towards and its outer end.
pub(super) fn brow_curve(
    form: &BrowForm,
    fit: &BrowFit,
    (inner, outer, lift): (f64, f64, f64),
    (x, y): (f64, f64),
    r: f64,
    side: f64,
) -> [(f64, f64); 3] {
    let line = y - r * (1.7 + form.lift - fit.down) + lift;
    let half = r * 0.95 * form.long * fit.long;
    let x = x - side * fit.inward * r;
    let from = (x - side * half, line + inner + r * form.slope);
    let to = (x + side * half, line + outer - r * form.slope);
    let top = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0 - r * form.bow);
    [from, top, to]
}

/// The brow [`brow_curve`] describes, drawn in `ink`.
pub(crate) fn brow(
    form: &BrowForm,
    fit: &BrowFit,
    offsets: (f64, f64, f64),
    eye: (f64, f64),
    r: f64,
    side: f64,
    ink: &str,
) -> Vec<Primitive> {
    let [from, top, to] = brow_curve(form, fit, offsets, eye, r, side);
    vec![render::stroked(
        render::path(
            vec![
                render::move_to(from.0, from.1),
                render::quadratic_to(from, top, to),
            ],
            false,
        ),
        render::stroke(ink, 3.2 * form.weight, StrokeCap::Round, StrokeJoin::Miter),
        "wild-mood-brow",
    )]
}

/// The point at `t` of the quadratic curve from `a` over `b` to `c`.
pub(super) fn on_curve(a: (f64, f64), b: (f64, f64), c: (f64, f64), t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    (
        u * u * a.0 + 2.0 * u * t * b.0 + t * t * c.0,
        u * u * a.1 + 2.0 * u * t * b.1 + t * t * c.1,
    )
}

/// The mouth of `kind`, sized by `r`, about the point (`cx`, `my`).
pub(crate) fn mouth(
    form: &MouthForm,
    kind: MouthKind,
    (cx, my): (f64, f64),
    r: f64,
    accent: &str,
) -> Vec<Primitive> {
    let my = my + form.low * r;
    let line = |points: Vec<crate::Segment>, weight: f64, label: &str| {
        render::stroked(
            render::path(points, false),
            render::stroke(
                accent,
                weight * form.weight,
                StrokeCap::Round,
                StrokeJoin::Miter,
            ),
            label,
        )
    };
    // The two corners `half` from the middle and `down` below the line, the
    // right one lifted by a share of the corner gene, and the curve's
    // deepest control point.
    let ends = |half: f64, down: f64, share: f64| {
        let half = half * r * form.wide;
        let lift = 0.5 * share * form.corner * r;
        (
            (cx - half, my + down * r + lift),
            (cx + half, my + down * r - lift),
        )
    };
    let deep = |by: f64| (cx + form.skew * r, my + by * r * form.curve);
    let curve = |from: (f64, f64), over: (f64, f64), to: (f64, f64)| {
        vec![
            render::move_to(from.0, from.1),
            render::quadratic_to(from, over, to),
        ]
    };
    match kind {
        MouthKind::Arc => {
            let (from, to) = ends(0.5, 0.0, 1.0);
            vec![line(curve(from, deep(0.45), to), 2.4, "wild-mouth-arc")]
        }
        MouthKind::CatW => {
            let (from, to) = ends(0.8, 0.0, 0.7);
            let middle = (cx + 0.3 * form.skew * r, my + 0.1 * r * form.tooth_at);
            // Each half droops by its own amount.
            let half = |side: f64| {
                (
                    cx + side * 0.4 * r * form.wide,
                    my + 0.55 * r * form.curve * (1.0 + 0.6 * side * form.skew),
                )
            };
            let mut points = curve(from, half(-1.0), middle);
            points.push(render::quadratic_to(middle, half(1.0), to));
            vec![line(points, 2.4, "wild-mouth-cat")]
        }
        MouthKind::OpenHappy => {
            let (from, to) = ends(0.7, -0.1, 0.8);
            let depth = 1.0 + 0.55 * (form.curve - 1.0);
            let low = (cx + 0.6 * form.skew * r, my + 1.1 * r * depth);
            let tongue = 0.35 * r * form.tooth.0;
            let left = (cx - tongue + 0.3 * form.skew * r, my + 0.30 * r * depth);
            let right = (cx + tongue + 0.3 * form.skew * r, left.1);
            let tip = (cx + 0.5 * form.skew * r, my + 0.62 * r * depth);
            vec![
                render::filled(
                    render::path(curve(from, low, to), true),
                    "#4a2f33",
                    1.0,
                    Some(render::stroke(
                        accent,
                        2.0,
                        StrokeCap::Butt,
                        StrokeJoin::Round,
                    )),
                    "wild-mouth-open",
                ),
                render::filled(
                    render::path(curve(left, tip, right), true),
                    "#e88a93",
                    1.0,
                    None,
                    "wild-mouth-tongue",
                ),
            ]
        }
        MouthKind::Snaggle => {
            let from = (
                cx - 0.75 * r * form.wide,
                my + r * (0.15 + 0.3 * form.corner),
            );
            let to = (cx + 0.7 * r * form.wide, my - r * (0.1 + 0.5 * form.corner));
            let over = (cx + 0.6 * form.skew * r, my + 0.5 * r * form.curve);
            // The tooth hangs from the line, its two upper corners on it.
            let at = 0.68 + 0.13 * form.tooth_at;
            let half = 0.1 * form.tooth.0;
            let a = on_curve(from, over, to, at - half);
            let b = on_curve(from, over, to, at + half);
            let tip = (
                (a.0 + b.0) / 2.0 + 0.05 * r,
                (a.1 + b.1) / 2.0 + 0.38 * r * form.tooth.1,
            );
            vec![
                line(curve(from, over, to), 2.4, "wild-mouth-snaggle-line"),
                render::filled(
                    render::polygon(&[a, b, tip]),
                    "white",
                    1.0,
                    Some(render::stroke(
                        accent,
                        1.4,
                        StrokeCap::Butt,
                        StrokeJoin::Round,
                    )),
                    "wild-mouth-tooth",
                ),
            ]
        }
        MouthKind::Flat => {
            // Nearly straight whatever the genes say: a flat mouth is one.
            let (from, to) = ends(0.55, 0.0, 0.5);
            let over = (cx + form.skew * r, my + 0.35 * r * (form.curve - 1.0));
            vec![line(curve(from, over, to), 2.6, "wild-mouth-flat")]
        }
        MouthKind::OMouth => vec![render::filled(
            render::ellipse(
                cx,
                my + r * 0.2,
                r * 0.3 * form.wide,
                r * 0.38 * (0.5 + 0.5 * form.curve),
            ),
            "#4a2f33",
            1.0,
            Some(render::stroke(
                accent,
                1.8,
                StrokeCap::Butt,
                StrokeJoin::Miter,
            )),
            "wild-mouth-o",
        )],
        MouthKind::DownArc => {
            let (from, to) = ends(0.55, 0.35, 0.6);
            let over = (cx + 0.5 * form.skew * r, my + r * (0.35 - 0.6 * form.curve));
            vec![line(curve(from, over, to), 2.4, "wild-mouth-down")]
        }
        MouthKind::Fangs => {
            let (from, to) = ends(0.6, 0.0, 0.6);
            let over = deep(0.5);
            let mut out = vec![line(curve(from, over, to), 2.4, "wild-mouth-fangs-line")];
            for side in [-1.0, 1.0] {
                let at = 0.5 + side * (0.25 + 0.06 * form.tooth_at);
                let half = 0.115 * form.tooth.0;
                let a = on_curve(from, over, to, at - half);
                let b = on_curve(from, over, to, at + half);
                let tip = (
                    (a.0 + b.0) / 2.0,
                    (a.1 + b.1) / 2.0 + 0.45 * r * form.tooth.1,
                );
                out.push(render::filled(
                    render::polygon(&[a, b, tip]),
                    "white",
                    1.0,
                    None,
                    "wild-mouth-fang",
                ));
            }
            out
        }
    }
}
