//! The running gear's geometry, placed: what the drawing strokes and fills,
//! and what [`crate::layout`] hands out for version 4.
//!
//! The functions that take `gs` serve every version: without it they give
//! version 3's numbers, with it the grown ones.

use crate::gear::Limb;
use crate::geom::{cp, rrect, up_dir, Cp};
use crate::grow::limbs::BoltHead;
use crate::grow::running::GearShape;
use crate::grow::shapes::{Spring, Taper};
use crate::kit::{hyp, lerp, max, min, mix, P2};

/// A straight rod: its ends and its width.
pub(crate) type Rod = ([P2; 2], f64);

/// A grown leg of two parts, in drawing order, each with whether it is
/// painted rather than bare metal, and the bolt at its knee.
#[derive(Clone, Debug)]
pub(crate) struct LegParts {
    pub(crate) parts: [(Taper, bool); 2],
    pub(crate) knee: BoltHead,
}

/// A grown leg from the hip to the ankle `t` with its knee at `e`, built as
/// `lm` says: it tapers through its own widths at the hip, the knee and the
/// ankle.
pub(crate) fn leg_parts(lm: Limb, sc: f64, hip: P2, e: P2, t: P2, g: &GearShape) -> LegParts {
    let [a, b, k] = g.leg;
    let part = |w: f64, from: f64, to: f64| [w * from, w * (from + to) / 2.0, w * to];
    // The thigh's and the shin's width, which of them are painted, and the
    // knee's radius.
    let (upper, lower, paint, knee) = match lm.build {
        "rod" => (lm.w, lm.w, [false, false], lm.w * 0.92),
        "shell" => (lm.w, lm.w * 0.9, [true, true], lm.w * 0.46),
        _ => (7.0 * sc, lm.w * 1.05, [false, true], 5.4 * sc),
    };
    let shin = Taper {
        a: e,
        b: t,
        w: part(lower, b, k),
    };
    let thigh = Taper {
        a: hip,
        b: e,
        w: part(upper, a, b),
    };
    LegParts {
        parts: [(shin, paint[1]), (thigh, paint[0])],
        knee: BoltHead::new(e, knee * lm.joint * g.knee.size, &g.knee),
    }
}

/// A grown splayed leg from its hip over the knee `e` to its foot `t`, `lw`
/// wide in version 3, `jk` the size of its knee.
pub(crate) fn splayed_parts(lw: f64, jk: f64, hip: P2, e: P2, t: P2, g: &GearShape) -> LegParts {
    let [th, sh, _] = g.splay;
    let a = lw * th;
    let b = lw * 0.86 * sh;
    let thigh = Taper {
        a: hip,
        b: e,
        w: [a, (a + b) / 2.0, b],
    };
    let shin = Taper {
        a: e,
        b: t,
        w: [b, b * 0.9, b * 0.75],
    };
    LegParts {
        parts: [(thigh, false), (shin, false)],
        knee: BoltHead::new(e, lw * 0.9 * jk * g.knee.size, &g.knee),
    }
}

/// The flat pad a splayed leg ends in at `t`.
pub(crate) fn splayed_pad(t: P2, sc: f64, gs: Option<&GearShape>) -> Vec<Cp> {
    let half = 6.0 * sc * gs.map_or(1.0, |g| g.splay[2]);
    rrect(t[0] - half, t[1] - 1.0, t[0] + half, t[1] + 3.0, 1.8)
}

/// A piston leg from the hip to the ankle `a`: the thin rod, and the
/// cylinder over its upper part.
pub(crate) fn piston_parts(hip: P2, a: P2, w: f64, rest: f64, gs: Option<&GearShape>) -> [Rod; 2] {
    let d = hyp(a[0] - hip[0], a[1] - hip[1]);
    let [cover, thin] = gs.map_or([0.56, 0.46], |g| g.piston);
    [
        ([hip, a], w * thin),
        ([hip, mix(hip, a, min(0.86, rest * cover / d))], w),
    ]
}

/// The spring of a leg from the hip to the ankle `a`.
pub(crate) fn leg_spring(hip: P2, a: P2, amp: f64, sc: f64, gs: Option<&GearShape>) -> Spring {
    let (n, k) = gs.map_or((6, 1.0), |g| {
        (6 + (g.coil[1] * 2.4).round() as i32 * 2, g.coil[0])
    });
    Spring {
        ends: [hip, a],
        swing: amp * k,
        runs: n as u32,
        half_width: 3.3 * sc / 2.0,
    }
}

