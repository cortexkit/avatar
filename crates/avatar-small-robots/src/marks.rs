//! Markings and what is set into a hull: the chest fitting, and the paint
//! scheme, seams, rivets, markings and wear of the head.

use crate::draw::{disc, lamp, rays, rivets, seam, Ctx, DiscOpts, El, Out, NO_DOT};
use crate::face::Face;
use crate::geom::{line_path, poly_path, rrect, up_dir, Op, Path};
use crate::grow::panels::Skin;
use crate::hull::Hull;
use crate::kit::{hex, lerp, max, min, min3, Reader, Status, P2};
use crate::mood::MoodSpec;
use crate::robot::Robot;

const CHEST: usize = 1092;
const DECOR: usize = 1096;
const WEAR: usize = 1108;
/// The least half-width of a crown stripe; a narrower one is a seam.
const STRIPE_MIN_W: f64 = 3.0;

/// Seven-segment digits: which of the segments a..g each digit lights.
const DIGITS: [&str; 10] = [
    "abcdef", "bc", "abged", "abgcd", "fgbc", "afgcd", "afgecd", "abc", "abcdefg", "abfgcd",
];

fn segment(s: char) -> [f64; 4] {
    match s {
        'a' => [0.0, 0.0, 1.0, 0.0],
        'b' => [1.0, 0.0, 1.0, 1.0],
        'c' => [1.0, 1.0, 1.0, 2.0],
        'd' => [0.0, 2.0, 1.0, 2.0],
        'e' => [0.0, 1.0, 0.0, 2.0],
        'f' => [0.0, 0.0, 0.0, 1.0],
        _ => [0.0, 1.0, 1.0, 1.0],
    }
}

/// A number stencilled in seven-segment digits `h` tall, centred on (x, y).
fn digits_path(text: &[u32], x: f64, y: f64, h: f64) -> Path {
    let w = h * 0.5;
    let gap = h * 0.26;
    let n = text.len() as f64;
    let total = n * w + (n - 1.0) * gap;
    let mut d = Path::new();
    let mut x0 = x - total / 2.0;
    for digit in text {
        for s in DIGITS[*digit as usize].chars() {
            let g = segment(s);
            d.move_to([x0 + g[0] * w, y - h / 2.0 + g[1] * h / 2.0]);
            d.line_to([x0 + g[2] * w, y - h / 2.0 + g[3] * h / 2.0]);
        }
        x0 += w + gap;
    }
    d
}

/// Small shapes painted on a hull, as outlines in a square from -1 to 1.
fn decal_outline(kind: &str) -> &'static [P2] {
    match kind {
        "star" => &[
            [0.0, -1.0],
            [0.235, -0.324],
            [0.951, -0.309],
            [0.38, 0.124],
            [0.588, 0.809],
            [0.0, 0.4],
            [-0.588, 0.809],
            [-0.38, 0.124],
            [-0.951, -0.309],
            [-0.235, -0.324],
        ],
        "bolt" => &[
            [0.25, -1.0],
            [-0.55, 0.12],
            [-0.05, 0.12],
            [-0.3, 1.0],
            [0.55, -0.22],
            [0.05, -0.22],
        ],
        "arrow" => &[
            [0.0, -1.0],
            [0.75, -0.1],
            [0.28, -0.1],
            [0.28, 1.0],
            [-0.28, 1.0],
            [-0.28, -0.1],
            [-0.75, -0.1],
        ],
        _ => &[[0.0, -0.9], [0.95, 0.75], [-0.95, 0.75]],
    }
}

/// Head decal choices, including both picks that mean no decal.
pub const DECAL_NAMES: [&str; 8] = [
    "none", "none", "number", "star", "bars", "arrow", "bolt", "delta",
];

/// Crown paint choices, including the dipped scheme that now resolves to plain paint.
pub const DECOR_NAMES: [&str; 3] = ["plain", "stripe", "dipped"];

/// Head wear choices; the removed patch pick now means no wear.
pub const WEAR_NAMES: [&str; 4] = ["none", "dent", "none", "scratch"];

