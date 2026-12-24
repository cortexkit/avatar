//! The face: eyes, cheeks, brows and a mouth on the body, and how each mood
//! changes them.

use avatar_svg::{Rgb, StrokeCap, StrokeJoin};

use crate::body::{Body, Kind, Weld};
use crate::creature::Creature;
use crate::geometry::{
    box_of, clip_half, curve, curve_v, disc, ellipse_poly, group, inside, line_path, oval,
    path_item, polygon, pt, ptt, shape, Node, PathD, Pt, Style,
};
use crate::maths::{clamp, cos, hyp, lerp, max, min, rot, sin, unit, DEG, DOWN, TAU, UP, V};
use crate::mood::{Brows, Mood, MouthMood, Version, BLOCKED, HAPPY, SAD, SLEEPY, WORKING};
use crate::organs::{blade, lens, BladeForm};
use crate::palette::{hsl, WHITE};
use crate::reader::{dna, Reader};

pub const EYE_PLANS: [&str; 3] = ["two", "one", "three"];
pub const EYE_STYLES: [&str; 6] = ["bead", "white", "sparkle", "iris", "lidded", "wonky"];
pub const MOUTHS: [&str; 10] = [
    "smile", "cat", "open", "snaggle", "flat", "fangs", "o", "grin", "wavy", "jag",
];
const BROWS: [&str; 4] = ["none", "thin", "thick", "leaf"];
const CHEEKS: [&str; 3] = ["blush", "freckles", "none"];
/// The resting brow's shape, as [`brow_line`] takes it.
const REST_BROW: [f64; 4] = [0.42, 0.0, 0.08, 0.05];

/// One eye: where it is, how large against the others, and which side.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Eye {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) k: f64,
    pub(crate) side: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Face {
    pub(crate) plan: &'static str,
    pub(crate) style: &'static str,
    pub(crate) pupil: f64,
    pub(crate) mouth: &'static str,
    pub(crate) brow: &'static str,
    pub(crate) cheeks: &'static str,
    pub(crate) iris: Option<Rgb>,
    pub(crate) r: f64,
    pub(crate) rx: f64,
    pub(crate) ry: f64,
    pub(crate) ey: f64,
    pub(crate) ex: f64,
    pub(crate) my: f64,
    pub(crate) mw: f64,
    pub(crate) eyes: Vec<Eye>,
    pub(crate) cheek: Option<V>,
    /// How far the eyes, with the brows and the cheeks, and the mouth stand
    /// to the right of the body's axis, on a lopsided body. The eyes'
    /// places include it.
    pub(crate) dx: f64,
    pub(crate) mouth_dx: f64,
    /// Its own finer amounts.
    pub(crate) own: FaceOwn,
}

/// Finer amounts of one face, on top of what its kind and its genes give.
/// [`FaceOwn::PLAIN`] changes nothing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FaceOwn {
    /// The eyes' size as a factor, and what is added to how tall they are
    /// for their width and to the gap between them.
    pub(crate) size: f64,
    pub(crate) aspect: f64,
    pub(crate) gap: f64,
    /// What is added to how far below the eyes the mouth sits, and to its
    /// width.
    pub(crate) drop: f64,
    pub(crate) wide: f64,
    /// The size of the pupils and of an iris, as factors.
    pub(crate) pupil: f64,
    pub(crate) iris: f64,
    /// How far the pupils look towards the nose at rest.
    pub(crate) look_in: f64,
    /// The size of the shine as a factor, and how far round the pupil it is
    /// turned, in radians.
    pub(crate) shine: f64,
    pub(crate) shine_turn: f64,
    /// The width and height of the blush as factors, and how far a cheek
    /// moves out and down, in eye radii.
    pub(crate) cheek: [f64; 2],
    pub(crate) cheek_at: [f64; 2],
    /// What is added to a brow's shape, as [`brow_line`] takes it; its
    /// length and its weight as factors.
    pub(crate) brow: [f64; 4],
    pub(crate) brow_long: f64,
    pub(crate) brow_weight: f64,
    /// How deep the mouth's curve is, as a factor, and how much higher its
    /// left corner is than its right.
    pub(crate) mouth_deep: f64,
    pub(crate) mouth_lift: f64,
    /// How far teeth stand further from the middle, and how long they are,
    /// as a factor.
    pub(crate) tooth_at: f64,
    pub(crate) tooth_long: f64,
    /// How far each freckle of a cheek moves, in eye radii.
    pub(crate) freckles: [[f64; 2]; 3],
    /// What is added to how far a heavy lid covers the eye.
    pub(crate) lid: f64,
}

impl FaceOwn {
    pub(crate) const PLAIN: Self = Self {
        size: 1.0,
        aspect: 0.0,
        gap: 0.0,
        drop: 0.0,
        wide: 0.0,
        pupil: 1.0,
        iris: 1.0,
        look_in: 0.0,
        shine: 1.0,
        shine_turn: 0.0,
        cheek: [1.0, 1.0],
        cheek_at: [0.0, 0.0],
        brow: [0.0; 4],
        brow_long: 1.0,
        brow_weight: 1.0,
        mouth_deep: 1.0,
        mouth_lift: 0.0,
        tooth_at: 0.0,
        tooth_long: 1.0,
        freckles: [[0.0; 2]; 3],
        lid: 0.0,
    };

    /// Where the shine of a pupil is, given its place with nothing changed.
    fn shine_at(&self, at: V) -> V {
        if self.shine_turn == 0.0 {
            at
        } else {
            rot(at, self.shine_turn)
        }
    }
}

impl Face {
    /// Moves the eyes, brows and cheeks sideways by `eyes`, and the mouth by
    /// `mouth`.
    pub(crate) fn shift_by(&mut self, eyes: f64, mouth: f64) {
        self.dx = eyes;
        self.mouth_dx = mouth;
        for e in self.eyes.iter_mut() {
            e.x += eyes;
        }
    }
}

/// What a grown body's face keeps from the face version 3 gave the same
/// genome.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Kept {
    pub(crate) plan: &'static str,
    pub(crate) brow: &'static str,
    /// The eye radius.
    pub(crate) r: f64,
    /// Whether it has room for cheeks.
    pub(crate) cheek: bool,
    /// The finer amounts the grown face gets.
    pub(crate) own: FaceOwn,
    /// Whether the face keeps its features even where they barely fit: set
    /// for the last body that is tried.
    pub(crate) sure: bool,
}