/// A grown foot, placed.
#[derive(Clone, Debug)]
pub(crate) enum FootParts {
    /// A dome: its two ends on the ground and the two points its edge bends
    /// towards.
    Dome([P2; 4]),
    /// A painted block.
    Block(Vec<Cp>),
    /// Three toes and the ball they come out of: the outer toes as one
    /// line, the middle one, their width, and the ball's middle and radius.
    Toes {
        lines: [Vec<P2>; 2],
        w: f64,
        joint: (P2, f64),
    },
    /// A ball: its middle and radius.
    Ball(P2, f64),
    /// A roller: its middle, its radius and its hub's radius.
    Roller(P2, f64, f64),
    /// A rubber cup.
    Sucker(Vec<Cp>),
    /// A flat pad, with the line of its rubber sole when it is deep enough
    /// to have one.
    Pad(Vec<Cp>, Option<[P2; 2]>),
}

/// A grown foot at (x, y): the kind version 3 draws there, with its own
/// width, height and corners.
pub(crate) fn foot_parts(kind: &str, at: P2, fs: f64, g: &GearShape) -> FootParts {
    let [x, y] = at;
    let fw = fs * g.foot[0];
    let fh = fs * g.foot[1];
    let round = g.foot[2];
    match kind {
        "dome" => FootParts::Dome([
            [x - 11.0 * fw, y],
            [x - 11.0 * fw * (1.0 - 0.3 * round), y - 13.5 * fh],
            [x + 11.0 * fw * (1.0 - 0.3 * round), y - 13.5 * fh],
            [x + 11.0 * fw, y],
        ]),
        "block" => FootParts::Block(rrect(
            x - 8.5 * fw,
            y - 11.5 * fh,
            x + 8.5 * fw,
            y,
            lerp(1.0, 5.0, round),
        )),
        "toes" => FootParts::Toes {
            lines: [
                vec![
                    [x - 11.0 * fw, y - 1.8],
                    [x, y - 6.5 * fh],
                    [x + 11.0 * fw, y - 1.8],
                ],
                vec![[x, y - 6.5 * fh], [x, y - 1.8]],
            ],
            w: 3.6 * fs,
            joint: ([x, y - 6.5 * fh], 3.4 * fs * lerp(0.8, 1.3, round)),
        },
        "ball" | "roller" => {
            let r = (if kind == "ball" { 7.2 } else { 7.8 }) * (fw * fh).sqrt();
            if kind == "ball" {
                FootParts::Ball([x, y - r], r)
            } else {
                FootParts::Roller([x, y - r], r, r * g.hub * 0.8)
            }
        }
        "sucker" => FootParts::Sucker(vec![
            cp(x - 10.5 * fw, y, 2.0),
            cp(x - 3.5 * fw, y - 9.5 * fh, lerp(0.5, 3.0, round)),
            cp(x + 3.5 * fw, y - 9.5 * fh, lerp(0.5, 3.0, round)),
            cp(x + 10.5 * fw, y, 2.0),
        ]),
        _ => FootParts::Pad(
            rrect(
                x - 10.5 * fw,
                y - 6.8 * fh,
                x + 10.5 * fw,
                y,
                lerp(1.0, 3.4, round) * fh,
            ),
            // A sole of rubber under a deep pad.
            (fh > 1.05 * fs).then_some([[x - 9.5 * fw, y - 2.2], [x + 9.5 * fw, y - 2.2]]),
        ),
    }
}

/// How thick a rubber sole is.
pub(crate) const SOLE: f64 = 2.2;

/// The rubber cup a hose leg ends in at `a`.
pub(crate) fn hose_cup(a: P2, sc: f64) -> Vec<Cp> {
    vec![
        cp(a[0] - 9.5 * sc, 0.0, 2.0),
        cp(a[0] - 3.5 * sc, -8.0 * sc, 1.5),
        cp(a[0] + 3.5 * sc, -8.0 * sc, 1.5),
        cp(a[0] + 9.5 * sc, 0.0, 2.0),
    ]
}

/// How many ribs divide a hose leg.
pub(crate) fn hose_ribs(gs: Option<&GearShape>) -> u32 {
    gs.map_or(7, |g| (7 + (g.hose[1] * 2.4).round() as i32) as u32)
}

/// How far apart the lugs of a tyre or a belt are, `gap` in version 3.
pub(crate) fn lug_gap(gap: f64, gs: Option<&GearShape>) -> f64 {
    gap * gs.map_or(1.0, |g| g.tread)
}

/// A track pod seen from its end, `x0` its left edge.
pub(crate) fn pod_pts(x0: f64, th: f64, tw: f64, gs: Option<&GearShape>) -> Vec<Cp> {
    let corner = min(tw * 0.42, 8.0) * gs.map_or(1.0, |g| g.belt[0] * 1.6);
    rrect(x0, -th, x0 + tw, 0.0, corner)
}

/// A tyre seen from the front, `x0` its left edge.
pub(crate) fn tyre_pts(x0: f64, r: f64, tw: f64) -> Vec<Cp> {
    rrect(x0, -2.0 * r, x0 + tw, 0.0, min(tw * 0.45, 7.0))
}

