//! Colours: each face takes the slots its place gives it, the overlap
//! fixture's hidden faces take the hidden part's own surface, and the
//! front view is the sprite.

use avatar_3d::mesh::Direction;
use avatar_3d::model::{BuildOptions, DirectionColours, Model, MoodSet, TextureContent};
use avatar_3d::pixel_critters::{self, base, extension, Shape, Version};
use avatar_pixel_critters::{GridPart, PartKind, Ramp, Slot};
use avatar_svg::wild::probe_genome;
use avatar_svg::{Mood, Rgb};

use crate::support::{cases, each, lopsided, models, quads, shapes, Case};

/// The slots the unit face of part `a` at voxel `v` facing `d` takes: the
/// cell's front slot on the frontmost front face of a column the part
/// shows, else the base level of its surface slot; and its surface slot.
/// The surface slot of a face turned to the front, or of any face of a
/// coat marking's cell, is the ramp the part's mask gives the cell, a
/// front patch's included; every other face's is the part's own ramp.
fn slots(shape: &Shape, a: usize, v: [i32; 3], d: Direction, cap: bool) -> (Slot, Slot) {
    let part = &shape.grid.parts()[a];
    let c = (v[1] * 24 + v[0]) as usize;
    let surface = if part.mask[c] && (d == Direction::Front || part.coat[c]) {
        part.surface[c].expect("a mask cell has a surface slot")
    } else {
        part.ramp
    };
    let cell = &shape.grid.cells()[c];
    let shown = !cap
        && d == Direction::Front
        && shape.front(v[0], v[1]) == Some(v[2])
        && cell.owner == Some(a);
    let front = if shown {
        cell.front.expect("an owned cell has a front slot")
    } else {
        base(surface)
    };
    (front, base(surface))
}

/// Checks every quad's material against the slots of every unit face it
/// covers; returns how many unit faces lie in cells their part does not
/// show, and how many front faces lie behind their column's frontmost.
fn check_slots(label: &str, shape: &Shape, model: &Model) -> (usize, usize) {
    let ext = extension(model);
    let palette = shape.grid.palette();
    let outline = palette.slot_colour(Slot::OutlineDark);
    let (mut hidden, mut behind) = (0, 0);
    for quad in quads(model) {
        let Some(a) = ext.part_of[quad.part] else {
            continue;
        };
        let material = &model.materials[model.parts[quad.part].material];
        for &v in &quad.voxels {
            let cap = shape.at(v) != Some(a);
            let (front, surface) = slots(shape, a, v, quad.direction, cap);
            let want = DirectionColours::stepped(
                palette.slot_colour(front),
                palette.slot_colour(surface),
                outline,
            );
            assert_eq!(
                material.directions,
                Some(want),
                "{label}: part {a} at {v:?}"
            );
            let c = (v[1] * 24 + v[0]) as usize;
            if shape.grid.cells()[c].owner != Some(a) {
                hidden += 1;
            }
            if quad.direction == Direction::Front && shape.front(v[0], v[1]) != Some(v[2]) {
                behind += 1;
            }
        }
    }
    (hidden, behind)
}

/// Every face of every case takes the slots its place gives it, and its
/// material's colours are the pixel finish's from them.
#[test]
fn every_face_takes_its_slots() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        check_slots(&case.label, shape, model);
    }
}

/// Whether voxel `v` lies in a coat marking's cell of `part`.
fn in_coat(part: &GridPart, v: [i32; 3]) -> bool {
    let c = (v[1] * 24 + v[0]) as usize;
    part.mask[c] && part.coat[c]
}

