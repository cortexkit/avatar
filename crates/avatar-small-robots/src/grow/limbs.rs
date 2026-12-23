//! Grown arms and hands: the limbs of version 4.
//!
//! A version 3 arm is a rod of one width with a disc at each joint, and a
//! hand is one of eight drawings. Version 4 keeps the arm's build and the
//! hand's kind, and grows their shapes: each part of the arm tapers through
//! its own widths at its ends and middle, the shoulder and the elbow are
//! bolt heads of their own size and shape, and bands sit round the arm where
//! the genome puts them. A gripping hand (clamp, pincer, claw, fork) is one
//! hand of two to four fingers, each with its own length, bend, width and
//! tip, on a palm of its own; its kind gives the numbers and the genes move
//! them. A mitt, a ball, a magnet and a sucker keep their form and take
//! their own proportions.

use crate::arms::{ArmPose, Arms};
use crate::draw::{disc, hose, plate, rod, seam, Ctx, DiscOpts, El, Out, NO_DOT};
use crate::geom::{cpp, line_path, place, rrect, unit_of, Cp, Path};
use crate::grow::genes::Genes;
use crate::grow::shapes::Taper;
use crate::kit::{lerp, max, min, mix, Material, MAGNET, MAGNET_TIP, P2};
use crate::mood::MoodSpec;
use crate::robot::{Pose, Robot};

/// The handle length that makes a cubic follow a quarter of a circle.
const KAPPA: f64 = 0.5523;

/// A bolt head at a joint: its size as a multiple of the version 3 disc,
/// how round its corners are (0.5 a rounded square, 1 a disc), and the share
/// of its radius its dark hub takes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Joint {
    pub(crate) size: f64,
    pub(crate) corner: f64,
    pub(crate) hub: f64,
}

impl Joint {
    fn read(g: Genes, i: usize) -> Self {
        Self {
            size: g.lin(i, 0.75, 1.25),
            corner: g.lin(i + 1, 0.5, 1.0),
            hub: g.lin(i + 2, 0.2, 0.62),
        }
    }
}

/// A band round an arm: on which part (0 upper, 1 lower), where along it
/// (0 at its start, 1 at its end) and how wide, as a share of its length.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Band {
    pub(crate) part: usize,
    pub(crate) at: f64,
    pub(crate) w: f64,
}

/// The grown shape of both arms (they are mirror images).
#[derive(Clone, Debug)]
pub(crate) struct ArmShape {
    /// The widths of the upper part at the shoulder, its middle and the
    /// elbow, then of the lower part at the elbow, its middle and the
    /// wrist, as multiples of the arm's width.
    pub(crate) widths: [f64; 6],
    pub(crate) shoulder: Joint,
    pub(crate) elbow: Joint,
    /// The wrist's size as a multiple of version 3's.
    pub(crate) wrist: f64,
    pub(crate) bands: Vec<Band>,
    /// How many ribs a hose arm has.
    pub(crate) ribs: u32,
    /// How thick a telescope's sliding part is, as a share of the arm.
    pub(crate) slide: f64,
}

impl ArmShape {
    /// Reads the arm region: bytes 0 to 5 the widths, 6 to 8 the shoulder,
    /// 9 to 11 the elbow, 12 the wrist, 13 how many bands (0 to 2), 14 to 17
    /// the place and width of each, 18 the ribs, 19 the telescope's slide.
    pub(crate) fn read(g: Genes) -> Self {
        let widths = [0, 1, 2, 3, 4, 5].map(|i| 1.0 + 0.3 * g.centred(i));
        let n = usize::from(g.byte(13)) * 3 / 256;
        let bands = (0..n)
            .map(|k| Band {
                part: usize::from(g.flag(14 + 2 * k, 0)),
                at: g.lin(14 + 2 * k, 0.22, 0.78),
                w: g.lin(15 + 2 * k, 0.07, 0.16),
            })
            .collect();
        Self {
            widths,
            shoulder: Joint::read(g, 6),
            elbow: Joint::read(g, 9),
            wrist: g.lin(12, 0.75, 1.35),
            bands,
            ribs: 5 + u32::from(g.byte(18)) * 6 / 256,
            slide: g.lin(19, 0.36, 0.62),
        }
    }
}

