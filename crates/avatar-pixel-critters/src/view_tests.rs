//! Fixtures for the grid view that need the generator's own parts and fit.

use super::*;
use crate::genes::{Belly, Marks, SideKind};
use crate::sprite::pose_of;
use crate::{decode, fit, GENOME_LEN};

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

/// The hidden cells of a winged critter's parts: a wing behind the body has
/// cells the body covers, and there it keeps its own surface, never the
/// body's. Every hidden cell of every part takes the ramp the part itself
/// lays there.
#[test]
fn hidden_cells_keep_their_own_part_s_surface() {
    let (seed, creature) = (0..2_000)
        .map(|seed| (seed, decode(&seeded(seed))))
        .find(|(_, c)| c.genes.side.kind == SideKind::Wings)
        .expect("a seeded critter has wings");
    let grid = creature.grid();
    let made = &grid.neutral.parts;
    let mut hidden = 0;
    let mut unlike_cover = 0;
    for (i, part) in grid.parts().iter().enumerate() {
        let own = made
            .iter()
            .find(|p| p.name == part.name)
            .expect("each grid part is a generator part");
        for p in 0..AREA {
            if !part.mask[p] || grid.cells()[p].owner == Some(i) {
                continue;
            }
            hidden += 1;
            let c = grid.neutral.working(p).expect("on the canvas");
            let laid = own
                .over
                .as_ref()
                .and_then(|over| over.get(&c).copied())
                .unwrap_or(own.ramp);
            assert_eq!(
                part.surface[p],
                Some(Ramp::of(laid)),
                "seed {seed} {} cell {p}",
                part.name
            );
            let cover = grid.cells()[p].owner.expect("a hidden cell is covered");
            if grid.parts()[cover].surface[p] != part.surface[p] {
                unlike_cover += 1;
            }
        }
    }
    assert!(hidden > 0, "seed {seed}: parts hide each other");
    assert!(
        unlike_cover > 0,
        "seed {seed}: some hidden cell's own surface differs from its cover's"
    );
}

/// A critter whose fit eases a mood's pose and shifts it in its frame: each
/// mood's pose is the eased one, as fitting that mood alone finds it, and a
/// face layer is the same whether it is the first drawn or drawn after
/// every mood's sprite and every other face layer.
#[test]
fn moods_take_their_eased_pose_and_faces_need_no_mood_drawn_first() {
    let (seed, creature, mood) = (0..2_000)
        .find_map(|seed| {
            let creature = decode(&seeded(seed));
            let mut memo = creature.memo();
            let fit = fit::fit(&mut memo, None);
            let mood = MOODS.into_iter().find(|&m| {
                let k = mood_index(m);
                fit.shifts[k] != (0, 0) && eased_pose(m, fit.eases[k], false) != pose_of(m, false)
            })?;
            Some((seed, creature, mood))
        })
        .expect("a seeded critter's fit eases and shifts a mood");
    let grid = creature.grid();
    assert_ne!(
        grid.pose(mood),
        pose_of(mood, false),
        "seed {seed} {mood:?}"
    );
    for m in MOODS {
        let mut memo = creature.memo();
        let alone = fit::fit(&mut memo, Some(m));
        assert_eq!(
            grid.pose(m),
            eased_pose(m, alone.eases[mood_index(m)], false),
            "seed {seed} {m:?}"
        );
    }
    let first = creature.grid().face_layer(mood, false, 0);
    let later = creature.grid();
    for m in MOODS {
        let _ = creature.render_tree(m);
        if m != mood {
            for blinking in [false, true] {
                for step in 0..=TALK_STEPS {
                    let _ = later.face_layer(m, blinking, step);
                }
            }
        }
    }
    assert_eq!(
        later.face_layer(mood, false, 0),
        first,
        "seed {seed} {mood:?}"
    );
}

/// The coat flag marks the cells of the coat's markings, pale spots
/// included, and no patch on the front. A critter with pale spots and a
/// belly has coat cells in the belly's ramp beside belly cells that are not
/// coat; a critter with a belly and no markings has no coat cell; and in
/// every critter tried, every cell in the marking ramp is coat, and every
/// coat cell lies on the body's own mass in a ramp other than its part's.
#[test]
fn the_coat_flag_marks_coat_markings_and_no_front_patch() {
    let belly_cells = |grid: &Grid, coat: bool| {
        grid.parts()
            .iter()
            .flat_map(|part| (0..AREA).map(move |p| (part, p)))
            .filter(|(part, p)| part.surface[*p] == Some(Ramp::Belly) && part.coat[*p] == coat)
            .count()
    };
    let mut pale = None;
    let mut plain = None;
    for seed in 0..2_000 {
        if pale.is_some() && plain.is_some() && seed >= 200 {
            break;
        }
        let creature = decode(&seeded(seed));
        let grid = creature.grid();
        for part in grid.parts() {
            for p in 0..AREA {
                if part.surface[p] == Some(Ramp::Mark) {
                    assert!(part.coat[p], "seed {seed} {} cell {p}", part.name);
                }
                if part.coat[p] {
                    assert!(part.mask[p], "seed {seed} {} cell {p}", part.name);
                    assert_ne!(part.surface[p], Some(part.ramp), "seed {seed}");
                    assert!(
                        matches!(part.kind, PartKind::Body | PartKind::Head | PartKind::Torso),
                        "seed {seed} {}",
                        part.name
                    );
                }
            }
        }
        let pattern = &creature.genes.pattern;
        if pattern.belly == Belly::None || belly_cells(&grid, false) == 0 {
            continue;
        }
        if pattern.marks == Marks::PaleSpots && pale.is_none() && belly_cells(&grid, true) > 0 {
            pale = Some(seed);
        }
        if pattern.marks == Marks::None && plain.is_none() {
            let mut coat = grid.parts().iter().flat_map(|part| &part.coat);
            assert!(!coat.any(|&c| c), "seed {seed}");
            plain = Some(seed);
        }
    }
    assert!(
        pale.is_some(),
        "a seeded critter has pale spots and a belly"
    );
    assert!(
        plain.is_some(),
        "a seeded critter has a belly and no markings"
    );
}