/// Lays the face out on the body `b`. With `kept`, the body is a grown one:
/// its face has the features and the eye size of version 3's as far as the
/// body holds them, and the caller judges what it lost.
pub(crate) fn build_face(r: &Reader<'_>, b: &Body, lobes: &[[V; 4]], kept: Option<&Kept>) -> Face {
    let o = dna::FACE;
    let mut plan = EYE_PLANS[r.pick(o, &[22, 2, 2])];
    let style = EYE_STYLES[r.pick(o + 1, &[4, 5, 3, 3, 2, 2])];
    let pupil = r.lin(o + 6, 0.5, 0.68);
    let mouth = MOUTHS[r.pick(o + 8, &[5, 4, 4, 3, 3, 3, 2, 3, 2, 2])];
    let mut brow = BROWS[r.pick(o + 11, &[9, 3, 2, 2])];
    let cheeks = CHEEKS[r.pick(o + 12, &[6, 2, 2])];
    // Which eye is the smaller one, and by how much.
    let wonk = r.sgn(o + 14);
    let iris = (style == "iris").then(|| hsl(r.lin(o + 15, 0.0, 360.0), 62.0, 52.0));
    // Above 1 the eyes are taller than wide.
    let own = kept.map_or(FaceOwn::PLAIN, |k| k.own);
    let aspect = r.lin(o + 4, 0.86, 1.22) + own.aspect;
    // Half the distance between the eyes, in eye radii.
    let gap = r.lin(o + 3, 1.16, 1.8);
    let gap = match kept {
        // Wide eyes set close would touch and read as a pair of glasses.
        Some(_) => max(gap + own.gap, 1.12 / aspect.sqrt()),
        None => gap,
    };
    let sure = kept.is_some_and(|k| k.sure);
    // How far the mouth sits under the eyes, in eye radii.
    let drop = r.lin(o + 10, 0.3, 0.75) + own.drop;
    let wide = r.lin(o + 9, 0.75, 1.3) + own.wide;
    let [y0, y1, pref] = b.eye;
    // A gourd with its face on the lower lobe has its brows just under the
    // waist (the fifth point of its outline), where a pair of leaves reads
    // as the brim of a hat: its brows are lines.
    if let Some(kept) = kept {
        plan = kept.plan;
        brow = kept.brow;
    } else if brow == "leaf" && b.kind == Kind::Gourd && b.half[4].y < pref {
        brow = "thick";
    }
    let at = clamp(pref + r.sgn(o + 5) * (y1 - y0) * 0.3, y0, y1);
    let kx = 1.0 / aspect.sqrt();
    let ky = aspect.sqrt();
    let big = if plan == "one" { 1.42 } else { 1.0 };
    let room = |x: f64, y: f64, m: f64| y > b.top + m && y < b.bottom - m && x.abs() + m <= b.hw(y);
    let fits = |ey: f64, r: f64| {
        let rx = r * kx * big;
        let ry = r * ky * big;
        let ex = if plan == "one" { 0.0 } else { gap * r };
        for k in 0..8 {
            let a = TAU * f64::from(k) / 8.0;
            if !room(ex + rx * 1.12 * cos(a), ey + ry * 1.12 * sin(a), 1.5) {
                return false;
            }
        }
        let my = ey + ry + r * drop;
        room(r * 0.62 * wide, my, 2.0) && room(0.0, my + r * 0.75, 2.5)
    };
    // The largest face that fits: try the eye line a little higher and
    // lower, and only then make the face smaller.
    let mut radius = match kept {
        Some(kept) => min(kept.r * own.size, 21.0),
        None => clamp(r.lin(o + 2, 0.27, 0.39) * b.hw(pref), 10.0, 21.0),
    };
    let mut ey = at;
    let mut found = false;
    while !found && radius >= 6.5 {
        for k in 0..=12_u32 {
            if found {
                break;
            }
            let y = at + (if k % 2 == 1 { 1.0 } else { -1.0 }) * (f64::from(k) / 2.0).ceil() * 3.0;
            if y >= y0 - 6.0 && y <= y1 + 6.0 && fits(y, radius) {
                ey = y;
                found = true;
            }
        }
        if !found {
            radius *= 0.94;
        }
    }
    if !found {
        radius = 6.5;
    }
    // The brows at rest lie on the body too: a brow above the outline of
    // the head reads as the brim of a hat or a headband. The eye line moves
    // to where they do, if the eyes still fit there; otherwise the face has
    // no brows at rest.
    let brow_fits = |ey: f64, r: f64| {
        let ex = if plan == "one" { 0.0 } else { gap * r };
        let side = if plan == "one" { 0.0 } else { 1.0 };
        let line = brow_line(
            ex,
            ey,
            r * kx * big,
            r * ky * big,
            r,
            side,
            REST_BROW,
            f64::NEG_INFINITY,
            0.0,
        );
        brow_on_body(b, lobes, &line, brow)
    };
    if brow != "none" && !brow_fits(ey, radius) {
        let mut moved = false;
        for k in 0..=12_u32 {
            let y = at + (if k % 2 == 1 { 1.0 } else { -1.0 }) * (f64::from(k) / 2.0).ceil() * 3.0;
            if y >= y0 - 6.0 && y <= y1 + 6.0 && fits(y, radius) && brow_fits(y, radius) {
                ey = y;
                moved = true;
                break;
            }
        }
        if !moved && !sure {
            brow = "none";
        }
    }
    let rad = radius;
    let rx = rad * kx * big;
    let ry = rad * ky * big;
    let ex = if plan == "one" { 0.0 } else { gap * rad };
    let my = ey + ry + rad * drop;
    let mw = rad * 0.62 * wide;
    let mut eyes = if plan == "one" {
        vec![Eye {
            x: 0.0,
            y: ey,
            k: 1.0,
            side: 0.0,
        }]
    } else {
        vec![
            Eye {
                x: ex,
                y: ey,
                k: 1.0,
                side: 1.0,
            },
            Eye {
                x: -ex,
                y: ey,
                k: 1.0,
                side: -1.0,
            },
        ]
    };
    if plan == "three" {
        // A third, smaller eye above the other two, if the forehead has room.
        let k = 0.6;
        let y3 = ey - ry - rad * k * ky * 1.08;
        if sure || room(rad * k * kx * 1.15, y3 - rad * k * ky * 1.15, 1.5) {
            eyes.push(Eye {
                x: 0.0,
                y: y3,
                k,
                side: 0.0,
            });
        } else {
            plan = "two";
        }
    }
    // One eye a little smaller than the other: on the right when the gene
    // is above 0.
    if plan == "two" && (style == "wonky" || wonk.abs() > 0.6) {
        eyes[if wonk > 0.0 { 0 } else { 1 }].k = if style == "wonky" { 0.72 } else { 0.86 };
    }
    // Cheeks sit under the outer corners of the eyes, if there is room.
    let cy = ey + ry * 0.9 + rad * 0.2;
    let mut cx = if plan == "one" {
        rad * 1.75
    } else {
        ex + rx * 0.85
    };
    if cx + rad * 0.4 > b.hw(cy) {
        cx = b.hw(cy) - rad * 0.45;
    }
    let fits_cheek = cx > if plan == "one" { rad * 1.2 } else { ex * 0.75 };
    let cheek = match kept {
        Some(kept) => (kept.cheek && (fits_cheek || sure)).then_some([cx, cy]),
        None => fits_cheek.then_some([cx, cy]),
    };
    Face {
        plan,
        style,
        pupil,
        mouth,
        brow,
        cheeks,
        iris,
        r: rad,
        rx,
        ry,
        ey,
        ex,
        my,
        mw,
        eyes,
        cheek,
        dx: 0.0,
        mouth_dx: 0.0,
        own,
    }
}