/// The grown shape of a hand, whatever its kind: the kind's own drawing
/// gives the numbers, and these move them.
#[derive(Clone, Debug)]
pub(crate) struct HandShape {
    /// How much longer and how much wider the fingers reach.
    pub(crate) len: f64,
    pub(crate) spread: f64,
    /// The fingers' width, as a multiple of the kind's.
    pub(crate) width: f64,
    /// How far each finger's middle joints move out (or in), in hand units.
    pub(crate) bend: f64,
    /// The knob at each finger's tip, as a share of the finger's width (0
    /// for none).
    pub(crate) tip: f64,
    /// The second kind of finger (a pincer's small jaw, a claw's middle
    /// finger, a fork's middle prong): its length and width as multiples.
    pub(crate) inner: [f64; 2],
    /// The palm's width, length and corner.
    pub(crate) palm: [f64; 3],
    /// Whether a claw has a fourth finger, or a fork a third prong.
    pub(crate) extra: bool,
    /// A ball hand's size and how far it stands from the wrist.
    pub(crate) ball: [f64; 2],
    /// A magnet's width, its legs' length and thickness, and its tips.
    pub(crate) magnet: [f64; 4],
    /// A sucker's stem, its cup's width and its depth.
    pub(crate) sucker: [f64; 3],
    /// Each finger's own length, bend (in hand units), width and tip, as
    /// multiples of the hand's, in the order the kind lists its fingers.
    pub(crate) own: [[f64; 4]; 4],
}

impl HandShape {
    /// Reads the hand region: bytes 0 to 4 the length, spread, width, bend
    /// and tip of the fingers, 5 and 6 the inner finger, 7 to 9 the palm,
    /// 10 the extra finger (160 and over), 11 and 12 a ball, 13 to 16 a
    /// magnet, 17 to 19 a sucker, and from 20 four bytes for each finger.
    pub(crate) fn read(g: Genes) -> Self {
        Self {
            len: g.lin(0, 0.8, 1.28),
            spread: g.lin(1, 0.78, 1.25),
            width: g.lin(2, 0.75, 1.35),
            bend: 3.2 * g.centred(3),
            tip: max(0.0, g.lin(4, -0.5, 1.0)),
            inner: [g.lin(5, 0.8, 1.25), g.lin(6, 0.75, 1.3)],
            palm: [g.lin(7, 0.8, 1.3), g.lin(8, 0.8, 1.35), g.unit(9)],
            extra: g.byte(10) >= 160,
            ball: [g.lin(11, 0.8, 1.22), g.lin(12, 0.85, 1.25)],
            magnet: [
                g.lin(13, 0.8, 1.25),
                g.lin(14, 0.8, 1.3),
                g.lin(15, 0.8, 1.25),
                g.lin(16, 0.6, 1.6),
            ],
            sucker: [
                g.lin(17, 0.6, 1.6),
                g.lin(18, 0.8, 1.25),
                g.lin(19, 0.75, 1.3),
            ],
            own: [0, 1, 2, 3].map(|i| {
                let at = 20 + 4 * i;
                [
                    g.lin(at, 0.88, 1.14),
                    1.4 * g.centred(at + 1),
                    g.lin(at + 2, 0.85, 1.18),
                    g.lin(at + 3, 0.6, 1.4),
                ]
            }),
        }
    }
}

/// Both limbs' grown shapes.
#[derive(Clone, Debug)]
pub(crate) struct Limbs {
    pub(crate) arm: ArmShape,
    pub(crate) hand: HandShape,
}

