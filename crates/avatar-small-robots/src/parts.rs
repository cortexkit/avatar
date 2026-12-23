//! What is plugged into the head: antennae and what else stands on top,
//! lens pods on stalks, pieces bolted to its sides, and a cable or a pipe
//! behind.

use crate::draw::{
    bone, disc, hose, lamp, plate, plate_k, rays, rod, seam, Ctx, El, Out, NO_DOT, RAYS,
};
use crate::face::Eye;
use crate::face_draw::lens_eye;
use crate::geom::{apply_m, cp, cpp, disc_pts, line_path, place, rrect, unit_of, up_dir, Cp, Path};
use crate::grow::fittings::{BackShape, SideShape, TopShape};
use crate::grow::genes;
use crate::grow::limbs::taper;
use crate::grow::shapes::Taper;
use crate::kit::{blend, clamp, hex, hyp, max, min, Reader, DEG, P2};
use crate::mood::MoodSpec;
use crate::robot::{Frame, Layer, Part, PartKind, Pose, Robot, Trim};
use avatar_svg::wild::math::atan2;

const TOP: usize = 1064;
const SIDE: usize = 1070;
const BACK: usize = 1112;

/// What stands on top of the head, in the order its gene picks them.
pub const TOP_NAMES: [&str; 11] = [
    "none", "rod", "twin", "zigzag", "coil", "loop", "dish", "bulb", "beacon", "triple", "ears",
];
const TOP_WEIGHTS: [u32; 11] = [8, 10, 9, 5, 5, 4, 5, 6, 3, 4, 5];
/// Tips on masts that do not end in a built-in fitting, in gene order.
pub const TIP_NAMES: [&str; 4] = ["ball", "fork", "arrow", "bare"];

/// What is bolted to the sides of the head.
pub const SIDE_NAMES: [&str; 7] = ["none", "bolts", "rods", "cones", "vents", "knobs", "fins"];
const SIDE_WEIGHTS: [u32; 7] = [10, 7, 4, 4, 3, 2, 2];

/// What trails behind.
pub const BACK_NAMES: [&str; 3] = ["none", "cable", "pipe"];
/// The most a cable leaves the base of the lowest module by.
const CABLE_RISE: f64 = 10.0;

/// One mast: where it stands on the head, how it leans and how long it is,
/// which side it belongs to (0 for the middle), what it is, and whether
/// its upper half is bent and which way.
#[derive(Clone, Debug)]
pub(crate) struct Mast {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) lean: f64,
    pub(crate) len: f64,
    pub(crate) side: f64,
    pub(crate) kind: &'static str,
    pub(crate) kink: f64,
    /// A grown mast's bends (its lower and upper half's, in degrees) and
    /// its thickness at the root and the tip; version 3's are 0 and 3.2.
    pub(crate) bend: [f64; 2],
    pub(crate) w: [f64; 2],
}

/// Where a mast stands and points in one mood.
pub(crate) struct MastGeom {
    pub(crate) b: P2,
    pub(crate) cp: P2,
    pub(crate) t: P2,
    pub(crate) u1: P2,
    pub(crate) u2: P2,
    pub(crate) len: f64,
    pub(crate) straight: bool,
    pub(crate) kinked: bool,
}

/// A mast is two halves: perked, both stand straighter and it is a little
/// longer; drooping, the lower half leans and the upper half falls over. A
/// stiff thing on a stem only leans.
pub(crate) fn mast_geom(c: &Robot, m: &Mast, md: &MoodSpec) -> MastGeom {
    let a = md.ant;
    let s = if m.side != 0.0 { m.side } else { c.ant_side };
    let k = m.kind;
    let stiff = matches!(k, "loop" | "dish" | "bulb" | "beacon");
    let mut t1 = m.lean;
    let mut t2 = m.lean;
    let mut len = m.len;
    if a > 0.0 {
        t1 = m.lean * (1.0 - 0.6 * a);
        t2 = t1;
        len *= 1.0 + 0.07 * a;
    } else if a < 0.0 && stiff {
        t1 = m.lean + s * 30.0 * -a;
        t2 = t1;
    } else if a < 0.0 && (k == "zigzag" || k == "coil") {
        t1 = m.lean + s * 64.0 * -a;
        t2 = t1;
    } else if a < 0.0 && k == "stalk" {
        t1 = m.lean + s * 12.0 * -a;
        t2 = m.lean + s * 48.0 * -a;
    } else if a < 0.0 {
        t1 = m.lean + s * 22.0 * -a;
        t2 = m.lean + s * 118.0 * -a;
    }
    t1 += md.ant_tilt + m.bend[0];
    t2 += md.ant_tilt + m.kink * 42.0 + m.bend[1];
    let b = [m.x, m.y];
    let u1 = up_dir(t1);
    let u2 = up_dir(t2);
    let cp = [b[0] + u1[0] * len * 0.5, b[1] + u1[1] * len * 0.5];
    let t = [cp[0] + u2[0] * len * 0.5, cp[1] + u2[1] * len * 0.5];
    MastGeom {
        b,
        cp,
        t,
        u1,
        u2,
        len,
        straight: t1 == t2,
        kinked: m.kink != 0.0,
    }
}

/// A tip's own proportions in version 4 (a ball's size, a fork's spread and
/// length, an arrow's width and length), all 1 before it.
fn tip_scale(c: &Robot) -> [f64; 5] {
    c.top_shape.as_ref().map_or([1.0; 5], |s| s.tip)
}

/// How thick the prongs of a fork tip are.
pub(crate) const FORK_W: f64 = 2.4;

/// Where the two prongs of a fork tip at `t`, pointing along `u`, end.
pub(crate) fn fork_ends(c: &Robot, t: P2, u: P2) -> [P2; 2] {
    let k = tip_scale(c);
    [-4.6, 4.6].map(|across| place(t, u, across * k[1], 7.5 * k[2]))
}

/// The three corners of an arrow tip at `t`, pointing along `u`.
pub(crate) fn arrow_pts(c: &Robot, t: P2, u: P2) -> [P2; 3] {
    let k = tip_scale(c);
    [
        place(t, u, -5.0 * k[3], -1.5),
        place(t, u, 0.0, 8.5 * k[4]),
        place(t, u, 5.0 * k[3], -1.5),
    ]
}