/// One brow over an eye at (`x`, `y`) with radii `a` and `b`, in a face of
/// eye radius `r`: its inner end, its middle and its outer end. `shape` is
/// how far above the eye the brow sits, how far its inner end drops, its
/// outer end drops and its middle rises, in eye radii. The inner end comes
/// no nearer the middle of the face than `clear`, so that the brows stop
/// short of a third eye between them instead of running through it. `drop`
/// lowers the whole brow.
#[allow(clippy::too_many_arguments)]
fn brow_line(
    x: f64,
    y: f64,
    a: f64,
    b: f64,
    r: f64,
    side: f64,
    shape: [f64; 4],
    clear: f64,
    drop: f64,
) -> [V; 3] {
    let [up, inner, outer, arch] = shape;
    let s = if side != 0.0 { side } else { 1.0 };
    let slant = if side != 0.0 { 1.0 } else { 0.0 };
    let half = a * 0.95;
    let by = y - b - r * up + drop;
    let mut pin = [x - s * half, by + r * inner * slant];
    let pout = [x + s * half, by + r * outer * slant];
    let mut mid = x;
    if s * pin[0] < clear {
        pin[0] = s * clear;
        mid = (pin[0] + pout[0]) / 2.0;
    }
    let pmid = [mid, by - r * arch + r * (inner + outer) * 0.5 * slant];
    [pin, pmid, pout]
}

/// Whether a brow drawn along `line` lies on the body, clear of its
/// outline: points along it, each with the room the brow takes there, lie
/// inside the body, whatever is welded to it and the lobes of a rosette as
/// they lie at rest. A leaf brow is wider than a line in its middle and
/// reaches a little past its outer end.
fn brow_on_body(b: &Body, lobes: &[[V; 4]], line: &[V; 3], brow: &str) -> bool {
    let [pin, pmid, pout] = *line;
    let between = |p: V, q: V| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let mut marks: Vec<(V, f64)> = Vec::new();
    if brow == "leaf" {
        let l = hyp(pout[0] - pin[0], pout[1] - pin[1]);
        let v = unit(pout[0] - pin[0], pout[1] - pin[1]);
        for (t, k) in [
            (0.0, 0.0),
            (0.25, 0.14),
            (0.5, 0.2),
            (0.75, 0.14),
            (1.0, 0.0),
        ] {
            let at = l * 1.08 * t;
            marks.push(([pin[0] + v[0] * at, pin[1] + v[1] * at], 2.0 + l * k));
        }
    } else {
        for q in [pin, between(pin, pmid), pmid, between(pmid, pout), pout] {
            marks.push((q, 3.0));
        }
    }
    let has = |x: f64, y: f64| {
        inside(&b.poly, x, y)
            || b.welds.iter().any(|w| match w {
                Weld::Disc(d) => hyp(x - d[0], y - d[1]) < d[2],
                Weld::Axis(_) => false,
            })
            || lobes.iter().any(|q| inside(q, x, y))
    };
    marks.iter().all(|&(q, m)| {
        has(q[0], q[1])
            && (0..8).all(|k| {
                let a = TAU * f64::from(k) / 8.0;
                has(q[0] + m * cos(a), q[1] + m * sin(a))
            })
    })
}

