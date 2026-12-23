//! Version 4's own checks.

use avatar_svg::wild::GENOME_LEN;

use crate::creature::{creature, Built};
use crate::face_draw::rests_with_brows;
use crate::grow::grown;
use crate::mood::Version;

/// A genome filled from `seed` by a fixed xorshift, the same on every
/// machine.
fn genome(seed: u64) -> Box<[u8; GENOME_LEN]> {
    let mut g = Box::new([0_u8; GENOME_LEN]);
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    for b in g.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *b = (x >> 24) as u8;
    }
    g
}

/// What a creature is made of: every kind and count, and every colour.
fn makeup(c: &Built) -> String {
    let f = &c.face;
    let parts: Vec<_> = c
        .parts
        .iter()
        .map(|p| {
            let layers: Vec<_> = p.layers.iter().map(|l| (l.cls, l.fill)).collect();
            (p.name.clone(), p.kind, layers)
        })
        .collect();
    format!(
        "{:?} {:?} {:?} {:?} {parts:?}",
        (c.b.plan, &c.b.notes, c.coat_kind, &c.surface.notes),
        (f.eye_plan, f.style, f.eyes.len(), f.iris, f.marking),
        (f.mouth_plan, f.p.mouth_fits, f.nose, f.kind, f.teeth),
        (
            rests_with_brows(c),
            f.blush,
            f.whiskers,
            f.freckles.len(),
            f.mole,
            c.p.body
        ),
    )
}

#[test]
fn version_4_keeps_version_3_kinds_counts_and_colours() {
    let mut other = Vec::new();
    for seed in 2000..2300 {
        let bytes = genome(seed);
        let old = makeup(&creature(&bytes[..], None, Version::V3));
        let new = makeup(&grown(&bytes[..], None));
        if old != new {
            other.push(format!("seed {seed}:\n  {old}\n  {new}"));
        }
    }
    assert!(
        other.is_empty(),
        "{} differ:\n{}",
        other.len(),
        other.join("\n")
    );
}

#[test]
#[ignore]
fn debug_ratio() {
    let show = |name: String, b: &[u8]| -> f64 {
        let a = creature(b, None, Version::V3);
        let c = grown(b, None);
        let k = crate::grow::ratio(c.bbox) / crate::grow::ratio(a.bbox);
        let m = crate::grow::ratio(c.b.mass) / crate::grow::ratio(a.b.mass);
        let eye = |x: &Built| {
            if x.face.eye_plan == 1 {
                x.face.p.big
            } else {
                x.face.p.r
            }
        };
        println!(
            "{name} plan {} coat {} outline {k:.2} mass {m:.2} eyes {:.2} -> {:.2} ease {:.1}",
            a.b.plan,
            a.coat_kind,
            eye(&a),
            eye(&c),
            c.ease,
        );
        k
    };
    for n in [
        "0000", "0001", "0002", "0005", "0007", "0009", "0016", "0021", "0022", "0031", "0043",
        "0077",
    ] {
        let hex = std::fs::read_to_string(format!("../../vectors/wild/wild-port-{n}.hex")).unwrap();
        let b: Vec<u8> = (0..GENOME_LEN)
            .map(|i| u8::from_str_radix(&hex.trim()[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        show(n.to_string(), &b);
    }
    let mut all: Vec<f64> = (2000..2300)
        .map(|s| show(format!("seed {s}"), &genome(s)[..]))
        .collect();
    all.sort_by(f64::total_cmp);
    println!(
        "ratio of ratios: {:?}",
        [0, 15, 75, 150, 225, 285, 299].map(|i| all[i])
    );
}

#[test]
#[ignore]
fn debug_head() {
    let hex = std::fs::read_to_string("../../vectors/wild/wild-port-0005.hex").unwrap();
    let b: Vec<u8> = (0..GENOME_LEN)
        .map(|i| u8::from_str_radix(&hex.trim()[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let a = creature(&b, None, Version::V3);
    let c = grown(&b, None);
    println!("bytes {:?} knots {:?}", &b[3088..3105], &b[2432..2457]);
    for x in [&a, &c] {
        let hb = crate::geom::bbox_of(&x.b.head);
        let ob = x.bbox;
        let mut out = vec![x.body_start];
        out.extend(x.body_segs.iter().map(|s| s.end()));
        println!("ct {} ch {} cw {} s {} busy", x.b.ct, x.b.ch, x.b.cw, x.s);
        for i in 0..=20 {
            let t = (f64::from(i) + 0.5) / 21.0;
            let w = |p: &[crate::geom::P], b: [f64; 4]| {
                let y = b[1] + t * (b[3] - b[1]);
                crate::geom::spans_at(p, y)
                    .iter()
                    .map(|s| format!("{:.2}..{:.2}", s[0], s[1]))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            println!(
                "  {t:.2} head {}   outline {}",
                w(&x.b.head, hb),
                w(&out, ob)
            );
        }
    }
}