/// The two halves of a grown mast, each tapering from the root's thickness
/// towards the tip's.
pub(crate) fn mast_halves(m: &Mast, g: &MastGeom) -> [Taper; 2] {
    let mid = (m.w[0] + m.w[1]) / 2.0;
    [
        Taper {
            a: g.b,
            b: g.cp,
            w: [m.w[0], (m.w[0] + mid) / 2.0, mid],
        },
        Taper {
            a: g.cp,
            b: g.t,
            w: [mid, (mid + m.w[1]) / 2.0, m.w[1]],
        },
    ]
}

/// The collar mast `i` of a grown robot stands in, if it has one.
pub(crate) fn mast_collar(c: &Robot, i: usize) -> Option<Vec<Cp>> {
    let shape = c.top_shape.as_ref()?;
    let [w, h] = shape.collars[i.min(2)];
    let m = &c.masts[i];
    (w > 0.0).then(|| rrect(m.x - w, m.y - h, m.x + w, m.y + 2.0, 1.2))
}

/// How thick a mast's stem and a coil's wire are.
pub(crate) const MAST_W: f64 = 3.2;
pub(crate) const COIL_W: f64 = 2.6;

/// How a zigzag or a coil winds: how far it swings to each side, and in how
/// many runs from side to side.
pub(crate) fn winding(c: &Robot, coil: bool) -> (f64, u32) {
    let (more, k) = c
        .top_shape
        .as_ref()
        .map_or((0, 1.0), |s| ((s.coil[1] * 2.4).round() as i32, s.coil[0]));
    if coil {
        (4.2 * k, (9 + 2 * more) as u32)
    } else {
        (5.4 * k, (4 + more) as u32)
    }
}

/// The points of a zigzag or coil mast.
pub(crate) fn wound_pts(c: &Robot, coil: bool, g: &MastGeom) -> Vec<P2> {
    let (swing, n) = winding(c, coil);
    let mut pts = vec![g.b];
    for i in 1..n {
        let across = if i % 2 == 1 { swing } else { -swing };
        pts.push(place(
            g.b,
            g.u1,
            across,
            g.len * f64::from(i) / f64::from(n),
        ));
    }
    pts.push(place(g.b, g.u1, 0.0, g.len));
    pts
}

/// What stands on a mast that carries a fitting rather than a tip, placed.
#[derive(Clone, Debug)]
pub(crate) enum Stand {
    /// A ring on a stem: where the stem ends, and the ring's middle and
    /// radius.
    Loop { end: P2, ring: (P2, f64) },
    /// A bowl on a stem: where the stem ends, the way the bowl looks, its
    /// radius, the point the back of its curve bends towards, and where the
    /// lamp in front of it is.
    Dish {
        end: P2,
        face: P2,
        r: f64,
        back: P2,
        lamp: P2,
    },
    /// A bulb in a socket: the socket's corners, and the bulb's middle and
    /// radius.
    Bulb { socket: [P2; 4], glass: (P2, f64) },
    /// A low dome on a base plate: the ends of the dome's edge and the
    /// points it bends towards, and the plate's corners.
    Beacon { dome: [P2; 4], plate: [P2; 4] },
}

/// How large the lamp in a dish is.
pub(crate) const DISH_LAMP: f64 = 2.6;

/// Works out what mast `m` carries, or `None` for a mast that is a rod, a
/// zigzag or a coil. A grown fitting takes its own proportions.
pub(crate) fn stand(c: &Robot, m: &Mast, g: &MastGeom, md: &MoodSpec) -> Option<Stand> {
    let u = g.u1;
    let st = c.top_shape.as_ref().map_or([1.0; 6], |s| s.stem);
    Some(match m.kind {
        "loop" => {
            let e = place(g.b, u, 0.0, g.len * 0.46);
            let r = g.len * 0.27 * st[5];
            Stand::Loop {
                end: e,
                ring: (place(e, u, 0.0, r), r),
            }
        }
        "dish" => {
            // The bowl looks up and to one side; perked it looks straight up,
            // drooping it tips over.
            let e = place(g.b, u, 0.0, g.len * 0.5);
            let r = g.len * 0.36 * st[0];
            let face = up_dir(
                m.lean + c.ant_side * (34.0 * (1.0 - max(0.0, md.ant)) + 44.0 * max(0.0, -md.ant)),
            );
            Stand::Dish {
                end: e,
                face,
                r,
                back: place(e, face, 0.0, -r * 1.15 * st[1]),
                lamp: place(e, face, 0.0, r * 0.75),
            }
        }
        "bulb" => {
            let r = clamp(g.len * 0.3, 7.5, 11.0) * st[2];
            Stand::Bulb {
                socket: [
                    place(g.b, u, -4.6, -1.0),
                    place(g.b, u, -4.6, 6.5),
                    place(g.b, u, 4.6, 6.5),
                    place(g.b, u, 4.6, -1.0),
                ],
                glass: (place(g.b, u, 0.0, 5.0 + r * 0.9), r),
            }
        }
        "beacon" => {
            let (bw, bh) = (8.5 * st[3], 16.0 * st[4]);
            Stand::Beacon {
                dome: [
                    place(g.b, u, -bw, 3.5),
                    place(g.b, u, -bw, bh),
                    place(g.b, u, bw, bh),
                    place(g.b, u, bw, 3.5),
                ],
                plate: [
                    place(g.b, u, -bw - 2.0, -1.0),
                    place(g.b, u, -bw - 2.0, 4.0),
                    place(g.b, u, bw + 2.0, 4.0),
                    place(g.b, u, bw + 2.0, -1.0),
                ],
            }
        }
        _ => return None,
    })
}

fn tip(out: &mut Out, ctx: &Ctx, c: &Robot, t: P2, u: P2, md: &MoodSpec) {
    let p = &c.p;
    let col = p.status(md.status);
    match c.tip {
        "ball" => {
            lamp(out, ctx, t, c.tip_r, col, &p.metal);
            if md.rays {
                rays(out, ctx, t, c.tip_r, col, &RAYS);
            }
        }
        "fork" => {
            for end in fork_ends(c, t, u) {
                bone(out, ctx, t, end, FORK_W, &p.metal);
            }
        }
        "arrow" => out.put(
            El::path(&line_path(&arrow_pts(c, t, u), true))
                .fill(col)
                .stroke(p.metal.line, min(ctx.line_w * 0.7, 2.6))
                .round_join(),
        ),
        _ => {}
    }
}