/// One mouth. `w` is its half-width, `d` its unit of depth, `y` the height
/// of the line the lips meet on.
fn mouth_items(c: &Creature, kind: &str, w: f64, d: f64, y: f64) -> Vec<Node> {
    let p = &c.p;
    let x0 = c.f.mouth_dx;
    let mut items = Vec::new();
    let pen = || Style::line(p.mouth, 2.4, "sp-mouth-line");
    let own = &c.f.own;
    // The mouth's own depth, and one corner higher than the other.
    let at = |u: f64, v: f64| {
        pt(
            x0 + u * w,
            y + v * d * own.mouth_deep + u * own.mouth_lift * d,
        )
    };
    let att = |u: f64, v: f64, t: f64| Pt {
        t: Some(t),
        ..at(u, v)
    };
    // On a dark body the lips of an open mouth are drawn pale.
    let inside = || {
        Style::filled(
            p.mouth_inside,
            if p.dark { p.mouth } else { p.outline },
            1.5,
            "sp-mouth-inside",
        )
        .round_join()
    };
    let tooth = |pts: &[Pt]| {
        let pts: Vec<V> = pts.iter().map(|q| q.v()).collect();
        polygon(
            &pts,
            Style::filled(WHITE, p.outline, 1.0, "sp-tooth").round_join(),
        )
    };
    let tongue = |u: f64, v: f64, k: f64| {
        let at = at(u, v);
        oval(
            at.x,
            at.y,
            w * 0.42 * k,
            d * 0.42 * k * own.mouth_deep,
            Style::fill(p.tongue, "sp-tongue"),
        )
    };
    match kind {
        "smile" => items.push(curve(&[at(-1.0, 0.0), at(0.0, 0.8), at(1.0, 0.0)], pen())),
        "bigsmile" => items.push(curve(
            &[at(-1.15, -0.1), at(0.0, 1.25), at(1.15, -0.1)],
            pen(),
        )),
        "cat" => items.push(curve(
            &[
                at(-1.0, 0.0),
                at(-0.5, 0.7),
                att(0.0, 0.0, 0.1),
                at(0.5, 0.7),
                at(1.0, 0.0),
            ],
            pen(),
        )),
        "open" => {
            items.push(shape(
                &[
                    att(-1.0, 0.0, 0.2),
                    at(-0.6, 1.2),
                    at(0.0, 1.55),
                    at(0.6, 1.2),
                    att(1.0, 0.0, 0.2),
                ],
                inside(),
            ));
            items.push(tongue(0.0, 1.05, 1.0));
        }
        "bigopen" => {
            items.push(shape(
                &[
                    att(-1.15, -0.1, 0.2),
                    at(-0.7, 1.5),
                    at(0.0, 2.0),
                    at(0.7, 1.5),
                    att(1.15, -0.1, 0.2),
                ],
                inside(),
            ));
            items.push(tongue(0.0, 1.4, 1.15));
        }
        "snaggle" => {
            items.push(curve(&[at(-1.0, 0.0), at(0.0, 0.8), at(1.0, 0.0)], pen()));
            let out = own.tooth_at;
            // The tooth keeps its root on the lip wherever it stands.
            let up = 0.8 * ((0.41 + out) * (0.41 + out) - 0.41 * 0.41);
            // A deeper mouth does not make its tooth longer too.
            let tip = 0.51 + 0.99 * own.tooth_long / max(1.0, own.mouth_deep);
            items.push(tooth(&[
                at(0.2 + out, 0.6 - up),
                at(0.62 + out, 0.42 - up),
                at(0.46 + out, tip - up),
            ]));
        }
        "fangs" => {
            items.push(curve(&[at(-1.0, 0.0), at(0.0, 0.7), at(1.0, 0.0)], pen()));
            let out = 0.7 * own.tooth_at;
            let up = 0.7 * ((0.49 + out) * (0.49 + out) - 0.49 * 0.49);
            for (s, k) in [(-1.0, own.tooth_long), (1.0, 2.0 - own.tooth_long)] {
                // The longer one of the two takes from the other.
                let tip = 0.43 + 0.97 * lerp(1.0, k, 0.6);
                items.push(tooth(&[
                    at(s * (0.66 + out), 0.3 - up),
                    at(s * (0.32 + out), 0.56 - up),
                    at(s * (0.5 + out), tip - up),
                ]));
            }
        }
        "flat" => items.push(curve(&[at(-0.9, 0.2), at(0.9, 0.2)], pen())),
        "pressed" => items.push(curve(&[at(-0.6, 0.3), at(0.6, 0.3)], pen())),
        "tongue" => {
            items.push(curve(&[at(-0.6, 0.3), at(0.6, 0.3)], pen()));
            items.push(oval(
                x0 + w * 0.42,
                y + d * 0.62,
                w * 0.24,
                d * 0.38,
                Style::filled(p.tongue, p.outline, 1.2, "sp-tongue"),
            ));
        }
        "o" => items.push(oval(x0, y + d * 0.5, w * 0.34, d * 0.52, inside())),
        "sleep" => items.push(oval(x0, y + d * 0.45, w * 0.22, d * 0.3, inside())),
        "grin" => {
            items.push(shape(
                &[
                    att(-1.0, 0.0, 0.2),
                    at(0.0, 0.5),
                    att(1.0, 0.0, 0.2),
                    at(0.55, 1.2),
                    at(0.0, 1.45),
                    at(-0.55, 1.2),
                ],
                Style::filled(WHITE, p.outline, 1.5, "sp-teeth").round_join(),
            ));
            items.push(curve(
                &[at(-0.72, 0.72), at(0.0, 0.98), at(0.72, 0.72)],
                Style::line(p.outline, 1.0, "sp-mouth-line"),
            ));
        }
        "wavy" => items.push(curve(
            &[
                at(-1.0, 0.3),
                at(-0.5, -0.1),
                at(0.0, 0.5),
                at(0.5, -0.1),
                at(1.0, 0.3),
            ],
            pen(),
        )),
        "jag" => {
            let mut item = curve(
                &[
                    att(-1.0, 0.0, 0.0),
                    att(-0.5, 0.8, 0.0),
                    att(0.0, 0.1, 0.0),
                    att(0.5, 0.8, 0.0),
                    att(1.0, 0.0, 0.0),
                ],
                pen(),
            );
            item.style_mut().join = Some(StrokeJoin::Miter);
            items.push(item);
        }
        "frown" => items.push(curve(
            &[at(-0.85, 0.75), at(0.0, 0.1), at(0.85, 0.75)],
            pen(),
        )),
        "down" => items.push(curve(
            &[at(-0.7, 0.85), at(-0.2, 0.35), at(0.25, 0.3), at(0.7, 0.8)],
            pen(),
        )),
        _ => {
            // Bared teeth: a box of them with the lips drawn back.
            items.push(shape(
                &[
                    at(-0.9, 0.0),
                    at(0.0, -0.12),
                    at(0.9, 0.0),
                    at(0.86, 1.0),
                    at(0.0, 1.1),
                    at(-0.86, 1.0),
                ],
                Style::filled(WHITE, p.outline, 1.5, "sp-teeth").round_join(),
            ));
            let mut lines = PathD::default();
            lines.push_line(at(-0.3, -0.05).v(), at(-0.3, 1.05).v());
            lines.push_line(at(0.3, -0.05).v(), at(0.3, 1.05).v());
            lines.push_line(at(-0.88, 0.5).v(), at(0.88, 0.5).v());
            items.push(path_item(
                lines,
                [x0 - w, y, x0 + w, y + d],
                Style::line(p.outline, 1.0, "sp-mouth-line"),
            ));
        }
    }
    items
}