/// How thick a track's belt is.
const BELT: f64 = 4.6;

/// A track's belt seen from the side: its outer and its inner outline.
pub(crate) fn belt_pts(th: f64, tw: f64, gs: Option<&GearShape>) -> [Vec<Cp>; 2] {
    let corner = th / 2.0 * gs.map_or(1.0, |g| g.belt[0]);
    [
        rrect(-tw, -th, tw, 0.0, corner),
        rrect(-tw + BELT, -th + BELT, tw - BELT, -BELT, th / 2.0 - BELT),
    ]
}

/// The wheels a track runs round: each one's middle and radius.
pub(crate) fn track_wheels(
    th: f64,
    tw: f64,
    wheels: u32,
    wr: f64,
    gs: Option<&GearShape>,
) -> Vec<(P2, f64)> {
    (0..wheels)
        .map(|i| {
            let x = if wheels == 1 {
                0.0
            } else {
                lerp(
                    -tw + th / 2.0,
                    tw - th / 2.0,
                    f64::from(i) / f64::from(wheels - 1),
                )
            };
            let own = gs.map_or(1.0, |g| g.wheels[(i % 4) as usize]);
            ([x, -th / 2.0], wr * own)
        })
        .collect()
}

/// The holes round the hub of a wheel turned to face us: each one's middle
/// and radius.
pub(crate) fn wheel_holes(ctr: P2, r: f64, spokes: u32, gs: Option<&GearShape>) -> Vec<(P2, f64)> {
    let (n, at, size) = gs.map_or((spokes, 0.34, 1.0), |g| {
        let more = (g.spokes * 1.4).round() as i32;
        ((spokes as i32 + more).max(3) as u32, g.hub * 0.6, g.spoke)
    });
    (0..n)
        .map(|i| {
            let u = up_dir(f64::from(i) * 360.0 / f64::from(n));
            (
                [ctr[0] + u[0] * r * at, ctr[1] + u[1] * r * at],
                max(1.3, r * 0.08) * size,
            )
        })
        .collect()
}

/// The spokes of a grown wheel of radius `r` seen from its tread, which the
/// drawing has no place for: how many, and half their thickness.
pub(crate) fn spokes(r: f64, g: &GearShape) -> (u32, f64) {
    let n = 5 + (g.spokes * 2.0).round() as i32;
    (n as u32, max(0.8, r * 0.055) * g.spoke)
}

/// The band painted round a ball: the curve it follows (its ends and the
/// point it bends towards) and its width.
pub(crate) fn ball_band(r: f64, gs: Option<&GearShape>) -> ([P2; 3], f64) {
    (
        [
            [-r * 0.86, -r * 0.5],
            [0.0, -r * 0.05],
            [r * 0.86, -r * 0.5],
        ],
        r * 0.2 * gs.map_or(1.0, |g| g.band),
    )
}

/// A nozzle's outline, from its mount at `under_top` to its outlet at `nh`,
/// `corner` how far the outlet's corners are cut.
pub(crate) fn nozzle_pts(top: f64, bot: f64, under_top: f64, nh: f64, corner: f64) -> Vec<Cp> {
    vec![
        cp(-bot, nh, corner),
        cp(-top, under_top, 1.5),
        cp(top, under_top, 1.5),
        cp(bot, nh, corner),
    ]
}

/// The lip round a grown nozzle's outlet, `bot` wide to each side at `nh`,
/// when its skirt flares far enough to show one.
pub(crate) fn skirt_pts(bot: f64, nh: f64, gs: Option<&GearShape>) -> Option<Vec<Cp>> {
    let flare = gs?.nozzle[2];
    if flare < 0.35 {
        return None;
    }
    let w = bot * (1.0 + 0.3 * flare);
    Some(rrect(-w, nh - 3.0, w, nh + 1.0, 1.6))
}

/// One side of a jet's flame of length `len`: where it leaves the nozzle,
/// the point its edge bends towards and its tip.
pub(crate) fn flame_edge(bot: f64, nh: f64, len: f64, fw: f64) -> [P2; 3] {
    [
        [bot * 0.92, nh - 1.0],
        [bot * 0.5 * fw, nh + len * 0.6],
        [0.0, nh + len],
    ]
}

/// The rings of light under an emitter: each one's height, half-width and
/// half-height.
pub(crate) fn light_rings(bot: f64, nh: f64, thrust: f64, rings: u32) -> Vec<[f64; 3]> {
    (0..rings)
        .map(|i| {
            let fi = f64::from(i);
            [
                nh + 7.0 + fi * 9.5 * thrust,
                bot * (1.0 - 0.2 * fi),
                3.6 - 0.5 * fi,
            ]
        })
        .collect()
}
