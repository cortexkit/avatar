//! The WebAssembly side of the creatures in a web page. `worker.js` calls it
//! and `page.js` gives the page its functions; this file only says what
//! crosses into Rust.
//!
//! A type is named by its stored string, such as `creature.wild`, and is
//! drawn at its newest version, flat and in 3D alike. That can be ahead of
//! `TypeInfo::current_version`, the version apps store for a new avatar,
//! until every app draws it. A genome is the 16,384 bytes every one of these
//! types reads.

mod creature;
#[cfg(target_arch = "wasm32")]
mod drawer;

use avatar::{Alpha, GroundShadow, ImageOptions, Mood, TypeInfo};
use wasm_bindgen::prelude::*;

/// The length of every genome a page passes.
pub const GENOME_LEN: usize = 16_384;

/// Which genome bytes each type reads, one bit per byte, lowest bit first,
/// in the order of `avatar::types()`. Written by `examples/reads.rs`.
static READS: &[u8] = include_bytes!("reads.bin");

fn info(avatar_type: &str) -> Result<&'static TypeInfo, String> {
    avatar::types()
        .iter()
        .find(|t| t.wire == avatar_type)
        .ok_or_else(|| format!("no creature type is called {avatar_type:?}"))
}

/// The newest version of a type, the one `creature.rs` builds in 3D.
fn newest(avatar_type: &str) -> Result<u32, String> {
    let versions = info(avatar_type)?.versions;
    Ok(*versions.last().expect("every type has a version"))
}

fn checked(genome: &[u8]) -> Result<&[u8; GENOME_LEN], String> {
    genome
        .try_into()
        .map_err(|_| format!("a genome has {GENOME_LEN} bytes, not {}", genome.len()))
}

fn mood(name: &str) -> Result<Mood, String> {
    Ok(match name {
        "neutral" => Mood::Neutral,
        "working" => Mood::Working,
        "happy" => Mood::Happy,
        "waiting" => Mood::Waiting,
        "blocked" => Mood::Blocked,
        "sad" => Mood::Sad,
        "sleepy" => Mood::Sleepy,
        _ => return Err(format!("no mood is called {name:?}")),
    })
}

/// The types a person can choose, in the order to show them, as lines of
/// the stored string, the name a person sees and `3d` or `2d`, separated by
/// tabs.
#[wasm_bindgen]
pub fn types() -> String {
    avatar::types()
        .iter()
        .map(|t| {
            let kind = if creature::has_3d(t.wire) { "3d" } else { "2d" };
            format!("{}\t{}\t{kind}\n", t.wire, t.label)
        })
        .collect()
}

/// Which bytes of a genome shape a creature of this type, in its drawing or
/// in 3D: 1 for a byte that is read, 0 for one that is not.
#[wasm_bindgen]
pub fn reads(avatar_type: &str) -> Result<Vec<u8>, String> {
    let index = avatar::types()
        .iter()
        .position(|t| t.wire == avatar_type)
        .ok_or_else(|| format!("no creature type is called {avatar_type:?}"))?;
    let bits = &READS[index * GENOME_LEN / 8..][..GENOME_LEN / 8];
    Ok((0..GENOME_LEN)
        .map(|i| bits[i / 8] >> (i % 8) & 1)
        .collect())
}

/// The flat picture, `px` pixels a side: straight-alpha RGBA rows, as a
/// page's `ImageData` holds them.
#[wasm_bindgen]
pub fn image(
    avatar_type: &str,
    genome: &[u8],
    mood_name: &str,
    px: u32,
    shadow: bool,
) -> Result<Vec<u8>, String> {
    let options = ImageOptions {
        ground_shadow: if shadow {
            GroundShadow::Keep
        } else {
            GroundShadow::Drop
        },
        alpha: Alpha::Straight,
    };
    let version = newest(avatar_type)?;
    avatar::render_image(genome, avatar_type, version, mood(mood_name)?, px, &options)
        .map(|image| image.pixels)
        .map_err(|e| format!("the picture was not drawn: {e:?}"))
}

/// The creature's own colour and the colour an app puts behind it, each for
/// a light and for a dark page: twelve bytes, red, green and blue of the
/// identity colour, the dark page's, the background and the dark page's.
#[wasm_bindgen]
pub fn colours(avatar_type: &str, genome: &[u8]) -> Result<Vec<u8>, String> {
    let version = newest(avatar_type)?;
    let calls = [
        avatar::identity_colour,
        avatar::identity_colour_dark,
        avatar::background_colour,
        avatar::background_colour_dark,
    ];
    let mut bytes = Vec::new();
    for call in calls {
        let c = call(genome, avatar_type, version)
            .map_err(|e| format!("the creature has no colours: {e:?}"))?;
        bytes.extend([c.r, c.g, c.b]);
    }
    Ok(bytes)
}
