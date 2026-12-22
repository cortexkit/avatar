//! Grown ears. Each kind's outline is a row of points round the ear; genes
//! move each point in or out from the ear's middle, and set the ear's size
//! (from half to one and a half times version 3's), its height on the head,
//! its tilt, how far it stands out and the curl drawn in it. The two ears
//! are the same, except on a head whose one ear sits higher: that ear grows
//! its own outline and tilt.

use super::Grow;
use crate::genes::grown::EARS;
use crate::geom::{cos, lerp, min, pt, sin, Pt, DEG};
use crate::head::{EarShape, Ears, Head};

/// The genes one ear's shape grows by.
#[derive(Clone, Copy, Debug)]
pub struct EarGenes {
    /// How far each point round the ear moves out (positive) or in, as a
    /// share of its distance from the ear's middle.
    points: [f64; 6],
    /// How far the ear turns about its root, in degrees: positive tips its
    /// top outwards.
    tilt: f64,
    /// The curl's size, as a factor, and how far it moves up or down.
    curl: f64,
    curl_y: f64,
}

fn genes_at(gr: &Grow, o: usize) -> EarGenes {
    let mut points = [0.0; 6];
    for (i, p) in points.iter_mut().enumerate() {
        *p = 0.24 * gr.signed(o + i);
    }
    EarGenes {
        points,
        tilt: 16.0 * gr.signed(o + 6),
        curl: lerp(0.72, 1.3, gr.unit(o + 7)),
        curl_y: gr.signed(o + 8),
    }
}

/// Grows version 3's ears on head `hd`: their size, how far they stand out
/// and how high they sit.
pub fn grow_ears(gr: &Grow, e: &mut Ears, hd: &Head) {
    let o = EARS;
    let size = lerp(0.5, 1.5, gr.unit(o));
    let stand = lerp(0.78, 1.3, gr.unit(o + 1));
    let height = 0.12 * gr.signed(o + 5);
    let v3_eh = e.eh;
    // The largest ears are kept from reaching earmuffs: never more than a
    // third of the head high, nor further out than a sixth of its height.
    e.eh = min(e.eh * size, hd.h * 0.34);
    e.ew = min(e.ew * size * stand, hd.h * 0.17);
    e.yc += (e.eh - v3_eh) * 0.2 + height * v3_eh;
}

/// The two ears' shapes, grown: left, then right.
pub fn grow_shapes(gr: &Grow, e: &Ears, hd: &Head) -> [EarShape; 2] {
    let same = genes_at(gr, EARS + 8);
    let odd = genes_at(gr, EARS + 20);
    [-1.0, 1.0].map(|sd| {
        let eg = if e.odd == sd { &odd } else { &same };
        grow_shape(e.shape(hd, sd), e, hd, sd, eg)
    })
}

/// One ear's version 3 outline `s` on side `sd`, grown by `eg`.
fn grow_shape(mut s: EarShape, e: &Ears, hd: &Head, sd: f64, eg: &EarGenes) -> EarShape {
    let y0 = e.yc + if e.odd == sd { -hd.h * 0.022 } else { 0.0 };
    let x0 = hd.hw(y0);
    // The middle of the ear, and the middle of its root, on its own side.
    let c = pt(sd * (x0 + e.ew * 0.45), y0);
    let root = pt(sd * x0, y0);
    let (cs, sn) = (cos(sd * eg.tilt * DEG), sin(sd * eg.tilt * DEG));
    let turn = |p: Pt| {
        let (dx, dy) = (p.x - root.x, p.y - root.y);
        // Turning the right ear clockwise tips its top outwards.
        pt(root.x + dx * cs - dy * sn, root.y + dx * sn + dy * cs).with_sharp(p.sharp)
    };
    // The points round the outside: all but the two roots and the point
    // that closes the shape inside the head.
    let n = s.pts.len();
    for (i, p) in s.pts.iter_mut().enumerate().take(n - 2).skip(1) {
        let k = 1.0 + eg.points[(i - 1) % 6];
        let q = pt(c.x + (p.x - c.x) * k, c.y + (p.y - c.y) * k).with_sharp(p.sharp);
        *p = turn(q);
    }
    if let Some(curl) = &mut s.curl {
        for p in curl.iter_mut() {
            let q = pt(
                c.x + (p.x - c.x) * eg.curl,
                c.y + (p.y - c.y) * eg.curl + eg.curl_y * 0.1 * e.eh,
            );
            *p = turn(q);
        }
    }
    s
}