/// A patch the sprite paints on the front of a part (a belly, a chest or
/// face patch, the inside of an ear: any surface slot other than the
/// part's own ramp that is not a coat marking's) shows only on faces turned
/// to the front. Every face turned any other way outside a coat marking,
/// the back above all, takes the part's own ramp: in its unit face, and in
/// the colour its quad's material gives that direction. The cases hold
/// back faces in front patch cells, so the check is not empty.
#[test]
fn front_patches_show_only_on_faces_turned_to_the_front() {
    let (mut in_patches, mut backs) = (0, 0);
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let parts = shape.grid.parts();
        for f in shape
            .faces
            .iter()
            .filter(|f| f.direction != Direction::Front && !in_coat(&parts[f.part], f.voxel))
        {
            let part = &parts[f.part];
            let c = (f.voxel[1] * 24 + f.voxel[0]) as usize;
            if part.mask[c] && part.surface[c].is_some_and(|r| r != part.ramp) {
                in_patches += 1;
                backs += usize::from(f.direction == Direction::Back);
            }
            assert_eq!(
                f.surface, part.ramp,
                "{}: {} at {:?} facing {:?} takes a front patch",
                case.label, part.name, f.voxel, f.direction
            );
        }
        let ext = extension(model);
        let palette = shape.grid.palette();
        let outline = palette.slot_colour(Slot::OutlineDark);
        for quad in quads(model) {
            let Some(a) = ext.part_of[quad.part] else {
                continue;
            };
            if quad.direction == Direction::Front
                || quad.voxels.iter().any(|&v| in_coat(&parts[a], v))
            {
                continue;
            }
            let own = palette.slot_colour(base(parts[a].ramp));
            let want = DirectionColours::stepped(own, own, outline).colour(quad.direction);
            let got = model.materials[model.parts[quad.part].material]
                .directions
                .expect("pixel colours")
                .colour(quad.direction);
            assert_eq!(
                got, want,
                "{}: a quad of {} facing {:?}",
                case.label, parts[a].name, quad.direction
            );
        }
    }
    println!("faces turned away from the front in front patch cells: {in_patches}, {backs} of them back faces");
    assert!(
        backs > 0,
        "the cases have front patches with back faces behind them"
    );
}

/// A coat marking (a spot or a patch of the coat, dark or pale) wraps
/// round the critter: every face of a marking's cell, the back and the
/// sides above all, takes the marking's ramp, in its unit face and in the
/// colour its quad's material gives that direction. The cases hold back
/// and side faces in dark ([`Ramp::Mark`]) and pale ([`Ramp::Belly`])
/// marking cells, so the check is not empty for either.
#[test]
fn coat_markings_show_on_every_face() {
    let (mut backs, mut sides) = (0, 0);
    let mut wrapped: Vec<Ramp> = Vec::new();
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let parts = shape.grid.parts();
        for f in shape
            .faces
            .iter()
            .filter(|f| in_coat(&parts[f.part], f.voxel))
        {
            let part = &parts[f.part];
            let c = (f.voxel[1] * 24 + f.voxel[0]) as usize;
            let marking = part.surface[c].expect("a coat cell has a surface slot");
            assert_ne!(
                marking, part.ramp,
                "{}: a marking is not the part's own ramp",
                case.label
            );
            assert_eq!(
                f.surface, marking,
                "{}: {} at {:?} facing {:?} drops its coat marking",
                case.label, part.name, f.voxel, f.direction
            );
            match f.direction {
                Direction::Back => {
                    backs += 1;
                    if !wrapped.contains(&marking) {
                        wrapped.push(marking);
                    }
                }
                Direction::Left | Direction::Right => sides += 1,
                _ => {}
            }
        }
        let ext = extension(model);
        let palette = shape.grid.palette();
        let outline = palette.slot_colour(Slot::OutlineDark);
        for quad in quads(model) {
            let Some(a) = ext.part_of[quad.part] else {
                continue;
            };
            let part = &parts[a];
            if quad.direction == Direction::Front || !quad.voxels.iter().all(|&v| in_coat(part, v))
            {
                continue;
            }
            let v = quad.voxels[0];
            let marking = part.surface[(v[1] * 24 + v[0]) as usize].expect("a coat cell");
            let colour = palette.slot_colour(base(marking));
            let want = DirectionColours::stepped(colour, colour, outline).colour(quad.direction);
            let got = model.materials[model.parts[quad.part].material]
                .directions
                .expect("pixel colours")
                .colour(quad.direction);
            assert_eq!(
                got, want,
                "{}: a quad of {} facing {:?} in a coat marking",
                case.label, part.name, quad.direction
            );
        }
    }
    println!("faces in coat marking cells: {backs} back, {sides} side; marking ramps on backs: {wrapped:?}");
    assert!(
        backs > 0 && sides > 0,
        "the cases have coat markings with back and side faces"
    );
    assert!(
        wrapped.contains(&Ramp::Mark) && wrapped.contains(&Ramp::Belly),
        "the cases have dark and pale coat markings on their backs"
    );
}