/// Draws a tapering part with round ends: a fill with an outline as wide as
/// a rod's. Too thin to show its outline, it is one dark stroke, as a thin
/// rod is.
pub(crate) fn taper(out: &mut Out, ctx: &Ctx, t: &Taper, mat: &Material) {
    let Taper { a, b, w } = *t;
    let most = max(max(w[0], w[1]), w[2]);
    if most * ctx.px < 1.7 {
        rod(
            out,
            ctx,
            &line_path(&[a, b], false),
            (w[0] + w[2]) / 2.0,
            mat,
            false,
        );
        return;
    }
    let u = unit_of(a, b);
    let n = [-u[1], u[0]];
    let m = mix(a, b, 0.5);
    let ring = ctx.line_w * 0.4;
    let h = w.map(|v| v / 2.0 + ring);
    let at = |p: P2, s: f64, k: f64| [p[0] + n[0] * s * k, p[1] + n[1] * s * k];
    let ahead = |p: P2, k: f64| [p[0] + u[0] * k, p[1] + u[1] * k];
    let mut d = Path::new();
    d.move_to(at(a, 1.0, h[0]));
    d.line_to(at(m, 1.0, h[1]));
    d.line_to(at(b, 1.0, h[2]));
    let tip = ahead(b, h[2]);
    d.cubic_to(
        ahead(at(b, 1.0, h[2]), h[2] * KAPPA),
        at(tip, 1.0, h[2] * KAPPA),
        tip,
    );
    d.cubic_to(
        at(tip, -1.0, h[2] * KAPPA),
        ahead(at(b, -1.0, h[2]), h[2] * KAPPA),
        at(b, -1.0, h[2]),
    );
    d.line_to(at(m, -1.0, h[1]));
    d.line_to(at(a, -1.0, h[0]));
    let back = ahead(a, -h[0]);
    d.cubic_to(
        ahead(at(a, -1.0, h[0]), -h[0] * KAPPA),
        at(back, -1.0, h[0] * KAPPA),
        back,
    );
    d.cubic_to(
        at(back, 1.0, h[0] * KAPPA),
        ahead(at(a, 1.0, h[0]), -h[0] * KAPPA),
        at(a, 1.0, h[0]),
    );
    d.close();
    out.put(
        El::path(&d)
            .fill(mat.base)
            .stroke(mat.line, ring * 2.0)
            .round_join(),
    );
    let thin = min(min(w[0], w[1]), w[2]);
    if ctx.fine && thin >= 6.0 {
        out.put(
            El::path(&line_path(&[a, b], false))
                .stroke(mat.lite, thin * 0.24)
                .round()
                .opacity(0.75),
        );
    }
}

/// A bolt head at a joint, placed: its middle, half its width, how far its
/// corners are cut and the radius of its hub.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BoltHead {
    pub(crate) centre: P2,
    pub(crate) r: f64,
    corner: f64,
    pub(crate) hub: f64,
}

impl BoltHead {
    pub(crate) fn new(centre: P2, r: f64, j: &Joint) -> Self {
        Self {
            centre,
            r,
            corner: r * j.corner,
            hub: r * j.hub,
        }
    }

    /// The corners of its outline.
    pub(crate) fn pts(&self) -> Vec<Cp> {
        let ([x, y], r) = (self.centre, self.r);
        rrect(x - r, y - r, x + r, y + r, self.corner)
    }
}

/// Draws a bolt head, with a dark hub at sizes that show one.
pub(crate) fn bolt(out: &mut Out, ctx: &Ctx, b: &BoltHead, mat: &Material) {
    if b.r * ctx.px < 0.9 {
        disc(out, ctx, b.centre, b.r, mat, DiscOpts::default());
        return;
    }
    plate(out, ctx, &b.pts(), mat);
    if ctx.fine && b.r >= 3.5 {
        out.put(El::circle(b.centre, b.hub).fill(mat.dark));
    }
}

/// A band round one part of an arm: a short rod across it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArmBand {
    /// Which part it is on: 0 the upper, 1 the lower.
    pub(crate) part: usize,
    /// Its ends along the arm, and its width across it.
    pub(crate) line: [P2; 2],
    pub(crate) w: f64,
}

/// The bands of `list` on part `part`, which runs from `a` to `b` and is
/// `w` wide at its middle.
fn bands(t: &Taper, list: &[Band], part: usize) -> Vec<ArmBand> {
    let u = unit_of(t.a, t.b);
    let len = crate::kit::hyp(t.b[0] - t.a[0], t.b[1] - t.a[1]);
    list.iter()
        .filter(|band| band.part == part)
        .map(|band| {
            let c = mix(t.a, t.b, band.at);
            let half = max(1.6, band.w * len / 2.0);
            ArmBand {
                part,
                line: [place(c, u, 0.0, -half), place(c, u, 0.0, half)],
                w: t.w[1] * 1.12,
            }
        })
        .collect()
}

/// A hose arm: its ends and the point it bends towards, its width and how
/// many ribs divide it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HoseArm {
    pub(crate) from: P2,
    pub(crate) bend: P2,
    pub(crate) to: P2,
    pub(crate) w: f64,
    pub(crate) ribs: u32,
}

