//! The grid view against the sprites it describes, over the twelve
//! reference genomes and the genome derived from each, at versions 1, 2 and 4.
//!
//! The reference genomes are the version 1 rows of `vectors/wild/corpus.tsv`.
//! Each one's derived genome, `<id>-flip`, differs from it only in bit 0 of
//! byte 16,002, so version 2 draws each pair in both colour schemes. Every
//! genome is read from its committed `.hex` file in `vectors/wild/`.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_pixel_critters::{
    decode, decode_v2, decode_v4, render_tree, render_tree_v2, render_tree_v4, CellRole, Creature,
    EyePlan, FaceFeature, Grid, PartKind, Slot, GENOME_LEN, GRID_CELLS, TALK_STEPS,
};
use avatar_svg::{Mood, Paint, RenderTree, Rgb, Shape};

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BIT_BYTE: usize = 16_002;

const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

/// Cells in the grid.
const AREA: usize = (GRID_CELLS * GRID_CELLS) as usize;

fn wild_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/wild")
}

/// The genome committed as `vectors/wild/<id>.hex`.
fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = wild_directory().join(format!("{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(hex.len(), 2 * GENOME_LEN, "{id} genome length");
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
            .unwrap_or_else(|e| panic!("{id} genome hex: {e}"));
    }
    genome
}

/// Each reference genome followed by its derived genome, by project id.
fn reference_and_derived_genomes() -> Vec<(String, Box<[u8; GENOME_LEN]>)> {
    let path = wild_directory().join("corpus.tsv");
    let corpus =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut genomes = Vec::new();
    for line in corpus.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, _moods, version] = fields[..] else {
            panic!("corpus row is not project_id, moods and version: {line:?}")
        };
        if version != "1" {
            continue;
        }
        let derived_id = format!("{id}-flip");
        genomes.push((id.to_owned(), read_genome(id)));
        genomes.push((derived_id.clone(), read_genome(&derived_id)));
    }
    assert_eq!(
        genomes.len(),
        24,
        "twelve reference and twelve derived genomes"
    );
    genomes
}

/// A version's creature and its trees.
#[derive(Clone, Copy)]
struct Version {
    name: &'static str,
    decode: fn(&[u8; GENOME_LEN]) -> Creature,
    tree: fn(&[u8; GENOME_LEN], Mood) -> RenderTree,
}

const VERSIONS: [Version; 3] = [
    Version {
        name: "v1",
        decode,
        tree: render_tree,
    },
    Version {
        name: "v2",
        decode: decode_v2,
        tree: render_tree_v2,
    },
    Version {
        name: "v4",
        decode: decode_v4,
        tree: render_tree_v4,
    },
];

/// Runs `check` on each reference and derived genome at each version, each
/// genome on a thread of its own, and panics if any check panicked.
fn each_row(check: impl Fn(&str, &[u8; GENOME_LEN], Version) + Sync) {
    let genomes = reference_and_derived_genomes();
    let check = &check;
    std::thread::scope(|scope| {
        for (id, genome) in &genomes {
            scope.spawn(move || {
                for version in VERSIONS {
                    check(id, genome, version);
                }
            });
        }
    });
}

/// The cells a pixel-grid tree paints, row by row: the colour of the last
/// rectangle drawn over each cell.
fn painted(tree: &RenderTree) -> Vec<Option<Rgb>> {
    assert_eq!(tree.pixel_grid, Some(GRID_CELLS));
    let mut cells = vec![None; AREA];
    for primitive in &tree.primitives {
        let Shape::Rect { x, y, w, h } = primitive.shape else {
            panic!("a pixel critter draws rectangles");
        };
        let Paint::Solid { color } = primitive.paint else {
            panic!("a pixel critter paints flat colours");
        };
        for cy in y / 100..(y + h) / 100 {
            for cx in x / 100..(x + w) / 100 {
                cells[(cy * i64::from(GRID_CELLS) + cx) as usize] = Some(color);
            }
        }
    }
    cells
}

/// The neutral face layer as drawn.
fn neutral_face(grid: &Grid) -> avatar_pixel_critters::FaceLayer {
    grid.face_layer(Mood::Neutral, false, 0)
        .expect("step 0 is drawn")
}