/// What is set into the chassis, or into a pod's hull under its face.
pub const CHEST_NAMES: [&str; 10] = [
    "none", "light", "panel", "vent", "gauge", "leds", "hatch", "stencil", "hazard", "grille",
];
const CHEST_WEIGHTS: [u32; 10] = [4, 5, 4, 3, 3, 4, 3, 3, 1, 2];

/// The fittings that would make a hull with a screen read as a monitor or
/// a television; the hull that carries a screen never carries them. A single
/// light under the screen is the set's power button.
fn under_screen(kind: &str) -> bool {
    matches!(
        kind,
        "panel" | "vent" | "leds" | "hatch" | "grille" | "light"
    )
}

#[derive(Clone, Debug)]
pub(crate) struct Chest {
    pub(crate) kind: &'static str,
    /// The middle of the room it is set into: 0, except on a lopsided hull.
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: f64,
    pub(crate) n: u32,
    pub(crate) text: Vec<u32>,
}

impl Chest {
    pub(crate) fn none() -> Self {
        Self {
            kind: "none",
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            n: 0,
            text: Vec::new(),
        }
    }
}

pub(crate) fn chest_draw(out: &mut Out, ctx: &Ctx, c: &Robot, md: &MoodSpec) {
    let ch = &c.chest;
    if ch.kind == "none" {
        return;
    }
    let p = &c.p;
    let (y, w, h) = (ch.y, ch.w, ch.h);
    let col = p.status(md.status);
    let line = if p.dark { p.paint.lite } else { p.paint.line };
    let class = match ch.kind {
        "light" => "rb-chest rb-chest-light",
        "panel" => "rb-chest rb-chest-panel",
        "vent" => "rb-chest rb-chest-vent",
        "gauge" => "rb-chest rb-chest-gauge",
        "leds" => "rb-chest rb-chest-leds",
        "hatch" => "rb-chest rb-chest-hatch",
        "stencil" => "rb-chest rb-chest-stencil",
        "hazard" => "rb-chest rb-chest-hazard",
        _ => "rb-chest rb-chest-grille",
    };
    out.group(class, &[Op::T(ch.x, 0.0)], |out| match ch.kind {
        "light" => {
            let r = min3(w, h, 9.0);
            if ctx.fine {
                disc(out, ctx, [0.0, y], r + 2.4, &p.metal, NO_DOT);
            }
            lamp(out, ctx, [0.0, y], r, col, &p.metal);
            if md.rays {
                rays(
                    out,
                    ctx,
                    [0.0, y],
                    r + 2.0,
                    col,
                    &[-120.0, -60.0, 0.0, 60.0, 120.0],
                );
            }
        }
        "panel" => {
            seam(
                out,
                ctx,
                &poly_path(&rrect(-w, y - h, w, y + h, 3.0)),
                line,
                1.4,
                None,
            );
            rivets(
                out,
                ctx,
                &[
                    [-w + 3.5, y - h + 3.5],
                    [w - 3.5, y - h + 3.5],
                    [-w + 3.5, y + h - 3.5],
                    [w - 3.5, y + h - 3.5],
                ],
                &p.metal,
            );
        }
        "vent" => {
            let mut d = Path::new();
            for i in 0..4 {
                let yy = y - h + (f64::from(i) + 0.5) * h / 2.0;
                d.move_to([-w + 2.0, yy]);
                d.line_to([w - 2.0, yy]);
            }
            out.put(
                El::path(&d)
                    .class("rb-vent")
                    .stroke(
                        if p.dark { p.paint.line } else { p.paint.dark },
                        max(2.2, ctx.line_w * 0.6),
                    )
                    .round_cap(),
            );
            seam(out, ctx, &d, p.paint.line, 0.9, Some(0.7));
        }
        "gauge" => {
            let r = min3(w, h + 2.0, 10.0);
            let u = up_dir(md.needle * 62.0);
            disc(
                out,
                ctx,
                [0.0, y],
                r,
                &p.metal,
                DiscOpts {
                    keep: true,
                    fill: Some(p.white),
                    dot: false,
                    ..DiscOpts::default()
                },
            );
            if ctx.size >= 48.0 {
                out.put(
                    El::path(&line_path(
                        &[
                            [0.0, y + r * 0.25],
                            [u[0] * r * 0.8, y + r * 0.25 + u[1] * r * 0.8],
                        ],
                        false,
                    ))
                    .stroke(p.status(Status::Err), max(1.6, ctx.line_w * 0.5))
                    .round_cap(),
                );
            }
        }
        "leds" => {
            let n = f64::from(ch.n);
            let r = min(3.4, (w - 2.0) / n);
            for i in 0..ch.n {
                let key = md.leds[(i % 4) as usize];
                let x = (f64::from(i) - (n - 1.0) / 2.0) * (2.0 * w - 2.0 * r - 2.0)
                    / max(1.0, n - 1.0);
                lamp(out, ctx, [x, y], r, p.status(key), &p.metal);
            }
        }
        "hatch" => {
            seam(
                out,
                ctx,
                &poly_path(&rrect(-w, y - h, w, y + h, 2.0)),
                line,
                1.4,
                None,
            );
            seam(
                out,
                ctx,
                &line_path(&[[w - 5.0, y - 2.5], [w - 5.0, y + 2.5]], false),
                line,
                2.0,
                None,
            );
            rivets(
                out,
                ctx,
                &[[-w - 0.5, y - h * 0.5], [-w - 0.5, y + h * 0.5]],
                &p.metal,
            );
        }
        "stencil" => seam(
            out,
            ctx,
            &digits_path(&ch.text, 0.0, y, min(2.0 * h, 15.0)),
            if p.dark { p.paint.lite } else { p.paint.line },
            1.9,
            None,
        ),
        "hazard" => {
            let d = poly_path(&rrect(-w, y - h * 0.62, w, y + h * 0.62, 2.0));
            out.put(El::path(&d).fill(hex(0xf6c531)));
            if ctx.fine {
                let mut st = Path::new();
                let mut x = -w - h;
                while x < w + h {
                    st.move_to([x, y + h]);
                    st.line_to([x + h * 1.6, y - h]);
                    x += 7.0;
                }
                out.put(
                    El::path(&st)
                        .stroke(hex(0x2a262d), 2.6)
                        .clip(crate::draw::clip_of(&d)),
                );
            }
            out.put(
                El::path(&d)
                    .stroke(hex(0x2a262d), min(ctx.line_w * 0.6, 2.4))
                    .round_join(),
            );
        }
        _ => {
            if !ctx.fine {
                return;
            }
            for i in 0..3 {
                for j in 0..2 {
                    out.put(
                        El::circle(
                            [
                                (f64::from(i) - 1.0) * w * 0.6,
                                y + (f64::from(j) - 0.5) * h * 0.9,
                            ],
                            1.7,
                        )
                        .fill(if p.dark {
                            p.paint.line
                        } else {
                            p.paint.dark
                        }),
                    );
                }
            }
        }
    });
}