/// How a face is drawn besides its mood. The 2D drawing draws it open-eyed
/// with the mood's own mouth ([`FaceDraw::default`]); a 3D creature also
/// blinks and talks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FaceDraw {
    /// Every open eye shut, as one flat line.
    pub(crate) blink: bool,
    /// The talking opening: 0 for the mood's own mouth, 1 to
    /// [`TALK_STEPS`] for the mouth opened further each step.
    pub(crate) talk: u8,
}

/// How many talking openings a face draws beyond its resting mouth.
pub(crate) const TALK_STEPS: u8 = 3;

/// How deep the fully open talking mouth may be below the line the lips
/// meet on, deepest first, in units of the mouth's depth (0.42 eye radii):
/// a face takes the deepest its body has room for. Each is deeper than the
/// happy mood's open mouth (2), so every opening is deeper than every
/// mood's own mouth.
const TALK_DEPTHS: [f64; 4] = [2.4, 2.3, 2.2, 2.1];

/// How wide the fully open talking mouth is either side of the face's
/// middle, in units of the mouth's half-width: as wide as the happy mood's
/// open mouth.
const TALK_HALF: f64 = 1.15;

/// A mark a mood draws by the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FaceMark {
    /// A bead of sweat beside the head, while working.
    Sweat,
    /// A tear under an eye, when sad.
    Tear,
    /// The letters of sleep above the head.
    Sleep,
}

/// One eye as a mood draws it: its centre, half its drawn width and height,
/// and whether it is open, so that a blink shuts it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EyeDrawn {
    pub(crate) centre: V,
    pub(crate) half_width: f64,
    pub(crate) half_height: f64,
    pub(crate) open: bool,
}

/// The face in one mood, group by group, back to front.
pub(crate) struct FaceGroups {
    pub(crate) cheeks: Vec<Node>,
    pub(crate) eyes: Vec<Node>,
    pub(crate) lids: Vec<Node>,
    pub(crate) brows: Vec<Node>,
    pub(crate) mouth: Vec<Node>,
    pub(crate) marks: Vec<(FaceMark, Node)>,
    pub(crate) drawn: Vec<EyeDrawn>,
}

impl FaceGroups {
    /// The groups as the 2D drawing draws them.
    pub(crate) fn into_items(self) -> Vec<Node> {
        let mut out = Vec::new();
        if !self.cheeks.is_empty() {
            out.push(group(self.cheeks));
        }
        out.push(group(self.eyes));
        out.push(group(self.lids));
        out.push(group(self.brows));
        out.push(group(self.mouth));
        if !self.marks.is_empty() {
            out.push(group(
                self.marks.into_iter().map(|(_, node)| node).collect(),
            ));
        }
        out
    }
}

/// The face in one mood, as groups of items from back to front.
pub(crate) fn face_items(c: &Creature, m: &Mood) -> Vec<Node> {
    face_groups(c, m, FaceDraw::default()).into_items()
}