/// The grid is the neutral sprite: its colours are the sprite's cells,
/// owners cover exactly the cells the sprite paints and lie in their own
/// masks, front slots give the face-free colours back, and the neutral
/// face drawn over the face-free colours is the sprite again.
#[test]
fn the_grid_is_the_neutral_sprite_cell_by_cell() {
    each_row(|id, genome, version| {
        let row = format!("{id} {}", version.name);
        let grid = (version.decode)(genome).grid();
        let sprite = painted(&(version.tree)(genome, Mood::Neutral));
        let colours: Vec<Option<Rgb>> = grid.cells().iter().map(|c| c.colour).collect();
        assert_eq!(colours, sprite, "{row}: colours");
        assert_eq!(
            grid.composite(&neutral_face(&grid)),
            sprite,
            "{row}: the neutral face over the face-free colours"
        );
        let parts = grid.parts();
        for (p, cell) in grid.cells().iter().enumerate() {
            let at = format!("{row} cell ({}, {})", p % 24, p / 24);
            assert_eq!(cell.owner.is_some(), cell.colour.is_some(), "{at}: owner");
            assert_eq!(cell.owner.is_some(), cell.face_free.is_some(), "{at}");
            assert_eq!(cell.owner.is_some(), cell.front.is_some(), "{at}");
            assert_eq!(cell.owner.is_some(), cell.role.is_some(), "{at}");
            if let Some(owner) = cell.owner {
                assert!(parts[owner].mask[p], "{at}: in its owner's mask");
                let front = cell.front.expect("an owned cell has a front slot");
                assert_eq!(
                    Some(grid.palette().slot_colour(front)),
                    cell.face_free,
                    "{at}: front slot"
                );
                // The role agrees with the slot where the face leaves the
                // cell alone.
                match cell.role {
                    Some(CellRole::Outline) => assert!(
                        matches!(front, Slot::OutlineDark | Slot::OutlineLit),
                        "{at}: {front:?}"
                    ),
                    Some(CellRole::Seam) => assert!(
                        matches!(front, Slot::Seam | Slot::OutlineDark),
                        "{at}: {front:?}"
                    ),
                    Some(CellRole::Body) => {
                        assert!(matches!(front, Slot::Ramp { .. }), "{at}: {front:?}")
                    }
                    _ => {}
                }
            }
        }
        for (i, part) in parts.iter().enumerate() {
            assert!(part.mask.contains(&true), "{row} {}: cells", part.name);
            for p in 0..AREA {
                assert_eq!(
                    part.surface[p].is_some(),
                    part.mask[p],
                    "{row} {}: a surface slot on each mask cell",
                    part.name
                );
            }
            // Hosts lead down to the lobe the creature stands on.
            let mut host = part.host;
            let mut steps = 0;
            while let Some(h) = host {
                assert!(h != i && steps < parts.len(), "{row} {}: hosts", part.name);
                host = parts[h].host;
                steps += 1;
            }
        }
        let host = &parts[grid.face_host()];
        assert!(
            matches!(host.kind, PartKind::Body | PartKind::Head),
            "{row}: the face host is {:?}",
            host.kind
        );
    });
}

/// With bit 0 of byte 16,002 clear, version 2's grid is version 1's: the
/// same cells, parts, poses, footprint and face layers.
#[test]
fn version_2_with_the_scheme_bit_clear_has_version_1_s_grid() {
    each_row(|id, genome, version| {
        if version.name != "v1" || genome[SCHEME_BIT_BYTE] & 1 != 0 {
            return;
        }
        let (v1, v2) = (decode(genome).grid(), decode_v2(genome).grid());
        assert_eq!(v1.cells(), v2.cells(), "{id}: cells");
        assert_eq!(v1.parts(), v2.parts(), "{id}: parts");
        assert_eq!(v1.footprint(), v2.footprint(), "{id}: footprint");
        for mood in MOODS {
            assert_eq!(v1.pose(mood), v2.pose(mood), "{id} {mood:?}: pose");
            assert_eq!(
                v1.outside_footprint(mood),
                v2.outside_footprint(mood),
                "{id} {mood:?}"
            );
            for blinking in [false, true] {
                for step in 0..=TALK_STEPS {
                    assert_eq!(
                        v1.face_layer(mood, blinking, step),
                        v2.face_layer(mood, blinking, step),
                        "{id} {mood:?} blinking {blinking} step {step}"
                    );
                }
            }
        }
    });
}