/// One grown arm, placed: everything it is made of but its hand.
#[derive(Clone, Debug)]
pub(crate) struct ArmParts {
    /// The part from the shoulder to the elbow (to the wrist, on a stub),
    /// and the part from the elbow to the wrist. A hose has neither.
    pub(crate) upper: Option<Taper>,
    pub(crate) lower: Option<Taper>,
    pub(crate) hose: Option<HoseArm>,
    pub(crate) bands: Vec<ArmBand>,
    pub(crate) elbow: Option<BoltHead>,
    /// The ball at the wrist: its middle and radius.
    pub(crate) wrist: Option<(P2, f64)>,
    pub(crate) shoulder: BoltHead,
}

/// Works out the arm `a` grown as `s` says, with its joints at `q`.
pub(crate) fn arm_parts(a: &Arms, s: &ArmShape, q: &ArmPose) -> ArmParts {
    let w = a.w;
    let wd = s.widths.map(|k| k * w);
    let elbow = |base: f64| Some(BoltHead::new(q.e, base * s.elbow.size * a.joint, &s.elbow));
    let part = |a: P2, b: P2, w: [f64; 3]| Some(Taper { a, b, w });
    let mut out = ArmParts {
        upper: part(q.s, q.e, [wd[0], wd[1], wd[2]]),
        lower: None,
        hose: None,
        bands: Vec::new(),
        elbow: None,
        wrist: (a.style != "hose").then(|| (q.t, max(3.0, w * 0.36) * s.wrist)),
        shoulder: BoltHead::new(
            q.s,
            (w * 0.5 + 2.6) * a.joint * s.shoulder.size,
            &s.shoulder,
        ),
    };
    match a.style {
        "rod" => {
            out.lower = part(q.e, q.t, [wd[3], wd[4], wd[5]]);
            out.elbow = elbow(w * 0.95);
        }
        "shell" => {
            out.lower = part(q.e, q.t, [wd[3] * 0.9, wd[4] * 0.9, wd[5] * 0.9]);
            out.elbow = elbow(w * 0.46);
        }
        "hose" => {
            out.upper = None;
            out.hose = Some(HoseArm {
                from: q.s,
                bend: [
                    2.0 * q.e[0] - (q.s[0] + q.t[0]) / 2.0,
                    2.0 * q.e[1] - (q.s[1] + q.t[1]) / 2.0,
                ],
                to: q.t,
                w: w * (s.widths[0] + s.widths[5]) / 2.0,
                ribs: s.ribs,
            });
        }
        "telescope" => {
            let thin = w * s.slide;
            out.lower = part(q.e, q.t, [thin, thin, thin * 0.9]);
            // The collar the sliding part comes out of.
            out.elbow = elbow(w * 0.5);
        }
        _ => out.upper = part(q.s, q.t, [wd[0], wd[1], wd[5]]),
    }
    if let Some(t) = &out.upper {
        out.bands.extend(bands(t, &s.bands, 0));
    }
    // A telescope's sliding part is bare.
    if let Some(t) = out.lower.as_ref().filter(|_| a.style != "telescope") {
        out.bands.extend(bands(t, &s.bands, 1));
    }
    out
}