/// The face in one mood, drawn as `how` says.
pub(crate) fn face_groups(c: &Creature, m: &Mood, how: FaceDraw) -> FaceGroups {
    let f = &c.f;
    let own = &f.own;
    let p = &c.p;
    let t = &c.t;
    let r = f.r;
    let mut cheeks = Vec::new();
    let mut eyes = Vec::new();
    let mut lids = Vec::new();
    let mut brows = Vec::new();
    let mut marks = Vec::new();
    let mut drawn = Vec::new();
    let whites = f.style != "bead" && f.style != "sparkle";
    if let (Some(cheek), true) = (f.cheek, f.cheeks != "none") {
        for s in [1.0, -1.0] {
            let cx = f.dx + s * cheek[0];
            let cy = cheek[1];
            if f.cheeks == "blush" {
                cheeks.push(oval(
                    cx + s * own.cheek_at[0] * r,
                    cy + own.cheek_at[1] * r,
                    r * 0.55 * own.cheek[0],
                    r * 0.33 * own.cheek[1],
                    Style::fill(p.blush, "sp-cheek").op(min(
                        1.0,
                        p.blush_alpha * if m.index == HAPPY { 1.2 } else { 1.0 },
                    )),
                ));
            } else {
                let spots = [[-0.3, 0.0], [0.3, -0.05], [0.0, 0.3]];
                for ([u, v], [du, dv]) in spots.into_iter().zip(own.freckles) {
                    cheeks.push(disc(
                        cx + (u + s * du) * r,
                        cy + (v + dv) * r,
                        1.3,
                        Style::fill(p.deep, "sp-freckle").op(0.55),
                    ));
                }
            }
        }
    }
    let closed = m.lid >= 0.85;
    let arcs = !closed && m.squint >= 0.4 && t.smile_eyes;
    let lid_line_width = if p.dark { 3.8 } else { 3.0 };
    for e in &f.eyes {
        let a = f.rx * e.k * m.eye;
        let b = f.ry * e.k * m.eye;
        let (x, y, side) = (e.x, e.y, e.side);
        let mut one = Vec::new();
        let mut lid = Vec::new();
        // How far the eye is drawn either side of its centre: the white, a
        // bead's pale backing on a dark body, or the bead.
        let reach = if whites {
            1.0
        } else if p.dark {
            1.14
        } else {
            0.9
        };
        drawn.push(EyeDrawn {
            centre: [x, y],
            half_width: a * reach,
            half_height: b * reach,
            open: !closed && !arcs,
        });
        if closed {
            // Shut for the night: one line, curved like a lowered lid.
            lid.push(curve(
                &[
                    pt(x - a, y + b * 0.1),
                    pt(x, y + b * 0.6),
                    pt(x + a, y + b * 0.1),
                ],
                Style::line(p.ink, lid_line_width, "sp-lid-line"),
            ));
        } else if arcs {
            // Eyes squeezed shut by a smile.
            lid.push(curve(
                &[
                    pt(x - a, y + b * 0.3),
                    pt(x, y - b * 0.5),
                    pt(x + a, y + b * 0.3),
                ],
                Style::line(p.ink, lid_line_width, "sp-lid-line"),
            ));
        } else if how.blink {
            // A blink: the open eye shut as one flat line of line-work ink
            // through its centre, as wide as the eye is drawn.
            let ends = [[x - a * reach, y], [x + a * reach, y]];
            let mut style = Style::line(p.ink, lid_line_width, "sp-blink");
            style.cap = Some(StrokeCap::Butt);
            lid.push(path_item(line_path(&ends, false), box_of(ends), style));
        } else {
            // Where it looks. A wonky pair looks two ways at once.
            let mut gx = m.gaze[0] - side * own.look_in;
            let mut gy = m.gaze[1];
            if f.style == "wonky" && side != 0.0 {
                gx = clamp(gx + side * 0.45, -1.0, 1.0);
                gy = clamp(gy - side * 0.3, -1.0, 1.0);
            }
            if whites {
                one.push(oval(
                    x,
                    y,
                    a,
                    b,
                    Style::filled(p.white, p.outline, 1.6, "sp-sclera"),
                ));
                let mut pr =
                    f.pupil * own.pupil * min(a, b) * if m.index == BLOCKED { 0.82 } else { 1.0 };
                let (px, py);
                if f.style == "iris" {
                    let ir = min(a, b) * 0.8 * own.iris;
                    px = x + gx * (a - ir) * 0.9;
                    py = y + gy * (b - ir) * 0.9;
                    one.push(disc(
                        px,
                        py,
                        ir,
                        Style::fill(f.iris.expect("an iris eye has an iris colour"), "sp-iris"),
                    ));
                    pr = ir * 0.56 * own.pupil;
                } else {
                    px = x + gx * (a - pr) * 0.85;
                    py = y + gy * (b - pr) * 0.85;
                }
                one.push(disc(px, py, pr, Style::fill(p.pupil, "sp-pupil")));
                let shine = own.shine_at([pr * 0.32, -pr * 0.36]);
                one.push(disc(
                    px + shine[0],
                    py + shine[1],
                    pr * 0.3 * own.shine,
                    Style::fill(WHITE, "sp-shine").op(0.92),
                ));
            } else {
                // A bead of an eye. On a dark body it gets a pale backing.
                if p.dark {
                    one.push(oval(
                        x,
                        y,
                        a * 1.14,
                        b * 1.14,
                        Style::fill(p.white, "sp-sclera"),
                    ));
                }
                let px = x + gx * a * 0.12;
                let py = y + gy * b * 0.12;
                one.push(oval(
                    px,
                    py,
                    a * 0.9,
                    b * 0.9,
                    Style::fill(p.pupil, "sp-pupil"),
                ));
                let shine = own.shine_at([a * 0.3, -b * 0.34]);
                one.push(disc(
                    px + shine[0],
                    py + shine[1],
                    a * 0.26 * own.shine,
                    Style::fill(WHITE, "sp-shine").op(0.92),
                ));
                if f.style == "sparkle" {
                    let shine = own.shine_at([-a * 0.3, b * 0.32]);
                    one.push(disc(
                        px + shine[0],
                        py + shine[1],
                        a * 0.13 * own.shine,
                        Style::fill(WHITE, "sp-shine").op(0.85),
                    ));
                }
            }
            // The upper lid: the body's own colour over the top of the eye,
            // down to a line that tilts with the mood.
            let cover = max(
                m.lid,
                if f.style == "lidded" {
                    0.26 + own.lid
                } else {
                    0.0
                },
            );
            let grow = if p.dark && !whites { 1.24 } else { 1.1 };
            if cover > 0.02 {
                let o = [x, y - b + 2.0 * b * cover];
                let n = rot(DOWN, -side * m.lid_a * DEG);
                let (poly, _) = clip_half(&ellipse_poly(x, y, a * grow, b * grow, 20), o, n);
                lid.push(polygon(&poly, Style::fill(p.body, "sp-lid")));
                let (_, cut) = clip_half(&ellipse_poly(x, y, a * 1.02, b * 1.02, 20), o, n);
                if cut.len() == 2 {
                    lid.push(curve_v(&cut, Style::line(p.outline, 1.8, "sp-lid-line")));
                }
            }
            // The lower lid, pushed up by a smile.
            if m.squint > 0.05 {
                let o = [x, y + b - 2.0 * b * m.squint * 0.5];
                let (poly, _) = clip_half(&ellipse_poly(x, y, a * grow, b * grow, 20), o, UP);
                lid.push(polygon(&poly, Style::fill(p.body, "sp-lid sp-lid-lower")));
                let (_, cut) = clip_half(&ellipse_poly(x, y, a * 1.02, b * 1.02, 20), o, UP);
                if cut.len() == 2 {
                    lid.push(curve_v(
                        &[cut[0], [x, o[1] - b * 0.14], cut[1]],
                        Style::line(p.outline, 1.6, "sp-lid-line"),
                    ));
                }
            }
        }
        if !one.is_empty() {
            eyes.push(group(one));
        }
        if !lid.is_empty() {
            lids.push(group(lid));
        }
        // Brows. A mood draws its own; otherwise the resting brows show.
        let kind = match m.brows {
            Brows::Rest | Brows::None => {
                if f.brow == "none" {
                    None
                } else {
                    Some(Brows::Rest)
                }
            }
            other => Some(other),
        };
        if let (Some(kind), true) = (kind, e.k >= 0.7) {
            let shape = match kind {
                Brows::Rest | Brows::None => REST_BROW,
                Brows::Focus => [0.3, 0.14, 0.0, 0.0],
                Brows::Raised => [0.74, 0.0, 0.05, 0.2],
                Brows::Knit => [0.36, 0.5, -0.12, 0.0],
                Brows::Worry => [0.5, -0.42, 0.14, 0.04],
            };
            let shape: [f64; 4] = std::array::from_fn(|i| shape[i] + own.brow[i]);
            // A third eye sits between the brows; they stop short of it,
            // clear of its outline.
            let clear = if f.plan == "three" {
                f.rx * 0.6 * m.eye * 1.2 + 2.5
            } else {
                f64::NEG_INFINITY
            };
            // A mood's brows may rise off the head; they come down onto it,
            // but no lower than a little above the eye.
            let room = max(0.0, r * (shape[0] - 0.15));
            let lobes = c.lobes.as_ref().map_or(&[][..], |l| l.quads.as_slice());
            let mut drop = 0.0;
            let brow = |drop: f64| {
                brow_line(
                    x - f.dx,
                    y,
                    a * own.brow_long,
                    b,
                    r,
                    side,
                    shape,
                    clear,
                    drop,
                )
                .map(|p| [p[0] + f.dx, p[1]])
            };
            let mut line = brow(drop);
            while drop < room && !brow_on_body(&c.b, lobes, &line, f.brow) {
                drop = min(room, drop + 1.0);
                line = brow(drop);
            }
            let [pin, pmid, pout] = line;
            if f.brow == "leaf" {
                let l = hyp(pout[0] - pin[0], pout[1] - pin[1]);
                let v = unit(pout[0] - pin[0], pout[1] - pin[1]);
                let mut item = lens(pin, v, l * 1.08, l * 0.2, 0.15);
                *item.style_mut() = Style::filled(p.leaf, p.leaf_dark, 1.1, "sp-brow").round_join();
                brows.push(item);
            } else {
                brows.push(curve_v(
                    &[pin, pmid, pout],
                    Style::line(
                        p.ink,
                        own.brow_weight
                            * if f.brow == "thick" {
                                3.6
                            } else if f.brow == "thin" {
                                2.3
                            } else {
                                3.0
                            },
                        "sp-brow",
                    ),
                ));
            }
        }
    }
    // The mouth.
    let open = opens(f.mouth);
    let kind = match m.mouth {
        MouthMood::Rest => f.mouth,
        MouthMood::Pressed => {
            if t.tongue {
                "tongue"
            } else {
                "pressed"
            }
        }
        MouthMood::Flat => "pressed",
        MouthMood::Grin => {
            if open || !t.smile_eyes {
                "bigopen"
            } else {
                "bigsmile"
            }
        }
        MouthMood::O => "o",
        MouthMood::Grit => {
            if t.grit {
                "grit"
            } else {
                "frown"
            }
        }
        MouthMood::Down => "down",
        MouthMood::Sleep => "sleep",
    };
    let mouth = if how.talk > 0 {
        talking_mouth(c, kind, how.talk)
    } else {
        mouth_items(c, kind, f.mw, r * 0.42, f.my)
    };
    // Mood marks: a bead of sweat, a tear, the letters of sleep.
    let wet = || {
        Style::filled(
            crate::palette::rgb(0xa6dcf2),
            crate::palette::rgb(0x5b9dbd),
            1.0,
            "sp-mark",
        )
        .round_join()
    };
    let drop = BladeForm {
        n: 6,
        peak: 1.8,
        round: 1.0,
        tip: 1.0,
        base: 0.1,
        ..BladeForm::default()
    };
    if m.index == WORKING {
        let b = blade(
            [f.dx + t.side * (f.ex + f.rx + r * 0.5), f.ey - f.ry * 1.25],
            DOWN,
            r * 0.95,
            r * 0.3,
            &drop,
            0.0,
            0.0,
            0.0,
        );
        marks.push((FaceMark::Sweat, shape(&b.out, wet())));
    }
    if m.index == SAD {
        let b = blade(
            [f.dx - t.side * (f.ex + f.rx * 0.35), f.ey + f.ry * 0.9],
            DOWN,
            r * 0.85,
            r * 0.27,
            &drop,
            0.0,
            0.0,
            0.0,
        );
        marks.push((FaceMark::Tear, shape(&b.out, wet())));
    }
    if m.index == SLEEPY {
        let x0 = f.dx + t.side * (c.b.hw(f.ey - f.ry * 2.0) * 0.7 + r * 0.9);
        let y0 = f.ey - f.ry - r * 1.5;
        for [u, v, k] in [[0.0, 0.0, 1.0], [t.side * 0.95, -1.05, 0.68]] {
            let x = x0 + u * r;
            let y = y0 + v * r;
            let z = r * 0.36 * k;
            let pts = [
                ptt(x - z, y - z, 0.0),
                ptt(x + z, y - z, 0.0),
                ptt(x - z, y + z, 0.0),
                ptt(x + z, y + z, 0.0),
            ];
            marks.push((
                FaceMark::Sleep,
                curve(&pts, Style::line(WHITE, 4.6, "sp-mark-halo").op(0.75)),
            ));
            marks.push((
                FaceMark::Sleep,
                curve(&pts, Style::line(p.outline, 2.1, "sp-mark")),
            ));
        }
    }
    FaceGroups {
        cheeks,
        eyes,
        lids,
        brows,
        mouth,
        marks,
        drawn,
    }
}