pub(crate) fn mast_draw(out: &mut Out, ctx: &Ctx, c: &Robot, m: &Mast, md: &MoodSpec) {
    let p = &c.p;
    let g = mast_geom(c, m, md);
    let k = m.kind;
    let met = &p.metal;
    let w = MAST_W;
    let col = p.status(md.status);
    // A grown mast may stand in a collar of its own.
    let i = c.masts.iter().position(|q| q.x == m.x && q.kind == m.kind);
    if let Some(collar) = i.and_then(|i| mast_collar(c, i)) {
        plate(out, ctx, &collar, met);
    }
    if k == "rod" && c.top_shape.is_some() {
        // A grown mast: two straight halves, jointed where they meet.
        for half in mast_halves(m, &g) {
            taper(out, ctx, &half, met);
        }
        tip(out, ctx, c, g.t, g.u2, md);
        return;
    }
    if k == "rod" {
        if g.kinked {
            rod(out, ctx, &line_path(&[g.b, g.cp, g.t], false), w, met, true);
        } else if g.straight {
            bone(out, ctx, g.b, g.t, w, met);
        } else {
            hose(out, ctx, g.b, g.cp, g.t, w, met, 0);
        }
        tip(out, ctx, c, g.t, g.u2, md);
        return;
    }
    let u = g.u1;
    let closed = |pts: &[P2]| line_path(pts, true);
    match stand(c, m, &g, md) {
        None => {
            let coil = k == "coil";
            let pts = wound_pts(c, coil, &g);
            rod(
                out,
                ctx,
                &line_path(&pts, false),
                if coil { COIL_W } else { w },
                met,
                true,
            );
            tip(out, ctx, c, pts[pts.len() - 1], u, md);
        }
        Some(Stand::Loop {
            end,
            ring: (ctr, r),
        }) => {
            bone(out, ctx, g.b, end, w, met);
            if w * ctx.px < 1.7 {
                out.put(El::circle(ctr, r).stroke(
                    blend(met.line, met.base, 0.3),
                    max(w, ctx.thin) + ctx.line_w * 0.5,
                ));
            } else {
                out.put(El::circle(ctr, r).stroke(met.line, w + 1.6 * ctx.line_w));
                out.put(El::circle(ctr, r).stroke(met.base, w));
            }
        }
        Some(Stand::Dish {
            end: e,
            face,
            r,
            back,
            lamp: f,
        }) => {
            let a = place(e, face, -r, 0.0);
            let b = place(e, face, r, 0.0);
            bone(out, ctx, g.b, e, w, met);
            let mut d = Path::new();
            d.move_to(a);
            d.quad_to(a, back, b);
            d.close();
            out.put(
                El::path(&d)
                    .fill(met.base)
                    .stroke(met.line, ctx.line_w * 0.8)
                    .round_join(),
            );
            bone(out, ctx, place(e, face, 0.0, -r * 0.3), f, 2.0, met);
            lamp(out, ctx, f, DISH_LAMP, col, met);
        }
        Some(Stand::Bulb {
            socket,
            glass: (ctr, r),
        }) => {
            out.put(
                El::path(&closed(&socket))
                    .fill(met.base)
                    .stroke(met.line, ctx.line_w * 0.8)
                    .round_join(),
            );
            out.put(
                El::circle(ctr, r)
                    .class("rb-light")
                    .fill(p.bulb(md.status, md.lit))
                    .stroke(met.line, ctx.line_w * 0.8),
            );
            if ctx.fine {
                out.put(
                    El::path(&line_path(
                        &[
                            place(ctr, u, -r * 0.34, -r * 0.5),
                            place(ctr, u, -r * 0.17, r * 0.12),
                            place(ctr, u, 0.0, -r * 0.3),
                            place(ctr, u, r * 0.17, r * 0.12),
                            place(ctr, u, r * 0.34, -r * 0.5),
                        ],
                        false,
                    ))
                    .stroke(if md.lit { hex(0xffffff) } else { met.dark }, 1.2)
                    .round_join(),
                );
            }
            if md.rays || md.lit {
                rays(out, ctx, ctr, r, col, &RAYS);
            }
        }
        Some(Stand::Beacon {
            dome: [a, c1, c2, b],
            plate,
        }) => {
            let mut d = Path::new();
            d.move_to(a);
            d.cubic_to(c1, c2, b);
            d.close();
            out.put(
                El::path(&d)
                    .class("rb-light")
                    .fill(p.beacon(md.status, md.rays))
                    .stroke(met.line, ctx.line_w * 0.8)
                    .round_join(),
            );
            out.put(
                El::path(&closed(&plate))
                    .fill(met.base)
                    .stroke(met.line, ctx.line_w * 0.8)
                    .round_join(),
            );
            if md.rays {
                rays(out, ctx, place(g.b, u, 0.0, 8.0), 8.0, col, &RAYS);
            }
        }
    }
}

pub(crate) fn mast_pts(c: &Robot, m: &Mast, md: &MoodSpec) -> Vec<P2> {
    let g = mast_geom(c, m, md);
    let u = g.u1;
    let st = c.top_shape.as_ref().map_or([1.0; 6], |s| s.stem);
    let with = |p: P2, r: f64| {
        let mut v = vec![g.b];
        v.extend(disc_pts(p[0], p[1], r));
        v
    };
    match m.kind {
        "loop" => {
            // Version 3's ring centre, written as it was so that its box is
            // exactly the same.
            let at = if st[5] == 1.0 {
                0.73
            } else {
                0.46 + 0.27 * st[5]
            };
            with(place(g.b, u, 0.0, g.len * at), g.len * 0.27 * st[5] + 3.5)
        }
        "dish" => with(
            place(g.b, u, 0.0, g.len * 0.5),
            g.len * 0.44 * max(st[0], st[1]) + 3.0,
        ),
        "bulb" => {
            let r = clamp(g.len * 0.3, 7.5, 11.0) * st[2];
            let extra = if md.rays || md.lit { 9.0 } else { 0.0 };
            with(place(g.b, u, 0.0, 5.0 + r * 0.9), r + 2.5 + extra)
        }
        "beacon" => with(
            place(g.b, u, 0.0, 7.0),
            11.5 * max(st[3], st[4]) + if md.rays { 8.0 } else { 0.0 },
        ),
        "zigzag" | "coil" => {
            let mut v = vec![
                g.b,
                place(g.b, u, 6.0, g.len / 2.0),
                place(g.b, u, -6.0, g.len / 2.0),
            ];
            let e = place(g.b, u, 0.0, g.len);
            v.extend(disc_pts(
                e[0],
                e[1],
                c.tip_r + 2.0 + if md.rays { 9.0 } else { 0.0 },
            ));
            v
        }
        _ => {
            let ball = c.tip == "ball";
            let r =
                (if ball { c.tip_r } else { 7.0 }) + 2.0 + if md.rays && ball { 9.0 } else { 0.0 };
            let mut v = vec![g.b, g.cp];
            v.extend(disc_pts(g.t[0], g.t[1], r));
            v
        }
    }
}