/// One arm of a grown robot in one mood, with its hand.
pub(crate) fn arm_draw(
    out: &mut Out,
    ctx: &Ctx,
    c: &Robot,
    side: f64,
    md: &MoodSpec,
    pose: &Pose,
    g: &Limbs,
) {
    let a = &c.arms;
    let p = &c.p;
    let q = pose.arm(side);
    let mat = &a.mat;
    let parts = arm_parts(a, &g.arm, q);
    let draw_bands = |out: &mut Out, part: usize| {
        if ctx.fine {
            for b in parts.bands.iter().filter(|b| b.part == part) {
                rod(out, ctx, &line_path(&b.line, false), b.w, &p.metal, false);
            }
        }
    };
    let upper = |out: &mut Out| {
        if let Some(t) = &parts.upper {
            taper(out, ctx, t, mat);
        }
    };
    let lower = |out: &mut Out| {
        if let Some(t) = &parts.lower {
            let mat = if a.style == "telescope" {
                &p.metal
            } else {
                mat
            };
            taper(out, ctx, t, mat);
        }
    };
    // The upper part covers the lower one where it is the wider: a shell
    // over its forearm, a sleeve over what slides in it.
    if matches!(a.style, "shell" | "telescope") {
        lower(out);
        draw_bands(out, 1);
        upper(out);
        draw_bands(out, 0);
    } else {
        upper(out);
        lower(out);
        draw_bands(out, 0);
        draw_bands(out, 1);
    }
    if let Some(h) = &parts.hose {
        hose(out, ctx, h.from, h.bend, h.to, h.w, mat, h.ribs);
    }
    if let Some(b) = &parts.elbow {
        bolt(out, ctx, b, &p.metal);
    }
    let kind = if side < 0.0 { a.hand_l } else { a.hand };
    hand(
        out,
        ctx,
        c,
        &hand_parts(kind, q.t, q.u, a.hs, md.grip, &g.hand),
    );
    if let Some((at, r)) = parts.wrist {
        disc(out, ctx, at, r, &p.metal, NO_DOT);
    }
    bolt(out, ctx, &parts.shoulder, &p.metal);
}

/// One finger: its points from root to tip in the hand's frame (across,
/// along, in hand units) and its width as a multiple of the hand's rod.
struct Finger {
    pts: Vec<P2>,
    w: f64,
    /// The knob at its tip, as a share of its width (0 for none).
    tip: f64,
    /// Whether it closes when the hand grips.
    closes: bool,
}

/// A grown gripping hand's fingers, from the kind's own drawing, `grip`
/// running from 0 (open) to 1 (shut).
fn fingers(kind: &str, grip: f64, h: &HandShape) -> Vec<Finger> {
    let open = 1.0 - grip;
    let mut list = match kind {
        "pincer" => vec![
            Finger {
                pts: vec![
                    [-3.0, 3.0],
                    [-10.0, 9.0],
                    [-8.5, 18.0],
                    [-(2.0 + 4.5 * open), 22.5],
                ],
                w: 1.45,
                tip: 0.0,
                closes: false,
            },
            Finger {
                pts: vec![
                    [3.0, 3.0],
                    [8.0, 8.5],
                    [6.5, 15.0],
                    [2.0 + 3.0 * open, 19.0],
                ],
                w: 1.1,
                tip: 0.0,
                closes: false,
            },
        ],
        "claw" => {
            let mut v = vec![
                Finger {
                    pts: vec![[-2.5, 2.5], [-8.5, 9.0], [-7.5 + 3.5 * grip, 17.5]],
                    w: 1.0,
                    tip: 0.0,
                    closes: false,
                },
                Finger {
                    pts: vec![[2.5, 2.5], [8.5, 9.0], [7.5 - 3.5 * grip, 17.5]],
                    w: 1.0,
                    tip: 0.0,
                    closes: false,
                },
            ];
            if h.extra {
                for sd in [-1.0, 1.0] {
                    v.push(Finger {
                        pts: vec![[sd * 1.2, 3.0], [sd * 2.6, 11.0], [sd * (2.4 - grip), 19.0]],
                        w: 0.85,
                        tip: 0.0,
                        closes: false,
                    });
                }
            } else {
                v.push(Finger {
                    pts: vec![[0.0, 3.0], [0.0, 19.0]],
                    w: 1.0,
                    tip: 0.0,
                    closes: false,
                });
            }
            v
        }
        "fork" => {
            let mut v = vec![Finger {
                pts: vec![[-6.0, 17.5], [-6.0, 5.5], [6.0, 5.5], [6.0, 17.5]],
                w: 1.0,
                tip: 0.0,
                closes: false,
            }];
            if h.extra {
                v.push(Finger {
                    pts: vec![[0.0, 5.5], [0.0, 17.5]],
                    w: 0.9,
                    tip: 0.0,
                    closes: false,
                });
            }
            v
        }
        _ => {
            let g = lerp(6.5, 2.4, grip);
            vec![
                Finger {
                    pts: vec![[-3.5, 4.0], [-9.0, 9.0], [-9.0, 14.5], [-g, 18.5]],
                    w: 1.0,
                    tip: 0.0,
                    closes: false,
                },
                Finger {
                    pts: vec![[3.5, 4.0], [9.0, 9.0], [9.0, 14.5], [g, 18.5]],
                    w: 1.0,
                    tip: 0.0,
                    closes: false,
                },
            ]
        }
    };
    // The second kind of finger is the pincer's small jaw, the claw's
    // middle ones and the fork's middle prong.
    let inner_from = match kind {
        "pincer" => 1,
        "claw" => 2,
        "fork" => 1,
        _ => usize::MAX,
    };
    for (i, f) in list.iter_mut().enumerate() {
        let inner = i >= inner_from;
        let own = h.own[min(i as f64, 3.0) as usize];
        let len = h.len * own[0] * if inner { h.inner[0] } else { 1.0 };
        let bend = h.bend + own[1];
        let n = f.pts.len();
        let fork = kind == "fork" && i == 0;
        for (k, q) in f.pts.iter_mut().enumerate() {
            // A fork's crossbar stays where it is; its prongs grow out of it.
            let root = if fork { 5.5 } else { f64::min(q[1], 3.0) };
            q[0] *= h.spread;
            q[1] = root + (q[1] - root) * len;
            let middle = if fork { false } else { k > 0 && k + 1 < n };
            if middle && q[0] != 0.0 {
                q[0] += q[0].signum() * bend;
            }
        }
        f.w *= h.width * own[2] * if inner { h.inner[1] } else { 1.0 };
        f.tip = h.tip * own[3];
        // Only a finger beside the middle has anywhere to close to, and a
        // fork is one bent rod.
        f.closes = kind != "fork" && f.pts[0][0] != 0.0;
    }
    list
}

