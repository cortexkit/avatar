use crate::{
    animal::{tone, Crest, EarShape, Ears},
    decode::{Creature, Rare},
    genes::lim,
    geom::{lerp, reflect, rot, Point},
    tone::{Scale, Tone},
};

pub(crate) struct EarFacet {
    pub points: Vec<Point>,
    pub tones: [Tone; 2],
    pub inner: bool,
}

fn facet(points: Vec<Point>, left: f64, right: f64) -> EarFacet {
    EarFacet {
        points,
        tones: [tone(Scale::Fur, left), tone(Scale::Fur, right)],
        inner: false,
    }
}

fn inside(points: Vec<Point>) -> EarFacet {
    EarFacet {
        points,
        tones: [tone(Scale::Ink, 1.0), tone(Scale::Ink, 0.0)],
        inner: true,
    }
}

fn tenth_key(v: f64) -> (bool, i32) {
    let scaled = v.abs() * 10.0;
    let mut rounded = scaled.round() as i32;
    // Compare the exact binary coordinate with the halfway value before rounding.
    // A multiple of 0.25 is exact; other halfway values need the product error.
    if scaled == f64::from(rounded) - 0.5 {
        let twice = v.abs() * 2.0;
        let eight = v.abs() * 8.0;
        if twice - (scaled - eight) < 0.0 {
            rounded -= 1;
        }
    }
    (v < 0.0, rounded)
}

pub(crate) fn facets(p: &Creature<'_>, e: &Ears, side: usize) -> (Vec<EarFacet>, f64) {
    let g = &p.ear;
    let w = lim(e.width, g.width);
    let h = lim(e.height, g.height);
    let lean = lim(e.lean, g.lean);
    let turn = lim(
        e.turn,
        if e.one.is_some() && side == 1 {
            g.lean
        } else {
            g.turn
        },
    );
    let hole = g.hole;
    let mut seen = Vec::new();
    // Give all faces at a shared ear corner the same two genes.
    let mut jitter = |[x, y]: Point, amount| {
        let key = (tenth_key(x), tenth_key(y));
        let i = seen.iter().position(|id| *id == key).unwrap_or_else(|| {
            seen.push(key);
            seen.len() - 1
        });
        [
            x + p.ear_corner(side, i * 2 % 64) * amount,
            y + p.ear_corner(side, (i * 2 + 1) % 64) * amount,
        ]
    };
    if let Some(planes) = e.planes {
        let out = planes
            .iter()
            .map(|q| EarFacet {
                points: q
                    .points()
                    .map(|[x, y]| {
                        jitter(
                            [x * w + lean * (-y).max(0.0), y * h],
                            if q.inner { 1.6 } else { 2.6 },
                        )
                    })
                    .collect(),
                tones: q.tones(),
                inner: q.inner,
            })
            .collect();
        return (out, turn);
    }

    let folded = e.shape == EarShape::Point && g.fold < e.fold;
    let mut out = if folded {
        let f = g.fold / e.fold;
        let a = [-w / 2.0, 6.0];
        let t = [lean, -h];
        let b = [w / 2.0, 10.0];
        let y = -h * (0.78 - 0.26 * f);
        let u = (y - 6.0) / (-h - 6.0);
        let v = (y - 10.0) / (-h - 10.0);
        let l = jitter([a[0] + (t[0] - a[0]) * u, y], 2.0);
        let r = jitter([b[0] + (t[0] - b[0]) * v, y + 3.0], 2.0);
        let t = jitter(t, 2.0);
        let m = reflect(t, l, r);
        let tip = [
            t[0] * 0.74 + m[0] * 0.26 - w * 0.1,
            t[1] * 0.74 + m[1] * 0.26,
        ];
        let a = jitter(a, 3.2);
        let b = jitter(b, 3.2);
        vec![
            facet(vec![a, l, r, b], 1.0, 2.0),
            inside(vec![
                [w * hole * 0.2 - w * 0.08, 6.0],
                [(l[0] + r[0]) / 2.0, y * 0.86],
                [w * 0.27, 7.0],
            ]),
            facet(vec![l, r, tip], 2.0, 3.0),
        ]
    } else {
        let (base, lit, inner, inner_jitter) = match e.shape {
            EarShape::Point => {
                let a = [-w / 2.0, 6.0];
                let t = [lean, -h];
                (
                    vec![a, t, [w / 2.0, 10.0]],
                    vec![a, t, [-w * 0.2, 2.0]],
                    vec![
                        [-w * 0.18, 2.0],
                        [lean + w * 0.05, -h * (0.58 + 0.2 * hole)],
                        [w * 0.28, 6.0],
                    ],
                    2.0,
                )
            }
            EarShape::Round => {
                let a = [-w * 0.42, 8.0];
                let b = [-w * 0.5, -h * 0.5];
                let c = [-w * 0.24, -h];
                let z = 0.85 + 0.3 * hole;
                (
                    vec![
                        a,
                        b,
                        c,
                        [w * 0.24, -h],
                        [w * 0.5, -h * 0.5],
                        [w * 0.42, 8.0],
                    ],
                    vec![a, b, c, [-w * 0.2, -h * 0.4]],
                    vec![
                        [-w * 0.2 * z, 4.0],
                        [-w * 0.26 * z, -h * 0.44],
                        [0.0, -h * 0.74],
                        [w * 0.26 * z, -h * 0.44],
                        [w * 0.2 * z, 4.0],
                    ],
                    1.6,
                )
            }
            EarShape::Leaf => {
                let a = [-w * 0.34, 8.0];
                let b = [-w * 0.5, -h * 0.55];
                let c = [-w * 0.05, -h];
                let z = 0.8 + 0.36 * hole;
                (
                    vec![a, b, c, [w * 0.44, -h * 0.58], [w * 0.34, 8.0]],
                    vec![a, b, c, [-w * 0.2, -h * 0.5]],
                    vec![
                        [-w * 0.12 * z, 2.0],
                        [-w * 0.2 * z, -h * 0.5],
                        [0.0, -h * 0.8],
                        [w * 0.24 * z, -h * 0.54],
                        [w * 0.18 * z, 2.0],
                    ],
                    1.6,
                )
            }
        };
        vec![
            facet(base.into_iter().map(|q| jitter(q, 3.2)).collect(), 1.0, 2.0),
            facet(lit.into_iter().map(|q| jitter(q, 3.2)).collect(), 0.0, 1.0),
            inside(inner.into_iter().map(|q| jitter(q, inner_jitter)).collect()),
        ]
    };
    if p.rare_on(Rare::Notch, side) && !folded {
        let i = usize::from(e.shape != EarShape::Point);
        let [a, b] = [out[0].points[i], out[0].points[i + 1]];
        let mut cut = [0.36, 0.5, 0.64].map(|t| lerp(a, b, t));
        cut[1][0] += w * (0.2 + 0.08 * p.rare_size);
        cut[1][1] += h * 0.05;
        for plane in &mut out[..2] {
            plane.points.splice(i + 1..i + 1, cut);
        }
    }
    (out, turn)
}

