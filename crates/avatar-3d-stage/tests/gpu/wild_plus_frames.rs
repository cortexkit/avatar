//! The reference frames in `vectors/wild-plus-3d-frames/`: Wild++ creatures
//! (`creature.wild-plus` version 1, and version 3 in Blocked) drawn through the stage into a host's
//! texture on lavapipe, Mesa's software Vulkan driver, for a desktop app's
//! Linux tests to compare its own frames with. They are made and checked as
//! the small robots' frames are (see the `frames` and `species_frames`
//! modules), with a README and a tolerance of their own.
//!
//! Every test here needs a GPU adapter and draws offscreen, so each is
//! ignored by default. `the_wild_plus_reference_frames_match_lavapipe`
//! draws every frame again on lavapipe and checks it against the stored one
//! within the tolerance the frames' README states, and byte for byte where
//! the lavapipe is the version the README names; where lavapipe is not
//! present it says so and passes without drawing:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     wild_plus_frames::the_wild_plus_reference_frames_match_lavapipe -- --exact --ignored --nocapture
//! ```
//!
//! The mint draws every frame on lavapipe and writes the frames and the
//! README:
//!
//! ```text
//! UPDATE_WILD_PLUS_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     wild_plus_frames::mint_wild_plus_reference_frames -- --exact --ignored --nocapture
//! ```
//!
//! `wild_plus_frames::compare_wild_plus_frames_with_this_adapter` draws the
//! frames on the default adapter (or the one `WGPU_BACKEND` picks) and
//! prints how far they are from the stored ones, which is how the tolerance
//! was measured.

use avatar_3d_stage::{CreatureSpec, WILD_PLUS};

use crate::species_frames::FrameSet;

/// The Wild++ frames. Version 1 is the type's own colours; version 2 with
/// bit 0 of the genome's byte 16,002 clear draws the same creature, and
/// version 3 draws version 2's creature, blocked as worried waiting.
const WILD_PLUS_FRAMES: FrameSet = FrameSet {
    creatures: "Wild++ creatures",
    creature: "creature",
    folder: "wild-plus-3d-frames",
    avatar_type: WILD_PLUS,
    version: 1,
    blocked_version: 3,
    spec_name: "CreatureSpec::wild_plus",
    spec: |key, genome, version| CreatureSpec::wild_plus(key, genome, version),
    // Drawn on an Apple GPU through Metal, the worst of the frames had
    // 0.914% of its pixels more than 4 levels off; the tolerance allows
    // about three and a half times that, as the tolerance of the small
    // robots' frames in vectors/robots-3d-frames/ does theirs.
    tolerance_percent: 3.25,
    metal_row:
        "| Apple Paravirtual device, Metal | 6.963% | 1.950% | 1.454% | 0.914% | 0.486% | 0.182% | 0.068% \
                | 0.005% |",
    tolerance_note: "Most pixels a GPU draws differently are a level or two off; the \
                     tolerance allows about three and a half times the share the Apple GPU had \
                     more than 4 levels off, as the tolerance of the small robots' frames in \
                     `vectors/robots-3d-frames/` does theirs.",
    update_var: "UPDATE_WILD_PLUS_FRAMES",
    mint_test: "wild_plus_frames::mint_wild_plus_reference_frames",
    match_test: "wild_plus_frames::the_wild_plus_reference_frames_match_lavapipe",
};

/// Every stored frame, drawn again on lavapipe, is within the README's
/// tolerance of the stored one; drawn on the very lavapipe version the
/// README names, it is the stored frame byte for byte.
#[test]
#[ignore = "needs a GPU adapter (lavapipe, which the frames are drawn on); draws offscreen"]
fn the_wild_plus_reference_frames_match_lavapipe() {
    WILD_PLUS_FRAMES.check_on_lavapipe();
}

/// Draws every frame on the default adapter and prints how far each is from
/// the stored one.
#[test]
#[ignore = "needs a GPU adapter; draws offscreen and prints a measurement"]
fn compare_wild_plus_frames_with_this_adapter() {
    WILD_PLUS_FRAMES.compare_with_this_adapter();
}

/// Draws every frame on lavapipe and writes the frames and the README.
#[test]
#[ignore = "needs lavapipe; writes vectors/wild-plus-3d-frames/ when UPDATE_WILD_PLUS_FRAMES=1"]
fn mint_wild_plus_reference_frames() {
    WILD_PLUS_FRAMES.mint();
}