pub(crate) fn plug_top(r: &Reader, c: &mut Robot) {
    let o = TOP;
    let hull = &c.head;
    let w = hull.w;
    let h = hull.h;
    let weights: &[u32] = if c.f.screen.is_some() {
        &[0, 12, 11, 6, 6, 5, 6, 7, 3, 4, 4]
    } else {
        &TOP_WEIGHTS
    };
    let mut kind = TOP_NAMES[r.pick(o, 0, weights, 0)];
    // Eyes on stalks take the top of the head: only one mast fits between them.
    if c.f.stalk.is_some() && matches!(kind, "twin" | "triple" | "ears") {
        kind = "rod";
    }
    // Two masts on a pod with a screen are a television's rabbit ears: it
    // takes one.
    if kind == "twin" && c.f.screen.is_some() && c.body.is_none() {
        kind = "rod";
    }
    c.top = kind;
    c.masts = Vec::new();
    if kind == "none" {
        return;
    }
    let l = max(14.0, h * r.lin(o + 1, 0, 3, 0.2, 0.42)) * c.trim_top;
    // Where there are several masts, no two are quite the same length.
    let several = matches!(kind, "twin" | "triple" | "ears");
    let mut count = 0;
    // The middle of the top: 0, except on a lopsided head.
    let mid = hull.top_mid();
    let mut mast = |x: f64, lean: f64, len: f64, side: f64, k: &'static str| {
        let x = mid + x;
        let own = if several {
            let v = [0.87, 0.96, 1.04, 1.13][r.raw(o + 3, 2 * count, 2) as usize];
            count += 1;
            v
        } else {
            1.0
        };
        Mast {
            x,
            y: hull.top_at(x) + 2.5,
            lean,
            len: len * own,
            side,
            kind: k,
            kink: 0.0,
            bend: [0.0; 2],
            w: [3.2; 2],
        }
    };
    let mut masts = match kind {
        "twin" => {
            let x = w * r.lin(o + 1, 3, 3, 0.3, 0.58);
            let lean = r.lin(o + 1, 6, 2, 6.0, 24.0);
            vec![
                mast(-x, -lean, l, -1.0, "rod"),
                mast(x, lean, l, 1.0, "rod"),
            ]
        }
        "triple" => vec![
            mast(-w * 0.44, -14.0, l * 0.62, -1.0, "rod"),
            mast(0.0, 0.0, l, 0.0, "rod"),
            mast(w * 0.44, 14.0, l * 0.62, 1.0, "rod"),
        ],
        "ears" => {
            let x = w * r.lin(o + 1, 3, 3, 0.7, 0.88);
            let lean = r.lin(o + 1, 6, 2, 36.0, 58.0);
            vec![
                mast(-x, -lean, l * 0.8, -1.0, "rod"),
                mast(x, lean, l * 0.8, 1.0, "rod"),
            ]
        }
        _ => {
            // In the middle, or to one side on a head whose top is flat enough.
            let mut x = 0.0;
            if matches!(kind, "rod" | "zigzag" | "coil") {
                let wh = r.pick(o + 1, 3, &[2, 1, 1], 0);
                if wh != 0
                    && c.f.stalk.is_none()
                    && hull.top_at(mid + w * 0.36) - hull.top_at(mid) < h * 0.1
                {
                    x = (if wh == 1 { -1.0 } else { 1.0 }) * w * 0.36;
                }
            }
            vec![mast(x, 0.0, l, 0.0, kind)]
        }
    };
    if !matches!(kind, "loop" | "dish" | "bulb" | "beacon") {
        c.tip = TIP_NAMES[r.pick(o + 2, 0, &[5, 1, 1, 1], 0)];
        if c.tip == "ball" {
            c.tip_r = r.lin(o + 2, 3, 2, 4.4, 6.6);
        }
        // One antenna may be bent: the left one, the right one, or none.
        let bent = if kind == "zigzag" || kind == "coil" {
            1
        } else {
            r.raw(o + 2, 5, 2)
        };
        if bent == 0 || bent == 3 {
            let n = masts.len();
            let i = if n > 1 {
                if bent == 0 {
                    0
                } else {
                    n - 1
                }
            } else {
                0
            };
            masts[i].kink = if bent == 0 { -1.0 } else { 1.0 };
        }
    }
    if c.tip_r == 0.0 {
        c.tip_r = 5.0;
    }
    if r.grows() {
        // Each mast grows its own length, bends and thickness, and each tip
        // its own size.
        let shape = TopShape::read(r.genes(genes::TOP));
        for (m, g) in masts.iter_mut().zip(&shape.masts) {
            m.len *= g.len;
            m.bend = [m.side * g.bend[0], m.side * g.bend[1]];
            if m.side == 0.0 {
                m.bend = g.bend;
            }
            m.w = g.w;
        }
        c.tip_r *= shape.tip[0];
        c.top_shape = Some(Box::new(shape));
    }
    // A mast in the middle falls to one side when it droops: which one.
    if masts.iter().any(|m| m.side == 0.0) {
        c.ant_side = if r.flag(o + 2, 7) { 1.0 } else { -1.0 };
    }
    for (i, m) in masts.iter().enumerate() {
        let class = if m.side < 0.0 {
            "rb-antenna rb-antenna-l"
        } else if m.side > 0.0 {
            "rb-antenna rb-antenna-r"
        } else {
            "rb-antenna rb-antenna-c"
        };
        c.parts.push(Part {
            kind: PartKind::Mast(i),
            class,
            layer: Layer::Top,
            frame: Frame::Head,
            trim: Some(Trim::Top),
        });
    }
    c.masts = std::mem::take(&mut masts);
}

