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
fn debug_slots() {
    let hex = std::fs::read_to_string("../../vectors/wild/wild-port-0009.hex").unwrap();
    let b: Vec<u8> = (0..GENOME_LEN)
        .map(|i| u8::from_str_radix(&hex.trim()[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    let a = creature(&b, None, Version::V3);
    let c = grown(&b, None);
    for x in [&a, &c] {
        println!(
            "ct {} ch {} cw {} u {} ratio {}",
            x.b.ct,
            x.b.ch,
            x.b.cw,
            x.b.u,
            crate::grow::ratio(x.b.mass)
        );
        for s in &x.b.slots {
            println!(
                "  {} d {:?} len {} near {} shows {}",
                s.drawn, s.d, s.e.len, s.near, s.shows
            );
        }
        for p in &x.parts {
            println!(
                "  {} {} root {:?} box {:?}",
                p.name,
                p.kind,
                p.root,
                crate::geom::bbox_of(&crate::parts::part_points(p))
            );
        }
    }
}
