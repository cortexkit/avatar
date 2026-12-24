//! The reference frames in `vectors/pixel-critters-3d-frames/`: Pixel
//! critters (`creature.pixel-critters` version 1, and version 3 in Blocked)
//! drawn through the stage
//! into a host's texture on lavapipe, Mesa's software Vulkan driver, for a
//! desktop app's Linux tests to compare its own frames with. They are made
//! and checked as the small robots' frames are (see the `frames` and
//! `species_frames` modules), with a README and a tolerance of their own.
//!
//! Every test here needs a GPU adapter and draws offscreen, so each is
//! ignored by default. `the_pixel_critters_reference_frames_match_lavapipe`
//! draws every frame again on lavapipe and checks it against the stored one
//! within the tolerance the frames' README states, and byte for byte where
//! the lavapipe is the version the README names; where lavapipe is not
//! present it says so and passes without drawing:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     pixel_critters_frames::the_pixel_critters_reference_frames_match_lavapipe -- --exact --ignored --nocapture
//! ```
//!
//! The mint draws every frame on lavapipe and writes the frames and the
//! README:
//!
//! ```text
//! UPDATE_PIXEL_CRITTERS_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     pixel_critters_frames::mint_pixel_critters_reference_frames -- --exact --ignored --nocapture
//! ```
//!
//! `pixel_critters_frames::compare_pixel_critters_frames_with_this_adapter`
//! draws the frames on the default adapter (or the one `WGPU_BACKEND`
//! picks) and prints how far they are from the stored ones, which is how
//! the tolerance was measured.

use avatar_3d_stage::{CreatureSpec, PIXEL_CRITTERS};

use crate::species_frames::FrameSet;

/// The Pixel critters frames. Version 1 is the type's own colours; version
/// 2 with bit 0 of the genome's byte 16,002 clear draws the same critter,
/// and version 3 draws version 2's critter, blocked as worried waiting.
const PIXEL_CRITTERS_FRAMES: FrameSet = FrameSet {
    creatures: "Pixel critters",
    creature: "critter",
    folder: "pixel-critters-3d-frames",
    avatar_type: PIXEL_CRITTERS,
    version: 1,
    blocked_version: 3,
    spec_name: "CreatureSpec::pixel_critter",
    spec: |key, genome, version| CreatureSpec::pixel_critter(key, genome, version),
    // Drawn on an Apple M5 Max through Metal, the worst of the frames had
    // 0.014% of its pixels (5 of the 192 px frame's 36,864) more than 4
    // levels off; the tolerance allows about twice that. It was set at
    // about three and a half times the 0.008% the frames had before the
    // Blocked frames, as the tolerance of the small robots' frames in
    // vectors/robots-3d-frames/ is set from theirs, and is kept rather
    // than loosened.
    tolerance_percent: 0.03,
    metal_row:
        "| Apple M5 Max, Metal | 1.978% | 0.014% | 0.014% | 0.014% | 0.014% | 0.014% | 0.014% \
                | 0.011% |",
    tolerance_note: "Nearly every pixel the Apple GPU drew differently is one level off; the \
                     tolerance allows about twice the share it had more than 4 levels off, 5 \
                     pixels of one 192 px frame.",
    update_var: "UPDATE_PIXEL_CRITTERS_FRAMES",
    mint_test: "pixel_critters_frames::mint_pixel_critters_reference_frames",
    match_test: "pixel_critters_frames::the_pixel_critters_reference_frames_match_lavapipe",
};

/// Every stored frame, drawn again on lavapipe, is within the README's
/// tolerance of the stored one; drawn on the very lavapipe version the
/// README names, it is the stored frame byte for byte.
#[test]
#[ignore = "needs a GPU adapter (lavapipe, which the frames are drawn on); draws offscreen"]
fn the_pixel_critters_reference_frames_match_lavapipe() {
    PIXEL_CRITTERS_FRAMES.check_on_lavapipe();
}

/// Draws every frame on the default adapter and prints how far each is from
/// the stored one.
#[test]
#[ignore = "needs a GPU adapter; draws offscreen and prints a measurement"]
fn compare_pixel_critters_frames_with_this_adapter() {
    PIXEL_CRITTERS_FRAMES.compare_with_this_adapter();
}

/// Draws every frame on lavapipe and writes the frames and the README.
#[test]
#[ignore = "needs lavapipe; writes vectors/pixel-critters-3d-frames/ when UPDATE_PIXEL_CRITTERS_FRAMES=1"]
fn mint_pixel_critters_reference_frames() {
    PIXEL_CRITTERS_FRAMES.mint();
}