/// The mast a stalk is, on one side.
fn stalk_mast(c: &Robot, side: f64) -> Mast {
    let st = c.f.stalk.as_ref().expect("a stalk part has a stalk");
    let mid = c.head.top_mid();
    let x = mid + side * st.bx;
    let mut m = Mast {
        x,
        y: c.head.top_at(x) + 2.5,
        lean: side * c.stalk_lean,
        len: st.len * c.trim_top,
        side,
        kind: "stalk",
        kink: 0.0,
        bend: [0.0; 2],
        w: [5.6; 2],
    };
    if c.head.lopsided() {
        // The eyes stay level although the top is not: each stands where it
        // would over the higher of the two feet. A foot that would stand far
        // down the head's side moves in, onto its top.
        let top = min(m.y, c.head.top_at(mid - side * st.bx) + 2.5);
        let u = up_dir(m.lean);
        let eye = [x + u[0] * m.len, top + u[1] * m.len];
        while m.y - top > 0.1 * c.head.h && (m.x - mid).abs() > 3.0 {
            m.x -= side;
            m.y = c.head.top_at(m.x) + 2.5;
        }
        m.len = hyp(eye[0] - m.x, eye[1] - m.y);
        m.lean = atan2(eye[0] - m.x, m.y - eye[1]) / DEG;
    }
    m
}

pub(crate) fn stalk_at(c: &Robot, side: f64, md: &MoodSpec) -> (MastGeom, P2) {
    let st = c.f.stalk.as_ref().expect("a stalk part has a stalk");
    let g = mast_geom(c, &stalk_mast(c, side), md);
    let ctr = place(g.t, g.u2, 0.0, st.r * 0.7);
    (g, ctr)
}

pub(crate) fn pod_eye(c: &Robot, side: f64) -> Eye {
    let st = c.f.stalk.as_ref().expect("a stalk part has a stalk");
    Eye {
        side,
        rx: st.r * st.shape[0],
        ry: st.r * st.shape[1],
        qx: st.r * st.shape[2],
        qy: st.r * st.shape[3],
        pod: true,
        ..Eye::default()
    }
}

/// Lens pods on stalks. Each stalk is a mast that carries an eye, so the
/// eyes rise and sink with the mood.
pub(crate) fn plug_stalks(r: &Reader, c: &mut Robot) {
    c.stalk_lean = r.lin(1048 + 4, 3, 2, 3.0, 15.0);
    for (side, class) in [(-1.0, "rb-stalk rb-stalk-l"), (1.0, "rb-stalk rb-stalk-r")] {
        c.parts.push(Part {
            kind: PartKind::Stalk(side),
            class,
            layer: Layer::Top,
            frame: Frame::Head,
            trim: Some(Trim::Top),
        });
    }
}

pub(crate) fn stalk_draw(out: &mut Out, ctx: &Ctx, c: &Robot, side: f64, md: &MoodSpec) {
    let (g, ctr) = stalk_at(c, side, md);
    if g.straight {
        bone(out, ctx, g.b, g.t, 5.6, &c.p.metal);
    } else {
        hose(out, ctx, g.b, g.cp, g.t, 5.6, &c.p.metal, 0);
    }
    let e = Eye {
        x: ctr[0],
        y: ctr[1],
        ..pod_eye(c, side)
    };
    lens_eye(out, ctx, &c.f, &c.p, &e, &md.eye_for(side), md);
}

pub(crate) fn stalk_pts(c: &Robot, side: f64, md: &MoodSpec) -> Vec<P2> {
    let st = c.f.stalk.as_ref().expect("a stalk part has a stalk");
    let (g, ctr) = stalk_at(c, side, md);
    let mut v = vec![g.b];
    v.extend(disc_pts(ctr[0], ctr[1], st.r * 1.1 + 2.0));
    v
}

/// Pieces bolted to both sides of the head: what they are, how far out the
/// head's edge is on the left and on the right where they are bolted on,
/// how high, and how large.
#[derive(Clone, Debug)]
pub(crate) struct Sides {
    pub(crate) kind: &'static str,
    pub(crate) x: [f64; 2],
    pub(crate) y: f64,
    pub(crate) k: f64,
    pub(crate) reach: f64,
}

impl Sides {
    /// How far out the head's edge is on `side`.
    pub(crate) fn x_on(&self, side: f64) -> f64 {
        self.x[usize::from(side > 0.0)]
    }
}

pub(crate) fn plug_sides(r: &Reader, c: &mut Robot) {
    let o = SIDE;
    let weights: &[u32] = if c.f.screen.is_some() {
        &[0, 11, 7, 7, 0, 3, 4]
    } else {
        &SIDE_WEIGHTS
    };
    let kind = SIDE_NAMES[r.pick(o, 0, weights, 0)];
    c.side = kind;
    if kind == "none" {
        return;
    }
    // Above where a pod's arms are mounted, below where the top rounds in.
    let y = -c.head.h * r.lin(o, 5, 2, 0.5, 0.66);
    // Each piece is bolted to the head's own edge on its side.
    let x = [-c.head.edge_at(y, -1.0), c.head.edge_at(y, 1.0)];
    let k = r.lin(o + 1, 0, 2, 0.85, 1.25);
    if r.grows() {
        c.side_shape = Some(SideShape::read(r.genes(genes::SIDES)));
    }
    if kind == "vents" {
        c.side_vents = Some([x[0], x[1], y, k]);
        return;
    }
    let reach = match kind {
        "bolts" => 10.5,
        "rods" => 19.0,
        "cones" => 14.0,
        "knobs" => 6.5,
        _ => 13.0,
    } * k
        * c.side_shape.as_ref().map_or(1.0, |s| s.len);
    c.sides = Some(Sides {
        kind,
        x,
        y,
        k,
        reach,
    });
    for (side, class) in [(-1.0, "rb-ear rb-ear-l"), (1.0, "rb-ear rb-ear-r")] {
        c.parts.push(Part {
            kind: PartKind::Ear(side),
            class,
            layer: Layer::Side,
            frame: Frame::Head,
            trim: None,
        });
    }
}

pub(crate) fn ear_pts(c: &Robot, side: f64) -> Vec<P2> {
    let s = c.sides.as_ref().expect("an ear part has sides");
    let x = s.x_on(side);
    // A grown fitting's widest stage, and how far its rod rises.
    let tall = c.side_shape.as_ref().map_or(1.0, |g| {
        max(max(g.widths[0], g.widths[1]), g.widths[2]) + g.rise.abs() * 0.5
    });
    vec![
        [side * (x - 3.0), s.y - 11.0 * s.k * tall],
        [side * (x + s.reach + 2.0), s.y + 11.0 * s.k * tall],
    ]
}