/// The overlap fixture: the first probe genome whose wing is partly hidden
/// behind the body. Its hidden cells keep the wing's own surface slots,
/// and the wing's faces there, and the front faces behind each column's
/// frontmost, take the wing's own surface colour.
#[test]
fn the_overlap_fixture_s_hidden_faces_take_the_hidden_part_s_colour() {
    let (genome, shape) = (0..2_000)
        .map(probe_genome)
        .find_map(|genome| {
            let shape = pixel_critters::shape(&genome, Version::V1);
            let grid = &shape.grid;
            let wing = grid.parts().iter().position(|p| p.kind == PartKind::Wing)?;
            let hidden = (0..576).any(|c| {
                grid.parts()[wing].mask[c]
                    && grid.cells()[c].owner != Some(wing)
                    && shape
                        .voxels
                        .iter()
                        .any(|(v, p)| *p == wing && (v[1] * 24 + v[0]) as usize == c)
            });
            hidden.then_some((genome, shape))
        })
        .expect("a probe genome has a partly hidden wing");
    let grid = &shape.grid;
    let wing = grid
        .parts()
        .iter()
        .position(|p| p.kind == PartKind::Wing)
        .expect("a wing");
    let model = pixel_critters::build_with(&genome, Version::V1, Default::default());
    let (hidden, behind) = check_slots("overlap fixture", &shape, &model);
    let wing_hidden = shape
        .faces
        .iter()
        .filter(|f| {
            f.part == wing
                && grid.cells()[(f.voxel[1] * 24 + f.voxel[0]) as usize].owner != Some(wing)
        })
        .inspect(|f| assert_eq!(f.front, base(f.surface)))
        .count();
    println!("overlap fixture: {wing_hidden} wing faces in hidden cells, {hidden} hidden faces, {behind} front faces behind the front");
    assert!(wing_hidden > 0 && hidden > 0 && behind > 0);
}

/// The frontmost hit at a cell so far: its depth, its part, the vertex its
/// quad starts at, and the colour it shows.
type Hit = (f64, usize, usize, Option<Rgb>);

/// What the critter shows at the middle of each cell seen straight from the
/// front at rest: the colour of the frontmost front-facing quad covering
/// it, the neutral face texture's where that is the face. A tie between
/// two quads at the same depth fails.
fn front_view(label: &str, model: &Model) -> Vec<Option<Rgb>> {
    let ext = extension(model);
    let texture = model.textures.iter().find(|t| {
        t.binding.content
            == TextureContent::Face {
                mood: Mood::Neutral,
                blinking: false,
            }
    });
    let mut hits: Vec<Vec<Hit>> = vec![Vec::new(); 576];
    for (p, part) in model.parts.iter().enumerate() {
        let mesh = &part.mesh;
        let corners = mesh.pixel_finish.as_ref().expect("the pixel finish");
        for first in (0..mesh.positions.len()).step_by(4) {
            if corners[first].direction != Direction::Front {
                continue;
            }
            let pr: Vec<[f64; 2]> = (0..4).map(|k| mesh.projection[first + k]).collect();
            let (x0, x1) = (
                pr.iter().map(|q| q[0]).fold(f64::MAX, f64::min),
                pr.iter().map(|q| q[0]).fold(f64::MIN, f64::max),
            );
            let (y0, y1) = (
                pr.iter().map(|q| q[1]).fold(f64::MAX, f64::min),
                pr.iter().map(|q| q[1]).fold(f64::MIN, f64::max),
            );
            let z = mesh.positions[first][2];
            for y in y0 as usize..y1 as usize {
                for x in x0 as usize..x1 as usize {
                    let colour = if Some(p) == ext.face {
                        let t = texture.expect("a face has textures");
                        let pixels = t.pixels.as_ref().expect("the neutral face is drawn");
                        let k = (t.px / 32) as usize;
                        let at = 4 * ((y * k + k / 2) * t.px as usize + x * k + k / 2);
                        (pixels[at + 3] == 255).then(|| Rgb {
                            r: pixels[at],
                            g: pixels[at + 1],
                            b: pixels[at + 2],
                        })
                    } else {
                        Some(
                            model.materials[part.material]
                                .directions
                                .expect("pixel colours")
                                .colour(Direction::Front),
                        )
                    };
                    hits[y * 24 + x].push((z, p, first, colour));
                }
            }
        }
    }
    // The first surface hit is the frontmost; two at that depth are a tie.
    hits.iter()
        .enumerate()
        .map(|(c, list)| {
            let z = list.iter().map(|h| h.0).fold(f64::NEG_INFINITY, f64::max);
            let front: Vec<&Hit> = list.iter().filter(|h| h.0 == z).collect();
            if let [a, b, ..] = front[..] {
                panic!(
                    "{label}: cell ({}, {}) ties between parts {} and {} at z {z}",
                    c % 24,
                    c / 24,
                    a.1,
                    b.1
                );
            }
            front.first().and_then(|h| h.3)
        })
        .collect()
}

