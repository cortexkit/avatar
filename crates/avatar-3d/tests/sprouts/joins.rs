//! The joins: a welded arm's tube, whose root span is sunk into the body,
//! leaves no gap where it meets the body at rest or turned as far as the
//! ask reaction's peak turns a welded hand (45% of a free side limb's
//! turn); a curl, rigid to the body, stays joined however the body turns.

use avatar_3d::mesh::Mesh;
use avatar_3d::model::BuildOptions;
use avatar_3d::sprouts::{self, HandKind, SCALE, WELDED_HAND_SHARE};
use avatar_sprouts::layout::Version;
use avatar_svg::wild::probe_genome;

use crate::faces::{POD_SEED, TAPROOT_SEED};
use crate::support::{posed, Local, Solid};

/// A probe genome whose welded arms serve as its hands; its two arms are
/// grown separately, so they are not mirror images.
pub const ARM_SEED: u64 = 0;

/// The ask reaction's peak raise of a side limb, in degrees: its 85° lift
/// and the first 12° of its wave (`crate::gesture`'s ask).
const ASK_PEAK: f64 = 97.0;

/// How near, in model units, a vertex of the join must stay to the body:
/// the outline's reach, the ink the tube is grown by.
const JOIN: f64 = sprouts::INK * SCALE;

/// The vertices of `part` that lie inside `host` at rest, and whether
/// each of them still lies inside or within [`JOIN`] of `posed_host` once
/// posed as `posed_part`.
fn join_holds(part: &Mesh, host: &Mesh, posed_part: &Mesh, posed_host: &Mesh) -> (usize, usize) {
    let rest = Solid::of(host, (0..host.triangles.len()).collect());
    let after = Solid::of(posed_host, (0..posed_host.triangles.len()).collect());
    let mut sunk = 0;
    let mut open = 0;
    for (p, q) in part.positions.iter().zip(&posed_part.positions) {
        if !rest.contains(*p) {
            continue;
        }
        sunk += 1;
        if !(after.contains(*q) || after.near(*q, JOIN)) {
            open += 1;
        }
    }
    (sunk, open)
}

#[test]
fn a_welded_arm_stays_joined_at_rest_and_at_the_ask_peak() {
    let genome = probe_genome(ARM_SEED);
    let model =
        sprouts::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
    let ext = sprouts::extension(&model);
    let mut arms = 0;
    for (slot, hand) in ext.hands.iter().enumerate() {
        let Some(hand) = hand else { continue };
        if hand.kind != HandKind::Arm || !ext.shoots[hand.shoot].welded {
            continue;
        }
        arms += 1;
        let shoot = &ext.shoots[hand.shoot];
        let own = shoot.axes.iter().find(|a| a.welded).expect("a welded axis");
        let part = own.part.expect("the arm is built");
        let side = if slot == 0 { -1.0 } else { 1.0 };
        for angle in [0.0, WELDED_HAND_SHARE * ASK_PEAK] {
            let turn = Local {
                axis: [0.0, 0.0, 1.0],
                angle: side * angle.to_radians(),
                scale: 1.0,
            };
            let meshes = posed(&model, &[(own.bones[0], turn)]);
            let (sunk, open) = join_holds(
                &model.parts[part].mesh,
                &model.parts[0].mesh,
                &meshes[part],
                &meshes[0],
            );
            assert!(sunk > 0, "the arm's root span is sunk into the body");
            assert_eq!(
                open, 0,
                "turned {angle}°: {open} of {sunk} sunk vertices leave the body"
            );
            assert!(crate::contact::touches(&meshes[part], &meshes[0]));
        }
    }
    assert!(arms > 0, "the genome's hands are welded arms");
    // The two arms are not mirror images of each other.
    let [Some(l), Some(r)] = ext.hands else {
        panic!("a hand on each side");
    };
    let mirrored = [-r.at[0], r.at[1], r.at[2]];
    assert!(
        (0..3).any(|k| (l.at[k] - mirrored[k]).abs() > 1e-6),
        "the arms are asymmetric: {:?} {:?}",
        l.at,
        r.at
    );
}

#[test]
fn a_curl_stays_joined_however_the_body_turns() {
    for seed in [TAPROOT_SEED, POD_SEED] {
        let genome = probe_genome(seed);
        let model =
            sprouts::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
        let ext = sprouts::extension(&model);
        let body = model.bone("body").expect("a body bone");
        for angle in [0.0, 12.0_f64] {
            let turn = Local {
                axis: [0.0, 0.0, 1.0],
                angle: angle.to_radians(),
                scale: 1.0,
            };
            let meshes = posed(&model, &[(body, turn)]);
            for curl in ext.curls.iter().flatten() {
                let (sunk, open) = join_holds(
                    &model.parts[*curl].mesh,
                    &model.parts[0].mesh,
                    &meshes[*curl],
                    &meshes[0],
                );
                assert!(
                    sunk > 0,
                    "seed {seed}: the curl's root is sunk into the body"
                );
                assert_eq!(open, 0, "seed {seed}, body turned {angle}°");
            }
        }
    }
}