/// Whether a mouth of `kind` opens when the face is happy.
fn opens(kind: &str) -> bool {
    matches!(kind, "open" | "grin" | "jag" | "o")
}

/// How wide and deep a mouth of `kind` is drawn, in units of the mouth's
/// half-width and depth: how far it reaches either side of the middle, and
/// how far below the line the lips meet on its open shape reaches. A
/// mouth drawn as a line has no open shape, so its depth is 0.
fn mouth_extent(kind: &str) -> (f64, f64) {
    match kind {
        "open" => (1.0, 1.55),
        "bigopen" => (1.15, 2.0),
        "grin" => (1.0, 1.45),
        "grit" => (0.9, 1.1),
        "bigsmile" => (1.15, 0.0),
        "flat" => (0.9, 0.0),
        "pressed" | "tongue" => (0.6, 0.0),
        "frown" => (0.85, 0.0),
        "down" => (0.7, 0.0),
        _ => (1.0, 0.0),
    }
}

/// The outline of the open talking mouth of the face `f`: `half` either side
/// of the mouth's middle and reaching `depth` below the line the lips meet
/// on, its corners a tenth of the mouth's depth unit above that line, one
/// higher than the other where the face's own mouth is crooked.
fn open_outline(f: &Face, half: f64, depth: f64) -> [Pt; 5] {
    let (x0, d, y) = (f.mouth_dx, f.r * 0.42, f.my);
    let inner = half * 0.7 / TALK_HALF;
    let lift = |x: f64| x / f.mw * f.own.mouth_lift * d;
    [
        ptt(x0 - half, y - d * 0.1 + lift(-half), 0.2),
        pt(x0 - inner, y + depth * 0.75 + lift(-inner)),
        pt(x0, y + depth),
        pt(x0 + inner, y + depth * 0.75 + lift(inner)),
        ptt(x0 + half, y - d * 0.1 + lift(half), 0.2),
    ]
}