/// Chooses what is set into the chassis, given the room there is: a middle
/// height and the half-width and half-height of the room. With `kept`, it
/// is there exactly when version 3's robot of the same genome has it.
pub(crate) fn plug_chest(
    r: &Reader,
    pod: bool,
    f: &Face,
    y: f64,
    w: f64,
    h: f64,
    kept: Option<bool>,
) -> Chest {
    let o = CHEST;
    let roomy = !(w < 6.0 || h < 4.5);
    if !kept.unwrap_or(roomy) {
        return Chest::none();
    }
    // A kept fitting has at least the room version 3 asks for.
    let (w, h) = if kept.is_some() {
        (max(w, 6.0), max(h, 4.5))
    } else {
        (w, h)
    };
    let mut kind = CHEST_NAMES[r.pick(o, 0, &CHEST_WEIGHTS, 0)];
    // A pod's hull is its head, so what is set into it sits right under its face.
    if pod && f.screen.is_some() && under_screen(kind) {
        kind = "none";
    }
    if kind == "none" {
        return Chest::none();
    }
    let k = r.lin(o + 2, 0, 2, 0.76, 1.0);
    let mut chest = Chest {
        kind,
        y,
        w: min(w, 20.0) * k,
        h: min(h, 13.0) * k,
        ..Chest::none()
    };
    if kind == "leds" {
        chest.n = 3 + r.raw(o + 1, 0, 1);
    }
    if kind == "stencil" {
        chest.text = vec![r.raw(o + 1, 1, 3) + 1, r.raw(o + 1, 4, 3)];
    }
    chest
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    /// The middle of the row: 0, except on a lopsided hull.
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) seam: bool,
    pub(crate) rivets: bool,
}

