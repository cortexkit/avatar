//! Where the lines and spots a face collects with age lie: the lines across
//! the forehead, the folds from the nose past the mouth, the bags under the
//! eyes, the crow's feet, the frown, the hollows under the cheekbones, the
//! marks on the chin, the freckles and a mole. Version 3 works them out
//! when it draws; version 4 works them out when it decodes the head, and
//! moves each by genes of its own.

use crate::creature::Creature;
use crate::geom::{lerp, min, pt, Pt};

/// One line of age: drawn through `pts`, `w` times the pen's width, after
/// the feature it belongs to moves sideways by `dx` on a lopsided head.
#[derive(Clone, Debug)]
pub struct AgeLine {
    pub dx: f64,
    pub pts: Vec<Pt>,
    pub w: f64,
    /// What the line is, for the genes that grow it.
    pub what: LineKind,
}

/// The lines and spots of a grown head, worked out when it is decoded.
#[derive(Clone, Debug)]
pub struct GrownMarks {
    pub lines: Vec<AgeLine>,
    pub freckles: Vec<Pt>,
    pub mole: Option<(Pt, f64)>,
    /// How far the blush on the cheeks moves out and down, and how much
    /// larger it is, as a factor.
    pub blush: [f64; 3],
}

/// The lines of age.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Forehead,
    Fold,
    Bag,
    Crow,
    Frown,
    Gaunt,
    Chin,
}

/// The lines of age of head `c`, in the order they are drawn.
pub fn age_lines(c: &Creature) -> Vec<AgeLine> {
    let k = &c.marks;
    let e = &c.eyes;
    let b = &c.brows;
    let m = &c.mouth;
    let f = &c.face;
    let hd = &c.head;
    let sz = hd.size;
    let sh = f.shift;
    let mut out = Vec::new();
    let mut add = |dx: f64, pts: Vec<Pt>, w: f64, what: LineKind| {
        out.push(AgeLine { dx, pts, w, what });
    };
    for i in 0..k.brow {
        let i = f64::from(i);
        let y = b.y - b.w / 2.0 - 6.0 - 5.6 * i;
        let l = e.x + e.a * 0.4 - i * 3.5;
        add(
            sh.forehead,
            vec![pt(-l, y + 1.2), pt(0.0, y - 0.7), pt(l, y + 1.2)],
            0.62,
            LineKind::Forehead,
        );
    }
    for s in [-1.0, 1.0] {
        let inside = |x: f64, y: f64| pt(s * min(x, hd.hw(y) - 3.5), y);
        if k.fold != 0 {
            let mut pts = vec![
                inside(c.nose.w * 0.9 + 3.6, f.nose_y - 1.5),
                inside((m.w + 5.5) * 0.86, lerp(f.nose_y, m.y, 0.55)),
                inside(m.w + 6.0, m.y - 2.5),
            ];
            if k.fold > 1 {
                pts.push(inside(m.w + 5.0, m.y + 5.0));
            }
            add(sh.mouth, pts, 0.62, LineKind::Fold);
        }
        if k.bag != 0 {
            let y = e.y + e.bl + 3.4;
            add(
                sh.eyes,
                vec![
                    pt(s * (e.x - e.a * 0.72), y - 0.6),
                    pt(s * e.x, y + 1.7),
                    pt(s * (e.x + e.a * 0.78), y - 0.8),
                ],
                0.62,
                LineKind::Bag,
            );
            if k.bag > 1 {
                add(
                    sh.eyes,
                    vec![
                        pt(s * (e.x - e.a * 0.4), y + 3.0),
                        pt(s * (e.x + e.a * 0.08), y + 4.4),
                        pt(s * (e.x + e.a * 0.56), y + 2.8),
                    ],
                    0.62,
                    LineKind::Bag,
                );
            }
        }
        let x0 = e.x + e.a + 2.8;
        if k.crow && x0 + 6.6 <= hd.hw(e.y) - 2.0 {
            add(
                sh.eyes,
                vec![pt(s * x0, e.y - 0.9), pt(s * (x0 + 6.0), e.y - 3.7)],
                0.62,
                LineKind::Crow,
            );
            add(
                sh.eyes,
                vec![pt(s * (x0 + 0.4), e.y + 1.6), pt(s * (x0 + 6.2), e.y + 2.7)],
                0.62,
                LineKind::Crow,
            );
        }
        if k.frown {
            add(
                sh.brows,
                vec![pt(s * 2.7, b.y - 1.5), pt(s * 3.4, b.y + 5.5)],
                0.62,
                LineKind::Frown,
            );
        }
        if k.gaunt {
            let y = lerp(e.y + e.bl, m.y, 0.42);
            let x = hd.hw(y) - 5.5;
            add(
                sh.cheeks,
                vec![pt(s * x, y - 3.0), pt(s * (x - 8.5), y + 6.5)],
                0.62,
                LineKind::Gaunt,
            );
        }
    }
    if k.chin == 1 {
        add(
            sh.chin,
            vec![pt(0.0, -10.5 * sz), pt(0.5, -4.5 * sz)],
            0.7,
            LineKind::Chin,
        );
    }
    if k.chin == 2 {
        add(
            sh.chin,
            vec![
                pt(-8.5 * sz, -9.5 * sz),
                pt(0.0, -7.0 * sz),
                pt(8.5 * sz, -9.5 * sz),
            ],
            0.62,
            LineKind::Chin,
        );
    }
    out
}

/// Where the blush on each cheek is centred, at height `cy` and `cx` from
/// the middle of the face, with its radii.
pub fn cheek_place(c: &Creature) -> (f64, f64, f64, f64) {
    let e = &c.eyes;
    let sz = c.head.size;
    let cy = lerp(e.y + e.bl, c.mouth.y, 0.42);
    let rx = 10.5 * sz;
    let ry = 6.8 * sz;
    let cx = min(e.x + e.a * 0.35, c.head.hw(cy) - rx - 3.0);
    (cx, cy, rx, ry)
}

/// Where the freckles are, seven on each cheek, left cheek first.
pub fn freckle_spots(c: &Creature) -> Vec<Pt> {
    let sz = c.head.size;
    let (cx, cy, _, _) = cheek_place(c);
    let mut spots = Vec::with_capacity(14);
    for s in [-1.0, 1.0] {
        for f in [
            [-9.0, 0.0],
            [-4.5, -3.0],
            [0.0, 1.2],
            [4.5, -2.4],
            [9.0, 0.6],
            [-2.4, 4.2],
            [3.4, 3.6],
        ] {
            spots.push(pt(s * (cx + f[0] * sz * 0.9), cy - 2.0 + f[1] * sz * 0.9));
        }
    }
    spots
}

/// Where the mole is, and how far it moves sideways on a lopsided head, or
/// `None` for a face without one.
pub fn mole_spot(c: &Creature) -> Option<(Pt, f64)> {
    let k = &c.marks;
    if k.mole < 0 {
        return None;
    }
    let e = &c.eyes;
    let m = &c.mouth;
    let sh = c.face.shift;
    Some(
        [
            (pt(m.w + 5.5, m.y - 7.0), sh.mouth),
            (pt(-(m.w + 5.5), m.y - 7.0), sh.mouth),
            (pt(e.x + 3.0, lerp(e.y + e.bl, m.y, 0.45)), sh.cheeks),
        ][k.mole as usize],
    )
}