/// The open talking mouth: the happy mood's open mouth with its tongue,
/// `half` either side of the middle and reaching `depth` below the line the
/// lips meet on.
fn open_mouth(c: &Creature, half: f64, depth: f64) -> Vec<Node> {
    let p = &c.p;
    vec![
        shape(
            &open_outline(&c.f, half, depth),
            Style::filled(
                p.mouth_inside,
                if p.dark { p.mouth } else { p.outline },
                1.5,
                "sp-mouth-inside sp-mouth-talk",
            )
            .round_join(),
        ),
        oval(
            c.f.mouth_dx,
            c.f.my + depth * 0.7,
            half * 0.42,
            depth * 0.2415,
            Style::fill(p.tongue, "sp-tongue"),
        ),
    ]
}

/// The mouth a face draws while it talks, at opening `step` (1 to
/// [`TALK_STEPS`]; anything above draws as the last), in place of the
/// mood's mouth `kind`. The 2D drawing never shows it.
///
/// A round mouth (the o of waiting, the small o of sleep) stays round and
/// grows wider and deeper from its top. Every other mouth becomes the open
/// mouth the happy mood draws, from the mood mouth's own width and depth (a
/// mouth drawn as a line has none) halfway to its widest and deepest at the
/// first opening, three quarters of the way at the second and all the way
/// at the third: each opening at least as wide as the one before and
/// strictly deeper, its corners just above the line the resting mouth is
/// drawn about. Fully open, either reaches as deep as [`talk_depth`] says
/// the body has room for.
fn talking_mouth(c: &Creature, kind: &str, step: u8) -> Vec<Node> {
    let (p, f) = (&c.p, &c.f);
    let (x0, w, d, y) = (f.mouth_dx, f.mw, f.r * 0.42, f.my);
    let deepest = talk_depth(c).unwrap_or(TALK_DEPTHS[0]);
    let k = f64::from(step.clamp(1, TALK_STEPS) + 1) / f64::from(TALK_STEPS + 1);
    let lerp = |from: f64, to: f64| from + (to - from) * k;
    if let Some((rx, ry, top)) = round_mouth(kind) {
        let (rx, ry) = (w * lerp(rx, 0.6), d * lerp(ry, (deepest - top) / 2.0));
        let inside = Style::filled(
            p.mouth_inside,
            if p.dark { p.mouth } else { p.outline },
            1.5,
            "sp-mouth-inside sp-mouth-talk",
        )
        .round_join();
        return vec![oval(x0, y + d * top + ry, rx, ry, inside)];
    }
    let (own_half, own_depth) = mouth_extent(kind);
    let half = w * lerp(own_half, max(own_half, TALK_HALF));
    let depth = d * lerp(own_depth * f.own.mouth_deep, deepest);
    open_mouth(c, half, depth)
}

/// A round mouth's radii, in units of the mouth's half-width and depth,
/// and how far below the lips' line its top lies: the o of waiting and the
/// small o of sleep. `None` for every other mouth.
fn round_mouth(kind: &str) -> Option<(f64, f64, f64)> {
    match kind {
        "o" => Some((0.34, 0.52, 0.5 - 0.52)),
        "sleep" => Some((0.22, 0.3, 0.45 - 0.3)),
        _ => None,
    }
}

/// How deep the deepest mouth is that a mood draws the face with, in units
/// of the mouth's depth: its own, or the happy mood's.
fn mood_depth(c: &Creature) -> f64 {
    let happy = if opens(c.f.mouth) || !c.t.smile_eyes {
        "bigopen"
    } else {
        "bigsmile"
    };
    max(mouth_extent(c.f.mouth).1, mouth_extent(happy).1) * c.f.own.mouth_deep
}

/// How deep the fully open talking mouth is below the line `y` the lips
/// meet on, in units of the mouth's depth: the deepest of
/// [`TALK_DEPTHS`] at which the open mouth and each round one, fully open,
/// lie on the body, at least a unit inside its outline, whatever is welded
/// to it and the lobes of a rosette as they lie at rest. `None` when none
/// does: the mouth cannot open.
pub(crate) fn talk_depth(c: &Creature) -> Option<f64> {
    let f = &c.f;
    let (x0, w, d, y) = (f.mouth_dx, f.mw, f.r * 0.42, f.my);
    let lobes = c.lobes.as_ref().map_or(&[][..], |l| l.quads.as_slice());
    let has = |x: f64, y: f64| {
        inside(&c.b.poly, x, y)
            || c.b.welds.iter().any(|weld| match weld {
                Weld::Disc(disc) => hyp(x - disc[0], y - disc[1]) < disc[2],
                Weld::Axis(_) => false,
            })
            || lobes.iter().any(|q| inside(q, x, y))
    };
    // A grown face's mouth has a depth of its own: talking opens it further
    // than any mood does, and may stop short of the depths above, or one
    // sprout in eight could not talk.
    let depths = if c.version == Version::V4 {
        let least = 1.05 * mood_depth(c);
        let mut depths = TALK_DEPTHS.to_vec();
        depths.extend([1.9, 1.7]);
        depths.iter().map(|&depth| max(depth, least)).collect()
    } else {
        TALK_DEPTHS.to_vec()
    };
    depths.into_iter().find(|&deepest| {
        let open = open_outline(f, w * TALK_HALF, d * deepest);
        let mut outline = crate::geometry::sample_of(&open, true, 8);
        for kind in ["o", "sleep"] {
            let (_, _, top) = round_mouth(kind).expect("a round mouth");
            let (rx, ry) = (w * 0.6, d * (deepest - top) / 2.0);
            outline.extend(ellipse_poly(x0, y + d * top + ry, rx, ry, 24));
        }
        outline.iter().all(|q| {
            has(q[0], q[1])
                && (0..8).all(|k| {
                    let a = TAU * f64::from(k) / 8.0;
                    has(q[0] + cos(a), q[1] + sin(a))
                })
        })
    })
}