/// A marking or a mark of wear: what it is, where, and how large.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub(crate) kind: &'static str,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) s: f64,
    pub(crate) text: Vec<u32>,
}

/// The seams, rivets, markings and wear of a head.
#[derive(Clone, Debug)]
pub(crate) struct Decor {
    pub(crate) rows: Vec<Row>,
    pub(crate) scheme: &'static str,
    pub(crate) top: f64,
    /// The middle of a stripe: 0, except on a lopsided hull.
    pub(crate) stripe_x: f64,
    pub(crate) stripe_w: f64,
    stripe_clear: f64,
    pub(crate) six: bool,
    pub(crate) decal: Option<Spot>,
    pub(crate) wear: Option<Spot>,
}

impl Decor {
    pub(crate) fn plain() -> Self {
        Self {
            rows: Vec::new(),
            scheme: DECOR_NAMES[0],
            top: 0.0,
            stripe_x: 0.0,
            stripe_w: 0.0,
            stripe_clear: 0.0,
            six: false,
            decal: None,
            wear: None,
        }
    }
}

/// The seams, rivets and markings of a head, drawn between its paint and
/// its outline. All but the paint scheme is for the large sizes.
pub(crate) fn head_marks(out: &mut Out, ctx: &Ctx, c: &Robot) {
    draw_head_marks(out, ctx, c, Skin::Drawn);
}

/// The panels of a grown head, as `skin` says.
pub(crate) fn head_skin(out: &mut Out, ctx: &Ctx, c: &Robot, skin: Skin) {
    let p = &c.p;
    crate::grow::panels::draw(
        out,
        ctx,
        &c.head_panels,
        &c.head.poly,
        0.0,
        &p.paint,
        &p.metal,
        if p.dark { p.paint.lite } else { p.paint.line },
        skin,
    );
}