/// One finger, placed: its line, its width, the knob at its tip (its middle
/// and radius) and whether it closes when the hand grips.
#[derive(Clone, Debug)]
pub(crate) struct FingerParts {
    pub(crate) line: Vec<P2>,
    pub(crate) w: f64,
    pub(crate) knob: Option<(P2, f64)>,
    pub(crate) closes: bool,
}

/// A magnet hand, placed: the line of its horseshoe and its width, and the
/// two bare tips.
#[derive(Clone, Debug)]
pub(crate) struct MagnetParts {
    pub(crate) line: Vec<P2>,
    pub(crate) w: f64,
    pub(crate) tips: [[P2; 2]; 2],
}

/// One grown hand, placed: what its kind is made of, and nothing of what it
/// is not.
#[derive(Clone, Debug, Default)]
pub(crate) struct HandParts {
    /// The body of a mitt, and the seam round its cuff.
    pub(crate) mitt: Option<Vec<Cp>>,
    pub(crate) cuff: Option<[P2; 2]>,
    pub(crate) ball: Option<(P2, f64)>,
    pub(crate) magnet: Option<MagnetParts>,
    /// The rod a fork or a sucker stands on, and its width.
    pub(crate) handle: Option<([P2; 2], f64)>,
    pub(crate) cup: Option<Vec<Cp>>,
    pub(crate) fingers: Vec<FingerParts>,
    /// The plate a clamp's fingers come out of.
    pub(crate) palm: Option<Vec<Cp>>,
}