/// The footprint is what the face layers paint on the face hosts, for the
/// row's own scheme, and every mood's cells outside it are counted. The
/// counts are printed: they are the face cells a 3D creature leaves out.
#[test]
fn the_footprint_holds_the_face_on_its_hosts_and_counts_the_rest() {
    each_row(|id, genome, version| {
        let row = format!("{id} {}", version.name);
        let grid = (version.decode)(genome).grid();
        let hosts = grid.face_hosts();
        let on_hosts: Vec<bool> = (0..AREA)
            .map(|p| hosts.iter().any(|&h| grid.parts()[h].mask[p]))
            .collect();
        let mut union = vec![false; AREA];
        let mut counts = Vec::new();
        for mood in MOODS {
            let mut painted = vec![false; AREA];
            for blinking in [false, true] {
                for step in 0..=TALK_STEPS {
                    let layer = grid.face_layer(mood, blinking, step).expect("drawn");
                    for (p, cell) in layer.cells().iter().enumerate() {
                        painted[p] |= cell.is_some();
                    }
                }
            }
            let outside = (0..AREA)
                .filter(|&p| painted[p] && !(on_hosts[p] && grid.footprint()[p]))
                .count();
            assert_eq!(grid.outside_footprint(mood), outside, "{row} {mood:?}");
            counts.push(format!("{mood:?} {outside}"));
            for p in 0..AREA {
                union[p] |= painted[p] && on_hosts[p];
            }
            assert!(
                grid.face_layer(mood, false, TALK_STEPS + 1).is_none(),
                "{row} {mood:?}: no step past the last"
            );
        }
        assert_eq!(grid.footprint(), union, "{row}: footprint");
        println!(
            "{row}: face cells outside the footprint: {}",
            counts.join(", ")
        );
    });
}

/// Rows of the corpus, by genome, version and mood, whose mouth has room to
/// grow neither a row deeper nor a cell wider at talking step 2, so that
/// step 2 draws step 1 again. None does.
const NEITHER_GROWTH_FITS: &[(&str, &str, Mood)] = &[];

/// Blinking changes only eye cells. Talking step 1 differs from the face as
/// drawn, and step 2 from step 1 except where the mouth has room to grow
/// neither way, blinking or not.
#[test]
fn faces_blink_only_in_their_eyes_and_open_their_mouths_to_talk() {
    assert_eq!(TALK_STEPS, 2, "the steps checked are all there are");
    each_row(|id, genome, version| {
        let grid = (version.decode)(genome).grid();
        for mood in MOODS {
            let row = format!("{id} {} {mood:?}", version.name);
            for step in 0..=TALK_STEPS {
                let open = grid.face_layer(mood, false, step).expect("drawn");
                let shut = grid.face_layer(mood, true, step).expect("drawn");
                for (p, (a, b)) in open.cells().iter().zip(shut.cells()).enumerate() {
                    if a == b {
                        continue;
                    }
                    let eye = |c: &Option<avatar_pixel_critters::FaceCell>| {
                        c.is_some_and(|c| matches!(c.feature, FaceFeature::Eye | FaceFeature::Lid))
                    };
                    assert!(
                        eye(a) || eye(b),
                        "{row} step {step}: the blink changes cell ({}, {}) from {a:?} to {b:?}",
                        p % 24,
                        p / 24
                    );
                }
            }
            for blinking in [false, true] {
                let step = |s: u8| grid.face_layer(mood, blinking, s).expect("drawn");
                assert_ne!(step(1), step(0), "{row} blinking {blinking}: step 1");
                let named = NEITHER_GROWTH_FITS
                    .iter()
                    .any(|&(g, v, m)| g == id && v == version.name && m == mood);
                assert_eq!(
                    step(2) == step(1),
                    named,
                    "{row} blinking {blinking}: step 2 draws step 1 again"
                );
            }
        }
    });
}