/// The head's markings with its panels drawn as `skin` says. The lid of a
/// can-shaped hull is a shape of its own, so it is only in the 2D drawing.
pub(crate) fn draw_head_marks(out: &mut Out, ctx: &Ctx, c: &Robot, skin: Skin) {
    let d = &c.decor;
    let p = &c.p;
    let hull = &c.head;
    let line = if p.dark { p.paint.lite } else { p.paint.line };
    let clip = || crate::draw::clip_of(&poly_path(&hull.pts));
    head_skin(out, ctx, c, skin);
    // A stripe of the second paint down the middle of the crown.
    if d.scheme == "stripe" {
        out.put(
            El::rect(
                d.stripe_x - d.stripe_w,
                -hull.h - 2.0,
                2.0 * d.stripe_w,
                hull.h + 2.0 + d.top - 1.0,
            )
            .class("rb-stripe")
            .fill(p.accent.base)
            .clip(clip()),
        );
    }
    if !ctx.fine {
        return;
    }
    if skin == Skin::Drawn && hull.kind == "can" {
        let e = lerp(6.0, 10.0, hull.a);
        let lid = if c.picks.is_some() {
            // A grown can's lid sits on its own top, as wide as the top is,
            // and stays inside the outline.
            El::ellipse(
                hull.top_mid(),
                -hull.h + e,
                hull.hw_at(-hull.h + e) - 1.5,
                e - 1.0,
            )
            .clip(clip())
        } else {
            El::ellipse(0.0, -hull.h + e, hull.w - 1.5, e - 1.0)
        };
        out.put(
            lid.class("rb-lid")
                .fill(p.paint.lite)
                .stroke(p.paint.line, 1.4),
        );
    }
    for row in &d.rows {
        let hw = hull.hw_at(row.y) - 5.0;
        if row.seam {
            seam(
                out,
                ctx,
                &line_path(
                    &[[row.x - hw - 3.5, row.y], [row.x + hw + 3.5, row.y]],
                    false,
                ),
                line,
                1.3,
                Some(0.75),
            );
        }
        if row.rivets {
            let ks: &[f64] = if d.six {
                &[-0.9, -0.62, -0.34, 0.34, 0.62, 0.9]
            } else {
                &[-0.86, -0.5, 0.5, 0.86]
            };
            let dy = if row.seam {
                if row.y < d.top {
                    4.5
                } else {
                    -4.5
                }
            } else {
                0.0
            };
            let list: Vec<P2> = ks
                .iter()
                .map(|k| [row.x + k * hw, row.y + dy])
                .filter(|q| {
                    d.scheme != "stripe" || (q[0] - d.stripe_x).abs() > d.stripe_clear + 3.0
                })
                .collect();
            rivets(out, ctx, &list, &p.metal);
        }
    }
    if let Some(v) = c.side_vents {
        let [xl, xr, y, k] = v;
        // A grown robot's slots have their own length and spacing.
        let (gl, gs) = c
            .side_shape
            .as_ref()
            .map_or((1.0, 1.0), |g| (g.len, g.widths[0]));
        let mut path = Path::new();
        for side in [-1.0, 1.0] {
            let x = if side < 0.0 { xl } else { xr };
            for i in -1..=1 {
                let yy = y + f64::from(i) * 4.5 * k * gs;
                path.move_to([side * (x - 5.0), yy]);
                path.line_to([side * (x - 5.0 - 8.0 * k * gl), yy]);
            }
        }
        seam(out, ctx, &path, p.paint.line, 2.2, None);
    }
    if let Some(m) = &d.decal {
        let ink = p.accent.base;
        match m.kind {
            "number" => seam(
                out,
                ctx,
                &digits_path(&m.text, m.x, m.y, m.s * 1.7),
                line,
                1.7,
                None,
            ),
            "bars" => {
                let mut path = Path::new();
                for k in [-0.6, 0.0, 0.6] {
                    path.move_to([m.x - m.s, m.y + k * m.s]);
                    path.line_to([m.x + m.s, m.y + k * m.s]);
                }
                seam(out, ctx, &path, ink, 2.4, None);
            }
            kind => {
                let pts: Vec<P2> = decal_outline(kind)
                    .iter()
                    .map(|q| [m.x + q[0] * m.s, m.y + q[1] * m.s])
                    .collect();
                out.put(
                    El::path(&line_path(&pts, true))
                        .class("rb-decal")
                        .fill(ink)
                        .stroke(p.accent.line, 1.0)
                        .round_join(),
                );
            }
        }
    }
    if let Some(m) = &d.wear {
        let (x, y) = (m.x, m.y);
        match m.kind {
            "dent" => {
                let mut a = Path::new();
                a.move_to([x - 5.0, y - 2.0]);
                a.quad_to([x - 5.0, y - 2.0], [x, y + 5.0], [x + 5.0, y - 2.0]);
                a.move_to([x - 2.5, y + 3.5]);
                a.quad_to([x - 2.5, y + 3.5], [x + 1.0, y + 6.0], [x + 4.0, y + 3.0]);
                seam(out, ctx, &a, p.paint.dark, 1.8, None);
                let mut b = Path::new();
                b.move_to([x - 4.0, y - 4.0]);
                b.quad_to([x - 4.0, y - 4.0], [x, y - 1.5], [x + 4.0, y - 4.0]);
                seam(out, ctx, &b, p.paint.lite, 1.3, None);
            }
            _ => {
                let mut a = Path::new();
                a.move_to([x - 6.0, y + 3.0]);
                a.line_to([x + 2.0, y - 4.0]);
                a.move_to([x - 1.0, y + 4.5]);
                a.line_to([x + 6.0, y - 2.0]);
                a.move_to([x - 5.0, y - 2.0]);
                a.line_to([x - 2.0, y - 4.5]);
                seam(out, ctx, &a, p.paint.lite, 1.2, Some(0.9));
            }
        }
    }
}