pub(crate) fn ear_draw(out: &mut Out, ctx: &Ctx, c: &Robot, side: f64) {
    let s = c.sides.as_ref().expect("an ear part has sides");
    let p = &c.p;
    let (x, y, k) = (s.x_on(side), s.y, s.k);
    let xs = |v: f64| side * v;
    if let Some(g) = &c.side_shape {
        grown_ear(out, ctx, c, &ear_parts(side, s, g));
        return;
    }
    match s.kind {
        "bolts" => {
            plate(
                out,
                ctx,
                &rrect(
                    min(xs(x - 3.0), xs(x + 7.0 * k)),
                    y - 4.2 * k,
                    max(xs(x - 3.0), xs(x + 7.0 * k)),
                    y + 4.2 * k,
                    1.5,
                ),
                &p.metal,
            );
            plate(
                out,
                ctx,
                &rrect(
                    min(xs(x + 6.0 * k), xs(x + 10.5 * k)),
                    y - 6.6 * k,
                    max(xs(x + 6.0 * k), xs(x + 10.5 * k)),
                    y + 6.6 * k,
                    1.8,
                ),
                &p.metal,
            );
        }
        "rods" => {
            bone(
                out,
                ctx,
                [xs(x - 2.0), y],
                [xs(x + 15.0 * k), y - 5.0 * k],
                3.0,
                &p.metal,
            );
            disc(
                out,
                ctx,
                [xs(x + 15.0 * k), y - 5.0 * k],
                4.2 * k,
                &p.accent,
                NO_DOT,
            );
        }
        "cones" => {
            plate(
                out,
                ctx,
                &[
                    cp(xs(x - 2.0), y + 4.0 * k, 1.0),
                    cp(xs(x - 2.0), y - 4.0 * k, 1.0),
                    cp(xs(x + 13.0 * k), y - 10.0 * k, 2.0),
                    cp(xs(x + 13.0 * k), y + 10.0 * k, 2.0),
                ],
                &p.metal,
            );
            if ctx.fine {
                out.put(El::ellipse(xs(x + 13.0 * k), y, 2.4, 8.6 * k).fill(p.glass));
            }
        }
        "knobs" => {
            plate(
                out,
                ctx,
                &rrect(
                    min(xs(x - 2.0), xs(x + 6.0 * k)),
                    y - 7.0 * k,
                    max(xs(x - 2.0), xs(x + 6.0 * k)),
                    y + 7.0 * k,
                    2.0,
                ),
                &p.metal,
            );
            let mut d = Path::new();
            for dy in [-3.5 * k, 0.0, 3.5 * k] {
                d.move_to([xs(x + 1.0), y + dy]);
                d.line_to([xs(x + 5.0 * k), y + dy]);
            }
            seam(out, ctx, &d, p.metal.line, 1.1, None);
        }
        _ => plate(
            out,
            ctx,
            &[
                cp(xs(x - 3.0), y + 9.0 * k, 2.0),
                cp(xs(x - 3.0), y - 11.0 * k, 2.0),
                cp(xs(x + 13.0 * k), y - 3.0 * k, 3.5),
            ],
            &p.paint,
        ),
    }
}

/// A side fitting grown as a turned part, placed on one side of the head:
/// the stages of version 3's fitting of the same kind, each with its own
/// length along the axis and its own width across it.
#[derive(Clone, Debug)]
pub(crate) enum EarParts {
    /// A bolt: its stages from the head outwards.
    Bolts(Vec<Vec<Cp>>),
    /// A rod with a ball on its end: the ball's middle and radius.
    Rod(Taper, (P2, f64)),
    /// A horn: its outline, and the middle and the half-width and
    /// half-height of its mouth.
    Horn(Vec<Cp>, P2, [f64; 2]),
    /// A knob: its outline and the slots cut along it.
    Knob(Vec<Cp>, Vec<[P2; 2]>),
    /// A flat fin.
    Fin(Vec<Cp>),
}

/// Works out the grown fitting `s`, `g` on `side`.
pub(crate) fn ear_parts(side: f64, s: &Sides, g: &SideShape) -> EarParts {
    let (x, y, k) = (s.x_on(side), s.y, s.k);
    let xs = |v: f64| side * v;
    let l = g.len;
    let [w1, w2, w3] = g.widths;
    let stage = |a: f64, b: f64, half: f64, corner: f64| {
        let (a, b) = (min(xs(a), xs(b)), max(xs(a), xs(b)));
        rrect(a, y - half, b, y + half, corner)
    };
    match s.kind {
        "bolts" => {
            let mut stages = vec![
                stage(x - 3.0, x + 7.0 * k * l, 4.2 * k * w1, 1.5),
                stage(x + 6.0 * k * l, x + 10.5 * k * l, 6.6 * k * w2, 1.8),
            ];
            if g.end > 1.1 {
                // A third, narrower stage: a cap on the end.
                stages.push(stage(
                    x + 10.0 * k * l,
                    x + (10.5 + 2.6 * g.end) * k * l,
                    3.4 * k * w3,
                    1.2,
                ));
            }
            EarParts::Bolts(stages)
        }
        "rods" => {
            let end = [xs(x + 15.0 * k * l), y - 5.0 * k * (1.0 + 0.9 * g.rise)];
            let rod = Taper {
                a: [xs(x - 2.0), y],
                b: end,
                w: [3.4 * w1, 3.0 * w2, 2.6 * w3],
            };
            EarParts::Rod(rod, (end, 4.2 * k * g.end))
        }
        "cones" => EarParts::Horn(
            vec![
                cp(xs(x - 2.0), y + 4.0 * k * w1, 1.0),
                cp(xs(x - 2.0), y - 4.0 * k * w1, 1.0),
                cp(xs(x + 13.0 * k * l), y - 10.0 * k * w2, 2.0),
                cp(xs(x + 13.0 * k * l), y + 10.0 * k * w2, 2.0),
            ],
            [xs(x + 13.0 * k * l), y],
            [2.4 * g.end, 8.6 * k * w2],
        ),
        "knobs" => {
            let half = 7.0 * k * w1;
            let n = (3.0 + 1.4 * g.count).round() as i32;
            let slots = (0..n)
                .map(|i| {
                    let dy = (f64::from(i) - f64::from(n - 1) / 2.0) * half * 1.6 / f64::from(n);
                    [[xs(x + 1.0), y + dy], [xs(x + 5.0 * k * l), y + dy]]
                })
                .collect();
            EarParts::Knob(stage(x - 2.0, x + 6.0 * k * l, half, 2.0 * g.end), slots)
        }
        _ => EarParts::Fin(vec![
            cp(xs(x - 3.0), y + 9.0 * k * w1, 2.0 * g.end),
            cp(xs(x - 3.0), y - 11.0 * k * w2, 2.0 * g.end),
            cp(
                xs(x + 13.0 * k * l),
                y - 3.0 * k * (1.0 + 1.4 * g.rise),
                3.5 * g.end,
            ),
        ]),
    }
}