/// Seen straight from the front at rest, each of the 576 cell middles shows
/// the sprite's colour, and empty cells show nothing; no cell is decided by
/// a tie in depth, between an eye mount and the head or any two parts.
#[test]
fn the_front_view_is_the_sprite() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        check_front_view(&case.label, shape, model);
    }
}

/// Grown parts turn, thicken and hide behind one another in more ways than
/// the shared cases show, and a lopsided critter's rows are off its axis: the
/// front view is the sprite for 300 genomes at version 4, and for 300 at
/// their most lopsided.
#[test]
fn the_front_view_of_a_grown_critter_is_its_sprite() {
    let cases: Vec<Case> = (0..300)
        .flat_map(|seed| {
            let genome = probe_genome(1_000 + seed);
            [
                (format!("probe/{}", 1_000 + seed), Box::new(genome)),
                (
                    format!("probe/{}/lopsided", 1_000 + seed),
                    lopsided(&genome),
                ),
            ]
        })
        .map(|(label, genome)| Case {
            label,
            genome,
            version: Version::V4,
        })
        .collect();
    let neutral = BuildOptions::default()
        .with_texture_px(64)
        .with_moods(MoodSet::NONE.with(Mood::Neutral));
    each(&cases, |case| {
        let shape = pixel_critters::shape(&case.genome, case.version);
        let model = pixel_critters::build_with(&case.genome, case.version, neutral);
        check_front_view(&case.label, &shape, &model);
    });
}

/// Checks that the front view of `model` is the sprite of `shape`'s grid.
pub fn check_front_view(label: &str, shape: &Shape, model: &Model) {
    let seen = front_view(label, model);
    for (c, cell) in shape.grid.cells().iter().enumerate() {
        assert_eq!(
            seen[c],
            cell.colour,
            "{label}: cell ({}, {})",
            c % 24,
            c / 24
        );
    }
}

/// Each footprint cell belongs to one face host, and each face host's
/// footprint columns end at one plane, the host's frontmost voxel there;
/// the face part's quads cover exactly the footprint, each cell once.
#[test]
fn each_face_host_s_footprint_ends_at_one_plane() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let footprint = shape.grid.footprint();
        let hosts = shape.grid.face_hosts();
        let mut planes: Vec<(usize, i32)> = Vec::new();
        for c in 0..576 {
            let (x, y) = ((c % 24) as i32, (c / 24) as i32);
            assert_eq!(shape.face_of[c].is_some(), footprint[c], "{}", case.label);
            let Some(h) = shape.face_of[c] else { continue };
            assert!(hosts.contains(&h), "{}", case.label);
            let front = shape.front(x, y).expect("a footprint column has voxels");
            assert_eq!(
                shape.at([x, y, front]),
                Some(h),
                "{}: the host is frontmost",
                case.label
            );
            match planes.iter().find(|(p, _)| *p == h) {
                Some(&(_, z)) => assert_eq!(z, front, "{}: one plane per host", case.label),
                None => planes.push((h, front)),
            }
        }
        let ext = extension(model);
        let mut covered = vec![0; 576];
        for quad in quads(model).iter().filter(|q| Some(q.part) == ext.face) {
            assert_eq!(quad.direction, Direction::Front);
            for v in &quad.voxels {
                covered[(v[1] * 24 + v[0]) as usize] += 1;
            }
        }
        for c in 0..576 {
            assert_eq!(
                covered[c],
                usize::from(footprint[c]),
                "{}: cell {c}",
                case.label
            );
        }
    }
}