/// How far up and down the head the face reaches, with a little room round it.
pub(crate) struct Extent {
    pub(crate) top: f64,
    pub(crate) bot: f64,
}

pub(crate) fn face_extent(f: &Face) -> Extent {
    let b = f.bx;
    if f.screen.is_some() {
        return Extent {
            top: b.cy - b.fh - 5.0,
            bot: b.cy + b.fh + 5.0,
        };
    }
    let mouth = f.mouth.kind != crate::face::MouthKind::None;
    let mut top = if mouth { f.mouth.y - 12.0 } else { b.cy };
    let mut bot = if mouth { f.mouth.y + 11.0 } else { b.cy };
    for e in &f.eyes {
        top = min(top, e.y - e.ry * 1.16 - if f.brow_room { 9.0 } else { 2.0 });
        bot = max(bot, e.y + e.ry * 1.16 + 2.0);
    }
    Extent { top, bot }
}

/// Chooses the seams, rivets, markings and wear of a head from the room
/// its face leaves. With `kept`, the head has the paint scheme, rows,
/// marking and wear version 3's robot of the same genome has, laid out in
/// the room this head's face leaves.
pub(crate) fn plug_decor(
    r: &Reader,
    hull: &Hull,
    f: &Face,
    has_body: bool,
    chest: &Chest,
    ext: &Extent,
    kept: Option<&Decor>,
) -> Decor {
    let o = DECOR;
    let mut d = Decor::plain();
    let face_top = ext.top;
    let face_bot = ext.bot;
    // The top over the middle of the face, which is 0 unless the hull is lopsided.
    let mx = f.x0;
    let crown = hull.top_at(mx);
    // A pod with something set into it under the face has no free band there.
    let top_room = face_top - crown;
    let bot_room = if !has_body && chest.kind != "none" {
        0.0
    } else {
        -face_bot
    };
    d.top = face_top;
    if let Some(was) = kept {
        return kept_decor(r, hull, was, crown, top_room, bot_room, d);
    }
    if top_room >= 9.0 && r.pick(o, 0, &[2, 1, 1], 0) == 1 {
        // A stripe of the second paint down the middle of the crown is at
        // least three times as long as wide. A shorter, wider one reads as a
        // sticking plaster, so a crown with no room for a long enough stripe
        // stays plain.
        let clear = r.lin(o, 2, 2, 5.0, 11.0);
        let most = (top_room - 1.0) / 6.0;
        if min(clear, most) >= STRIPE_MIN_W {
            d.scheme = DECOR_NAMES[1];
            d.stripe_clear = clear;
            d.stripe_w = min(clear, most);
        }
    }
    // The pick's third scheme was a dipped foot, a band of the second paint
    // round the bottom of a pod. It read as trousers, a skirt or a bib, so it
    // leaves the hull plain.

    // A row over the face and a row under it: a seam, rivets, both or neither.
    if top_room >= 11.0 {
        let v = r.raw(o + 1, 0, 2);
        if v != 0 {
            d.rows.push(Row {
                x: 0.0,
                y: crown + top_room * 0.55,
                seam: v & 1 != 0,
                rivets: v & 2 != 0,
            });
        }
    }
    if bot_room >= 11.0 {
        let v = r.raw(o + 1, 2, 2);
        if v != 0 {
            d.rows.push(Row {
                x: 0.0,
                y: -bot_room * 0.45,
                seam: v & 1 != 0,
                rivets: v & 2 != 0,
            });
        }
    }
    if d.rows.iter().any(|row| row.rivets) {
        d.six = r.flag(o + 4, 0);
    }
    // A marking and a mark of wear, each to one side of a free band.
    let stripe = d.scheme == "stripe";
    let clear = d.stripe_clear;
    let spot = |side: f64, top_band: bool| -> Option<Spot> {
        let (y, room) = if top_band {
            (crown + top_room * 0.5, top_room)
        } else {
            (-bot_room * 0.5, bot_room)
        };
        let x = side * min(hull.hw_at(y - room * 0.3), hull.hw_at(y + room * 0.3)) * 0.56;
        let need = if stripe { clear + 9.0 } else { 12.0 };
        (room >= 13.0 && x.abs() >= need).then(|| Spot {
            kind: "none",
            x,
            y,
            s: min(room * 0.3, 6.5),
            text: Vec::new(),
        })
    };
    let top = spot(1.0, true).is_some();
    let bottom = spot(1.0, false).is_some();
    let mark_side = || if r.flag(o + 2, 3) { 1.0 } else { -1.0 };
    if top || bottom {
        let mut dk = DECAL_NAMES[r.raw(o + 2, 0, 3) as usize];
        // Beside a screen, three short bars are a vent.
        if dk == "bars" && f.screen.is_some() {
            dk = "none";
        }
        if dk != "none" {
            let mut decal = spot(mark_side(), top).expect("the band has room for a marking");
            decal.kind = dk;
            if dk == "number" {
                decal.text = vec![r.raw(o + 2, 4, 3) + 1, r.raw(o + 3, 0, 3)];
            }
            d.decal = Some(decal);
        }
    }
    if top || bottom {
        // The wear gene's third kind was a riveted patch. Beside a screen it
        // was a drive slot or a panel of buttons, and anywhere else a sticking
        // plaster, so that kind leaves the hull unworn.
        let wk = WEAR_NAMES[r.raw(WEAR, 0, 2) as usize];
        if wk != "none" {
            let band_top = if top && bottom { r.flag(WEAR, 2) } else { top };
            let mut at = spot(-mark_side(), band_top).expect("the band has room for wear");
            at.kind = wk;
            d.wear = Some(at);
        }
    }
    d
}