/// Draws a grown side fitting.
fn grown_ear(out: &mut Out, ctx: &Ctx, c: &Robot, ear: &EarParts) {
    let p = &c.p;
    match ear {
        EarParts::Bolts(stages) => {
            for stage in stages {
                plate(out, ctx, stage, &p.metal);
            }
        }
        EarParts::Rod(rod, (end, r)) => {
            taper(out, ctx, rod, &p.metal);
            disc(out, ctx, *end, *r, &p.accent, NO_DOT);
        }
        EarParts::Horn(pts, mouth, [rx, ry]) => {
            plate(out, ctx, pts, &p.metal);
            if ctx.fine {
                out.put(El::ellipse(mouth[0], mouth[1], *rx, *ry).fill(p.glass));
            }
        }
        EarParts::Knob(pts, slots) => {
            plate(out, ctx, pts, &p.metal);
            let mut d = Path::new();
            for slot in slots {
                d.append(line_path(slot, false));
            }
            seam(out, ctx, &d, p.metal.line, 1.1, None);
        }
        EarParts::Fin(pts) => plate(out, ctx, pts, &p.paint),
    }
}

/// A power cable that trails from the lowest module and ends in a plug.
#[derive(Clone, Debug)]
pub(crate) struct Cable {
    side: f64,
    len: f64,
    ax: f64,
    ay: f64,
    /// A grown cable's own curve: how high its middle lifts off the
    /// ground, how much further it reaches, how thick it is and how large
    /// its plug; version 3's are 0, 1, 1 and 1.
    lift: f64,
    reach: f64,
    thick: f64,
    plug: f64,
}

/// An exhaust pipe at one upper corner of the head.
#[derive(Clone, Debug)]
pub(crate) struct Pipe {
    x: f64,
    pub(crate) sd: f64,
    pub(crate) b: P2,
    pub(crate) k: f64,
    pub(crate) end: P2,
    /// How high it rises before it bends, how thick it is as a multiple
    /// of version 3's, and the size of its cap as a multiple.
    up: f64,
    thick: f64,
    cap: f64,
}

pub(crate) fn plug_back(r: &Reader, c: &mut Robot) {
    let o = BACK;
    let kind = BACK_NAMES[r.pick(o, 0, &[10, 4, 2], 0)];
    c.back = kind;
    if kind == "none" {
        return;
    }
    let side = if r.flag(o, 4) { 1.0 } else { -1.0 };
    if kind == "cable" {
        let len = r.lin(o, 5, 2, 22.0, 40.0) * c.scale;
        let low = c.low();
        // The cable leaves the lowest module near its base, so that it runs
        // down to the ground beside the robot, not out of its side under a hand.
        let ay = -min(low.h * 0.32, CABLE_RISE);
        let ax = low.mid_at(ay) + side * low.hw_at(ay) * 0.7;
        let g = r.grows().then(|| BackShape::read(r.genes(genes::BACK)));
        let (lift, reach, thick, plug) = g.as_ref().map_or((0.0, 1.0, 1.0, 1.0), |g| {
            (max(0.0, g.sag) * 9.0, g.reach, g.thick, g.plug)
        });
        c.cable = Some(Cable {
            side,
            len,
            ax,
            ay,
            lift,
            reach,
            thick,
            plug,
        });
        c.back_shape = g;
        c.parts.push(Part {
            kind: PartKind::Cable,
            class: "rb-cable",
            layer: Layer::Back,
            frame: Frame::Ground,
            trim: None,
        });
        return;
    }
    // The pipe stands at one upper corner of the head, clear of whatever else stands there.
    let hull = &c.head;
    let mid = hull.top_mid();
    let mut x = side * hull.w * 0.6;
    let near = |v: f64| {
        c.masts.iter().any(|m| (m.x - mid - v).abs() < 17.0)
            || c.f
                .stalk
                .as_ref()
                .is_some_and(|st| (v.abs() - st.bx).abs() < st.r + 9.0)
    };
    if let Some(pk) = &c.picks {
        // Version 4 keeps the corner version 3 found free.
        if pk.back != "pipe" {
            c.back = pk.back;
            return;
        }
        x = pk.pipe_side * hull.w * 0.6;
    } else {
        if near(x) {
            x = -x;
        }
        if near(x) {
            c.back = "none";
            return;
        }
    }
    let sd = if x < 0.0 { -1.0 } else { 1.0 };
    let x = mid + x;
    let b = [x, hull.top_at(x) + 3.0];
    let k = c.scale;
    let g = r.grows().then(|| BackShape::read(r.genes(genes::BACK)));
    let (up, end, thick, cap) = match &g {
        Some(g) => {
            let up = 9.0 * k * g.rise;
            (
                up,
                [x + sd * 9.0 * k * g.lean, b[1] - up - 7.0 * k],
                g.thick,
                g.cap,
            )
        }
        None => (9.0 * k, [x + sd * 9.0 * k, b[1] - 16.0 * k], 1.0, 1.0),
    };
    c.back_shape = g;
    c.pipe = Some(Pipe {
        x,
        sd,
        b,
        k,
        end,
        up,
        thick,
        cap,
    });
    c.parts.push(Part {
        kind: PartKind::Pipe,
        class: "rb-pipe",
        layer: Layer::Top,
        frame: Frame::Head,
        trim: None,
    });
}

pub(crate) struct CableGeom {
    pub(crate) a: P2,
    pub(crate) ctl: P2,
    pub(crate) tip: P2,
    pub(crate) u: P2,
}