/// Works out the hand of `kind` at the wrist `t`, pointing along `u`, `hs`
/// its size and `grip` how far it is shut.
pub(crate) fn hand_parts(kind: &str, t: P2, u: P2, hs: f64, grip: f64, h: &HandShape) -> HandParts {
    let p = |across: f64, along: f64| place(t, u, across * hs, along * hs);
    let w = max(2.6, 3.3 * hs);
    let mut out = HandParts::default();
    match kind {
        "mitt" => {
            let [pw, pl, pc] = h.palm;
            out.mitt = Some(vec![
                cpp(p(-7.0 * pw, 1.5), 2.0),
                cpp(p(-8.5 * pw, 12.5 * pl), lerp(3.0, 7.0, pc)),
                cpp(p(-4.0 * pw, 18.0 * pl), lerp(2.5, 5.5, pc)),
                cpp(p(4.0 * pw, 18.0 * pl), lerp(2.5, 5.5, pc)),
                cpp(p(8.5 * pw, 12.5 * pl), lerp(3.0, 7.0, pc)),
                cpp(p(7.0 * pw, 1.5), 2.0),
            ]);
            out.cuff = Some([p(-7.0 * pw, 5.5 * pl), p(7.0 * pw, 5.5 * pl)]);
        }
        "ball" => out.ball = Some((p(0.0, 8.5 * h.ball[1]), 8.2 * hs * h.ball[0])),
        "magnet" => {
            let [mw, ml, mt, tips] = h.magnet;
            let x = 6.5 * mw;
            let foot = 7.0 + 9.5 * ml;
            let band = min(2.5 * tips, foot - 8.0);
            out.magnet = Some(MagnetParts {
                line: vec![
                    p(-x, foot),
                    p(-x, 7.0),
                    p(-x + 2.5, 3.5),
                    p(x - 2.5, 3.5),
                    p(x, 7.0),
                    p(x, foot),
                ],
                w: w * 1.5 * mt,
                tips: [
                    [p(-x, foot - band), p(-x, foot)],
                    [p(x, foot - band), p(x, foot)],
                ],
            });
        }
        "sucker" => {
            let [stem, cw, cd] = h.sucker;
            let top = 4.0 * stem;
            out.handle = Some(([p(0.0, 0.0), p(0.0, top + 1.0)], w * 1.1));
            out.cup = Some(vec![
                cpp(p(-3.5, top), 1.5),
                cpp(p(-10.5 * cw, top + 10.5 * cd), 2.5),
                cpp(p(10.5 * cw, top + 10.5 * cd), 2.5),
                cpp(p(3.5, top), 1.5),
            ]);
        }
        _ => {
            if kind == "fork" {
                out.handle = Some(([p(0.0, 0.0), p(0.0, 5.5)], w * 1.1 * h.width));
            }
            out.fingers = fingers(kind, grip, h)
                .iter()
                .map(|f| {
                    let line: Vec<P2> = f.pts.iter().map(|q| p(q[0], q[1])).collect();
                    let r = w * f.w * (0.5 + 0.45 * min(f.tip, 1.2));
                    FingerParts {
                        knob: line.last().filter(|_| f.tip > 0.05).map(|end| (*end, r)),
                        w: w * f.w,
                        closes: f.closes,
                        line,
                    }
                })
                .collect();
            if kind == "clamp" {
                let [pw, pl, pc] = h.palm;
                let (x, y0, y1) = (4.6 * pw, -1.0, 4.6 * pl);
                out.palm = Some(vec![
                    cpp(p(-x, y0), lerp(0.6, 2.6, pc)),
                    cpp(p(-x, y1), lerp(0.6, 2.6, pc)),
                    cpp(p(x, y1), lerp(0.6, 2.6, pc)),
                    cpp(p(x, y0), lerp(0.6, 2.6, pc)),
                ]);
            }
        }
    }
    out
}

/// Draws a grown hand.
fn hand(out: &mut Out, ctx: &Ctx, c: &Robot, h: &HandParts) {
    let pal = &c.p;
    let met = &pal.metal;
    let lp = |pts: &[P2]| line_path(pts, false);
    if let Some(mitt) = &h.mitt {
        let mat = if pal.accent_kind == 3 {
            &pal.rubber
        } else {
            met
        };
        plate(out, ctx, mitt, mat);
    }
    if let Some(cuff) = &h.cuff {
        seam(out, ctx, &lp(cuff), met.line, 1.2, None);
    }
    if let Some((at, r)) = h.ball {
        let opts = DiscOpts {
            keep: true,
            dot: false,
            ..DiscOpts::default()
        };
        disc(out, ctx, at, r, met, opts);
    }
    if let Some(m) = &h.magnet {
        rod(out, ctx, &lp(&m.line), m.w, &MAGNET, false);
        if ctx.fine {
            let mut d = lp(&m.tips[0]);
            d.append(lp(&m.tips[1]));
            out.put(El::path(&d).stroke(MAGNET_TIP.base, m.w).round_cap());
        }
    }
    if let Some((line, w)) = &h.handle {
        rod(out, ctx, &lp(line), *w, met, true);
    }
    if let Some(cup) = &h.cup {
        plate(out, ctx, cup, &pal.rubber);
    }
    for f in &h.fingers {
        rod(out, ctx, &lp(&f.line), f.w, met, true);
        if let Some((at, r)) = f.knob {
            disc(out, ctx, at, r, met, NO_DOT);
        }
    }
    if let Some(palm) = &h.palm {
        plate(out, ctx, palm, met);
    }
}