/// The decor version 3 chose (`was`), laid out again on a grown head: the
/// same paint scheme, and each row, marking and mark of wear in the band
/// version 3 put it in, where the same rules place it in this head's room.
fn kept_decor(
    r: &Reader,
    hull: &Hull,
    was: &Decor,
    crown: f64,
    top_room: f64,
    bot_room: f64,
    mut d: Decor,
) -> Decor {
    d.scheme = was.scheme;
    if was.scheme == DECOR_NAMES[1] {
        // Narrower if the crown has less room than version 3's, so that it
        // stays at least three times as long as wide.
        let clear = r.lin(DECOR, 2, 2, 5.0, 11.0);
        d.stripe_clear = clear;
        d.stripe_w = max(min(clear, (top_room - 1.0) / 6.0), 1.0);
        d.stripe_x = hull.top_mid();
    }
    for row in &was.rows {
        let y = if row.y < was.top {
            crown + top_room * 0.55
        } else {
            -bot_room * 0.45
        };
        d.rows.push(Row {
            x: hull.mid_at(y),
            y,
            ..row.clone()
        });
    }
    d.six = was.six;
    let spot = |s: &Spot| {
        let (y, room) = if s.y < was.top {
            (crown + top_room * 0.5, top_room)
        } else {
            (-bot_room * 0.5, bot_room)
        };
        let side = if s.x < 0.0 { -1.0 } else { 1.0 };
        let half = min(hull.hw_at(y - room * 0.3), hull.hw_at(y + room * 0.3));
        Spot {
            x: hull.mid_at(y) + side * half * 0.56,
            y,
            s: min(max(room, 8.0) * 0.3, 6.5),
            ..s.clone()
        }
    };
    d.decal = was.decal.as_ref().map(spot);
    d.wear = was.wear.as_ref().map(spot);
    d
}
