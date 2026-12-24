//! The reference frames in `vectors/sprouts-3d-frames/`: Sprouts
//! (`creature.sprouts` version 1, and version 3 in Blocked) drawn through
//! the stage into a host's
//! texture on lavapipe, Mesa's software Vulkan driver, for a desktop app's
//! Linux tests to compare its own frames with. They are made and checked as
//! the small robots' frames are (see the `frames` and `species_frames`
//! modules), with a README and a tolerance of their own.
//!
//! Every test here needs a GPU adapter and draws offscreen, so each is
//! ignored by default. `the_sprouts_reference_frames_match_lavapipe` draws
//! every frame again on lavapipe and checks it against the stored one
//! within the tolerance the frames' README states, and byte for byte where
//! the lavapipe is the version the README names; where lavapipe is not
//! present it says so and passes without drawing:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     sprouts_frames::the_sprouts_reference_frames_match_lavapipe -- --exact --ignored --nocapture
//! ```
//!
//! The mint draws every frame on lavapipe and writes the frames and the
//! README:
//!
//! ```text
//! UPDATE_SPROUTS_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     sprouts_frames::mint_sprouts_reference_frames -- --exact --ignored --nocapture
//! ```
//!
//! `sprouts_frames::compare_sprouts_frames_with_this_adapter` draws the
//! frames on the default adapter (or the one `WGPU_BACKEND` picks) and
//! prints how far they are from the stored ones, which is how the tolerance
//! was measured.

use avatar_3d_stage::{CreatureSpec, SPROUTS};

use crate::species_frames::FrameSet;

/// The Sprouts frames. Version 1 is the type's own colours; version 2 with
/// bit 0 of the genome's byte 16,002 clear draws the same Sprout but for its
/// Waiting face, which no frame here shows, and version 3 draws version 2's
/// Sprout, blocked as worried waiting.
const SPROUTS_FRAMES: FrameSet = FrameSet {
    creatures: "Sprouts",
    creature: "Sprout",
    folder: "sprouts-3d-frames",
    avatar_type: SPROUTS,
    version: 1,
    blocked_version: 3,
    spec_name: "CreatureSpec::sprout",
    spec: |key, genome, version| CreatureSpec::sprout(key, genome, version),
    // Drawn on an Apple GPU through Metal, the worst of the frames had
    // 0.556% of its pixels more than 4 levels off; the tolerance allows
    // about three and a half times that, as the tolerance of the small
    // robots' frames in vectors/robots-3d-frames/ does theirs.
    tolerance_percent: 2.0,
    metal_row:
        "| Apple Paravirtual device, Metal | 6.801% | 1.283% | 0.903% | 0.556% | 0.258% | 0.090% | 0.008% \
                | 0% |",
    tolerance_note: "Most pixels a GPU draws differently are a level or two off; the \
                     tolerance allows about three and a half times the share the Apple GPU had \
                     more than 4 levels off, as the tolerance of the small robots' frames in \
                     `vectors/robots-3d-frames/` does theirs.",
    update_var: "UPDATE_SPROUTS_FRAMES",
    mint_test: "sprouts_frames::mint_sprouts_reference_frames",
    match_test: "sprouts_frames::the_sprouts_reference_frames_match_lavapipe",
};

/// Every stored frame, drawn again on lavapipe, is within the README's
/// tolerance of the stored one; drawn on the very lavapipe version the
/// README names, it is the stored frame byte for byte.
#[test]
#[ignore = "needs a GPU adapter (lavapipe, which the frames are drawn on); draws offscreen"]
fn the_sprouts_reference_frames_match_lavapipe() {
    SPROUTS_FRAMES.check_on_lavapipe();
}

/// Draws every frame on the default adapter and prints how far each is from
/// the stored one.
#[test]
#[ignore = "needs a GPU adapter; draws offscreen and prints a measurement"]
fn compare_sprouts_frames_with_this_adapter() {
    SPROUTS_FRAMES.compare_with_this_adapter();
}

/// Draws every frame on lavapipe and writes the frames and the README.
#[test]
#[ignore = "needs lavapipe; writes vectors/sprouts-3d-frames/ when UPDATE_SPROUTS_FRAMES=1"]
fn mint_sprouts_reference_frames() {
    SPROUTS_FRAMES.mint();
}
