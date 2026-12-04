//! Talking faces: the openings draw the eyes exactly as the face set does,
//! so a renderer may swap between them on any frame, and only the head's
//! face has them.

use std::collections::BTreeMap;

use avatar_3d::model::{
    talk_index, talk_opening, talk_slot, texture_slots, BuildOptions, TextureContent, TALK_FACES,
    TALK_OPENINGS,
};
use avatar_3d::robot::{build_with, face_set, talking_faces};
use avatar_small_robots::layout::Layout;
use avatar_small_robots::{decode, MouthKind, Tech, GENOME_LEN, MOODS};

use crate::cases::{self, Genome};

/// The edge the faces are drawn at.
const PX: u32 = 128;

/// What a genome's face is made of: its mouth kind and its face kind.
fn kinds(genome: &[u8; GENOME_LEN]) -> [String; 2] {
    let c = decode(genome);
    [
        format!("mouth {}", c.mouth.name()),
        format!("face {:?}", c.face),
    ]
}

/// The corpus genomes, then coverage genomes until every mouth kind and
/// the screen, lens and stalk faces have each been met twice.
fn genomes() -> Vec<(String, Genome)> {
    let wanted: Vec<String> = [
        MouthKind::Line,
        MouthKind::Strip,
        MouthKind::Slot,
        MouthKind::Grid,
    ]
    .iter()
    .map(|k| format!("mouth {}", k.name()))
    .chain(
        [Tech::Screen, Tech::Lens, Tech::Stalk]
            .iter()
            .map(|t| format!("face {t:?}")),
    )
    .collect();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let short = |seen: &BTreeMap<String, usize>, k: &String| {
        wanted.contains(k) && seen.get(k).copied().unwrap_or(0) < 2
    };
    let mut out = Vec::new();
    let mut candidates = cases::corpus().into_iter().chain((0..4000).map(|i| {
        (
            format!("coverage-{i}"),
            cases::random_genome(cases::COVERAGE_SEED, i),
        )
    }));
    while wanted.iter().any(|k| short(&seen, k)) {
        let (id, genome) = candidates
            .next()
            .expect("every kind is met in the coverage genomes");
        let ks = kinds(&genome);
        if id.starts_with("coverage-") && !ks.iter().any(|k| short(&seen, k)) {
            continue;
        }
        for k in ks {
            *seen.entry(k).or_default() += 1;
        }
        out.push((id, genome));
    }
    out
}

/// Panics unless the pixels of `a` and `b`, two `PX`-square RGBA8 images,
/// agree inside the ellipse `[cx, cy, rx, ry]`, in pixels.
fn same_in_ellipse(label: &str, a: &[u8], b: &[u8], [cx, cy, rx, ry]: [f64; 4]) {
    let mut inside = 0;
    for y in 0..PX as usize {
        for x in 0..PX as usize {
            let (dx, dy) = ((x as f64 + 0.5 - cx) / rx, (y as f64 + 0.5 - cy) / ry);
            if dx * dx + dy * dy > 1.0 {
                continue;
            }
            inside += 1;
            let i = 4 * (y * PX as usize + x);
            assert_eq!(a[i..i + 4], b[i..i + 4], "{label}: pixel ({x}, {y})");
        }
    }
    assert!(inside > 20, "{label}: an eye covers pixels");
}

#[test]
fn talking_faces_draw_the_eyes_of_the_face_set_pixel_for_pixel() {
    for (id, genome) in genomes() {
        let robot = build_with(&genome, BuildOptions::untextured());
        let layout = Layout::new(&decode(&genome));
        let region = layout.face.region.expect("every robot has a face");
        // Each eye's housing as the face fits it, in texture pixels.
        let scale = f64::from(PX) / f64::from(region.extent);
        let eyes: Vec<[f64; 4]> = layout
            .face
            .eyes
            .iter()
            .map(|e| {
                [
                    (e.centre[0] - region.origin[0]) * scale,
                    (e.centre[1] - region.origin[1]) * scale,
                    e.radii[0] * scale,
                    e.radii[1] * scale,
                ]
            })
            .collect();
        let stalks = decode(&genome).face == Tech::Stalk;
        assert_eq!(eyes.is_empty(), stalks, "{id}: head eyes unless on stalks");
        for mood in MOODS {
            let own = face_set(&genome, mood, PX);
            let talking = talking_faces(&genome, mood, PX);
            assert_eq!(talking.len(), TALK_FACES, "{id} {mood:?}");
            for blinking in [false, true] {
                let head = robot
                    .textures
                    .iter()
                    .position(|t| t.binding.content == TextureContent::Face { mood, blinking })
                    .expect("every mood has a head face");
                let rest = &own.iter().find(|(i, _)| *i == head).expect("drawn").1;
                for opening in 1..TALK_OPENINGS.len() {
                    let k = talk_index(opening, blinking).expect("an opening past the rest");
                    let open = &talking.iter().find(|(i, _)| *i == k).expect("drawn").1;
                    assert_ne!(open, rest, "{id} {mood:?}: the mouth opens");
                    for e in &eyes {
                        let label = format!("{id} {mood:?} blinking {blinking} opening {opening}");
                        same_in_ellipse(&label, open, rest, *e);
                    }
                }
            }
        }
    }
}

#[test]
fn talking_slots_follow_the_textures_and_the_nearest_opening_shows() {
    let (_, genome) = cases::corpus().remove(0);
    let robot = build_with(&genome, BuildOptions::untextured());
    let n = robot.textures.len();
    assert_eq!(texture_slots(&robot), n + TALK_FACES);
    assert_eq!(talk_slot(&robot, 0, false), None);
    assert_eq!(talk_slot(&robot, 1, false), Some(n));
    assert_eq!(talk_slot(&robot, 1, true), Some(n + 1));
    assert_eq!(talk_slot(&robot, 2, false), Some(n + 2));
    assert_eq!(talk_slot(&robot, 2, true), Some(n + 3));
    assert_eq!(talk_slot(&robot, 3, false), None);
    for (level, opening) in [
        (0.0, 0),
        (0.2, 0),
        (0.25, 1),
        (0.5, 1),
        (0.74, 1),
        (0.75, 2),
        (1.0, 2),
    ] {
        assert_eq!(talk_opening(level), opening, "{level}");
    }
}