pub(crate) fn crest<'a>(
    p: &'a Creature<'_>,
    k: &'a Crest,
) -> impl Iterator<Item = ([Point; 5], Tone, f64)> + 'a {
    let e = &p.ear;
    let [min, max] = k.blades;
    let n = min + (e.fold * ((max - min) as f64 + 0.99)) as usize;
    let [x, y0] = k.at;
    let left = |i| p.ear_corner(0, i);
    let right = |i| p.ear_corner(1, i);
    (0..n).map(move |i| {
        let t = if n > 1 {
            i as f64 / (n - 1) as f64 * 2.0 - 1.0
        } else {
            0.0
        };
        let a = t * lim(k.spread, e.turn) + k.tilt + (e.lean - 0.5) * 24.0 + left(i) * 5.0;
        let h = lim(k.length, e.height) * (1.0 - 0.24 * t * t) * (1.0 + left(i + 8) * 0.14);
        let w = lim(k.width, e.width) * (1.0 + left(i + 16) * 0.14);
        let y = 0.7 + right(i) * 0.08;
        let z = 0.55 + right(i + 8) * 0.08;
        let points = [
            [x - w * 0.4, y0],
            [x - w * 0.5, y0 - h * y],
            [x + w * (0.02 + 0.12 * right(i + 16)), y0 - h],
            [x + w * 0.45, y0 - h * z],
            [x + w * 0.4, y0],
        ];
        let step = (i as f64 * 3.0 / (n - 1).max(1) as f64).min(3.0);
        (points.map(rot(a, [x, y0 + 6.0])), tone(k.scale, step), a)
    })
}
