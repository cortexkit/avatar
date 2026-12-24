//! The reference frames in `vectors/knitted-toys-3d-frames/`: Knitted toys
//! (`creature.knitted-toys` version 1, and version 3 in Blocked) drawn
//! through the stage into a
//! host's texture on lavapipe, Mesa's software Vulkan driver, for a desktop
//! app's Linux tests to compare its own frames with. They are made and
//! checked as the small robots' frames are (see the `frames` and
//! `species_frames` modules), with a README and a tolerance of their own.
//! Each toy's knit detail size, which picks its face drawing and how much
//! of the knit its shader draws, is the one the stage works out from the
//! frame's size, as for any toy shown alone.
//!
//! Every test here needs a GPU adapter and draws offscreen, so each is
//! ignored by default. `the_knitted_toys_reference_frames_match_lavapipe`
//! draws every frame again on lavapipe and checks it against the stored one
//! within the tolerance the frames' README states, and byte for byte where
//! the lavapipe is the version the README names; where lavapipe is not
//! present it says so and passes without drawing:
//!
//! ```text
//! cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     knitted_toys_frames::the_knitted_toys_reference_frames_match_lavapipe -- --exact --ignored --nocapture
//! ```
//!
//! The mint draws every frame on lavapipe and writes the frames and the
//! README:
//!
//! ```text
//! UPDATE_KNITTED_TOYS_FRAMES=1 cargo test -p cortexkit-avatar-3d-stage --test gpu \
//!     knitted_toys_frames::mint_knitted_toys_reference_frames -- --exact --ignored --nocapture
//! ```
//!
//! `knitted_toys_frames::compare_knitted_toys_frames_with_this_adapter`
//! draws the frames on the default adapter (or the one `WGPU_BACKEND`
//! picks) and prints how far they are from the stored ones, which is how
//! the tolerance was measured.

use avatar_3d_stage::{CreatureSpec, KNITTED_TOYS};

use crate::species_frames::FrameSet;

/// The Knitted toys frames. Version 1 is the type's own colours; version 2
/// with bit 0 of the genome's byte 16,002 clear draws the same toy, and
/// version 3 draws version 2's toy, blocked as worried waiting.
const KNITTED_TOYS_FRAMES: FrameSet = FrameSet {
    creatures: "Knitted toys",
    creature: "toy",
    folder: "knitted-toys-3d-frames",
    avatar_type: KNITTED_TOYS,
    version: 1,
    blocked_version: 3,
    spec_name: "CreatureSpec::knitted_toy",
    spec: |key, genome, version| CreatureSpec::knitted_toy(key, genome, version),
    // Drawn on an Apple GPU through Metal, the worst of the frames had
    // 0.380% of its pixels more than 4 levels off; the tolerance allows
    // about three and a half times that, as the tolerance of the small
    // robots' frames in vectors/robots-3d-frames/ does theirs.
    tolerance_percent: 1.35,
    metal_row:
        "| Apple Paravirtual device, Metal | 8.485% | 1.272% | 0.735% | 0.380% | 0.184% | 0.065% | 0.009% \
                | 0% |",
    tolerance_note: "Most pixels a GPU draws differently are a level or two off; the \
                     tolerance allows about three and a half times the share the Apple GPU had \
                     more than 4 levels off, as the tolerance of the small robots' frames in \
                     `vectors/robots-3d-frames/` does theirs.",
    update_var: "UPDATE_KNITTED_TOYS_FRAMES",
    mint_test: "knitted_toys_frames::mint_knitted_toys_reference_frames",
    match_test: "knitted_toys_frames::the_knitted_toys_reference_frames_match_lavapipe",
};

/// Every stored frame, drawn again on lavapipe, is within the README's
/// tolerance of the stored one; drawn on the very lavapipe version the
/// README names, it is the stored frame byte for byte.
#[test]
#[ignore = "needs a GPU adapter (lavapipe, which the frames are drawn on); draws offscreen"]
fn the_knitted_toys_reference_frames_match_lavapipe() {
    KNITTED_TOYS_FRAMES.check_on_lavapipe();
}

/// Draws every frame on the default adapter and prints how far each is from
/// the stored one.
#[test]
#[ignore = "needs a GPU adapter; draws offscreen and prints a measurement"]
fn compare_knitted_toys_frames_with_this_adapter() {
    KNITTED_TOYS_FRAMES.compare_with_this_adapter();
}

/// Draws every frame on lavapipe and writes the frames and the README.
#[test]
#[ignore = "needs lavapipe; writes vectors/knitted-toys-3d-frames/ when UPDATE_KNITTED_TOYS_FRAMES=1"]
fn mint_knitted_toys_reference_frames() {
    KNITTED_TOYS_FRAMES.mint();
}