/// The cable swings up when the robot is pleased. Otherwise it runs down to
/// the ground and its plug lies there: a plug that hung in the air beside an
/// arm, or a cable that dropped straight past a hand, read as something the
/// robot was holding.
pub(crate) fn cable_geom(c: &Robot, md: &MoodSpec, pose: &Pose) -> CableGeom {
    let cb = c.cable.as_ref().expect("a cable part has a cable");
    let (side, len) = (cb.side, cb.len);
    let a = apply_m(pose.u, [cb.ax, cb.ay]);
    let t = md.tail;
    let up = max(0.0, t);
    let down = max(0.0, -t);
    // Each end of the swing: on the ground at rest, and swung up above the
    // cable's root when the robot is most pleased.
    let lift = |rest: f64, swung: f64| min(rest, rest + (swung - rest) * up);
    let tip = [
        a[0] + side * len * cb.reach * (1.0 - 0.15 * up - 0.3 * down),
        lift(-3.5, a[1] - len * 0.7),
    ];
    let ctl = [
        a[0] + side * len * cb.reach * (0.55 + 0.2 * up),
        lift(-2.0 - cb.lift, a[1] + len * 0.15),
    ];
    CableGeom {
        a,
        ctl,
        tip,
        u: unit_of(ctl, tip),
    }
}

pub(crate) fn cable_pts(c: &Robot, md: &MoodSpec, pose: &Pose) -> Vec<P2> {
    let g = cable_geom(c, md, pose);
    let mut v = vec![g.a, g.ctl];
    v.extend(disc_pts(
        g.tip[0] + g.u[0] * 6.0,
        g.tip[1] + g.u[1] * 6.0,
        9.0,
    ));
    v
}

pub(crate) fn cable_draw(out: &mut Out, ctx: &Ctx, c: &Robot, md: &MoodSpec, pose: &Pose) {
    let g = cable_geom(c, md, pose);
    let pal = &c.p;
    let plug = plug_parts(c, &g);
    hose(out, ctx, g.a, g.ctl, g.tip, plug.cable_w, &pal.rubber, 0);
    let mut prongs = line_path(&plug.prongs[0], false);
    prongs.append(line_path(&plug.prongs[1], false));
    rod(out, ctx, &prongs, PRONG_W, &pal.metal, true);
    plate_k(out, ctx, &plug.body, &pal.accent, 0.8);
}

/// A cable's plug, placed, and how thick the cable is.
pub(crate) struct PlugParts {
    pub(crate) cable_w: f64,
    pub(crate) body: Vec<Cp>,
    pub(crate) prongs: [[P2; 2]; 2],
}

/// How thick a plug's prongs are.
pub(crate) const PRONG_W: f64 = 1.8;

pub(crate) fn plug_parts(c: &Robot, g: &CableGeom) -> PlugParts {
    let cb = c.cable.as_ref().expect("a cable part has a cable");
    let p = |ac: f64, al: f64| place(g.tip, g.u, ac * cb.plug, al * cb.plug);
    PlugParts {
        cable_w: 3.4 * cb.thick,
        body: vec![
            cpp(p(-4.4, -1.0), 1.2),
            cpp(p(-4.4, 7.0), 1.2),
            cpp(p(4.4, 7.0), 1.2),
            cpp(p(4.4, -1.0), 1.2),
        ],
        prongs: [[p(-2.2, 6.0), p(-2.2, 11.5)], [p(2.2, 6.0), p(2.2, 11.5)]],
    }
}

pub(crate) fn pipe_pts(c: &Robot, md: &MoodSpec) -> Vec<P2> {
    let pp = c.pipe.as_ref().expect("a pipe part has a pipe");
    let mut v = vec![pp.b, pp.end];
    if md.puff != 0.0 {
        v.extend(disc_pts(
            pp.end[0] + pp.sd * 8.0,
            pp.end[1] - 14.0,
            12.0 + md.puff * 4.0,
        ));
    } else {
        v.extend(disc_pts(pp.end[0], pp.end[1], 6.0));
    }
    v
}

/// An exhaust pipe, placed: its bent line and its width, and the cap across
/// its end and the cap's width.
pub(crate) struct PipeParts {
    pub(crate) line: [P2; 3],
    pub(crate) w: f64,
    pub(crate) cap: [P2; 2],
    pub(crate) cap_w: f64,
}

pub(crate) fn pipe_parts(pp: &Pipe) -> PipeParts {
    let (x, b, k, end) = (pp.x, pp.b, pp.k, pp.end);
    let bend = [x, b[1] - pp.up];
    let u = unit_of(bend, end);
    PipeParts {
        line: [b, bend, end],
        w: 6.6 * k * pp.thick,
        cap: [
            place(end, u, -5.0 * k * pp.cap, 0.0),
            place(end, u, 5.0 * k * pp.cap, 0.0),
        ],
        cap_w: 2.6 * k * pp.cap,
    }
}

pub(crate) fn pipe_draw(out: &mut Out, ctx: &Ctx, c: &Robot, md: &MoodSpec) {
    let pp = c.pipe.as_ref().expect("a pipe part has a pipe");
    let (end, sd) = (pp.end, pp.sd);
    let parts = pipe_parts(pp);
    for (line, w) in [(&parts.line[..], parts.w), (&parts.cap[..], parts.cap_w)] {
        rod(out, ctx, &line_path(line, false), w, &c.p.metal, true);
    }
    if md.puff != 0.0 && ctx.size >= 48.0 {
        puff(
            out,
            c,
            end[0] + sd * 6.0,
            end[1] - 10.0,
            0.75 + 0.2 * md.puff,
            sd,
        );
        if md.puff > 1.0 {
            puff(out, c, end[0] + sd * 15.0, end[1] - 22.0, 0.7, sd);
        }
    }
}

/// A puff of steam: three discs that share one outline.
pub(crate) fn puff(out: &mut Out, c: &Robot, x: f64, y: f64, k: f64, sd: f64) {
    let p = &c.p;
    let discs = [
        [x, y, 5.0 * k],
        [x + sd * 5.5 * k, y - 3.0 * k, 6.2 * k],
        [x + sd * 11.0 * k, y, 4.6 * k],
    ];
    out.group("rb-steam", &[], |out| {
        for q in &discs {
            out.put(El::circle([q[0], q[1]], q[2]).fill(p.steam_edge));
        }
        for q in &discs {
            out.put(El::circle([q[0], q[1]], q[2] - 1.3).fill(p.steam));
        }
    });
}