/// A seeded critter whose yawn fills the one row of skin its mouth has: its
/// first talking step widens the yawn to four cells, and step 2 has room
/// neither below nor beside it, so it draws step 1 again.
#[test]
fn a_mouth_with_no_room_to_grow_keeps_its_last_step() {
    let grid = decode(&seeded(282)).grid();
    let step = |s: u8| grid.face_layer(Mood::Sleepy, false, s).expect("drawn");
    let mouth = |s: u8| -> Vec<usize> {
        (0..AREA)
            .filter(|&p| step(s).cells()[p].is_some_and(|c| c.feature == FaceFeature::Mouth))
            .collect()
    };
    let (rest, first) = (mouth(0), mouth(1));
    assert_eq!(rest.len(), 2, "the yawn shows two cells: {rest:?}");
    assert_eq!(first.len(), 4, "step 1 widens it: {first:?}");
    assert!(
        first.iter().all(|&p| p / 24 == rest[0] / 24),
        "in the yawn's own row"
    );
    assert_eq!(step(2), step(1));
}

/// A genome of bytes from a fixed seed (SplitMix64).
fn seeded(seed: u64) -> Box<[u8; GENOME_LEN]> {
    let mut state = seed;
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for chunk in genome.chunks_mut(8) {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        chunk.copy_from_slice(&z.to_le_bytes()[..chunk.len()]);
    }
    genome
}

/// The first seeded genome whose eyes are laid out as `plan`, with the
/// scheme bit as `scheme_bit`.
fn eye_plan_fixture(plan: EyePlan, scheme_bit: u8) -> Box<[u8; GENOME_LEN]> {
    (0..10_000)
        .map(seeded)
        .find(|genome| decode(genome).genes.face.plan == plan)
        .map(|mut genome| {
            genome[SCHEME_BIT_BYTE] = (genome[SCHEME_BIT_BYTE] & !1) | scheme_bit;
            genome
        })
        .unwrap_or_else(|| panic!("a seeded genome lays its eyes out as {plan:?}"))
}

/// Eyes carried on bumps or stalks are inside the footprint and on the
/// eye mounts, in both colour schemes.
#[test]
fn eyes_on_mounts_are_in_the_footprint_on_the_mounts() {
    for plan in [EyePlan::Frog, EyePlan::Stalks] {
        for scheme_bit in [0, 1] {
            let genome = eye_plan_fixture(plan, scheme_bit);
            let grid = decode_v2(&genome).grid();
            let row = format!("{plan:?} bit {scheme_bit}");
            let mounts: Vec<usize> = (0..grid.parts().len())
                .filter(|&i| grid.parts()[i].kind == PartKind::EyeMount)
                .collect();
            assert_eq!(mounts.len(), 2, "{row}: a pair of eye mounts");
            let mut eyes = 0;
            for mood in MOODS {
                for blinking in [false, true] {
                    for step in 0..=TALK_STEPS {
                        let layer = grid.face_layer(mood, blinking, step).expect("drawn");
                        for (p, cell) in layer.cells().iter().enumerate() {
                            if !cell.is_some_and(|c| c.feature == FaceFeature::Eye) {
                                continue;
                            }
                            eyes += 1;
                            let at = format!("{row} {mood:?} cell ({}, {})", p % 24, p / 24);
                            assert!(grid.footprint()[p], "{at}: in the footprint");
                            assert!(
                                mounts.iter().any(|&m| grid.parts()[m].mask[p]),
                                "{at}: on an eye mount"
                            );
                        }
                    }
                }
            }
            assert!(eyes > 0, "{row}: eyes are drawn");
        }
    }
}

/// Where a mood's face leaves a cell the neutral face paints, the mood's
/// face over the face-free colours shows the body there.
#[test]
fn a_cell_a_mood_s_face_leaves_shows_the_body() {
    let genome = read_genome("wild-port-0005");
    let grid = decode(&genome).grid();
    let neutral = neutral_face(&grid);
    let mut left = 0;
    for mood in MOODS {
        let layer = grid.face_layer(mood, false, 0).expect("drawn");
        let image = grid.composite(&layer);
        for (p, cell) in grid.cells().iter().enumerate() {
            if neutral.cells()[p].is_some() && layer.cells()[p].is_none() {
                assert_eq!(image[p], cell.face_free, "{mood:?} cell {p}");
                if image[p] != cell.colour {
                    left += 1;
                }
            }
        }
    }
    assert!(
        left > 0,
        "some mood's face leaves a cell the neutral face paints"
    );
}
