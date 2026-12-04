//! Draws a review sheet of face layers: for each critter, the neutral,
//! happy and sleepy faces as drawn, blinking, and at talking steps 1 and 2,
//! each drawn over the creature's face-free colours at 8 pixels a cell.
//!
//! The rows are one seeded critter for each mouth kind the neutral sprite
//! draws, in `MouthKind`'s order, then two critters whose mouths sit on the
//! head's last rows of skin, so that talking widens them: one whose happy
//! mouth widens, and one whose yawn has no room to grow at all.
//!
//! Usage: `cargo run -p cortexkit-avatar-pixel-critters --example face_sheet -- <out.png>`

use std::fs;
use std::path::Path;

use avatar_pixel_critters::{decode, Grid, MouthKind, GENOME_LEN, GRID_CELLS, TALK_STEPS};
use avatar_svg::{Mood, Rgb};

/// Pixels per cell.
const SCALE: usize = 8;
/// Pixels between images.
const GAP: usize = 8;
/// What shows where neither the face nor the body paints.
const BACKGROUND: Rgb = Rgb {
    r: 0xe8,
    g: 0xe8,
    b: 0xe8,
};
/// Seeds of critters whose mouths sit on the head's last rows of skin: the
/// first widens its happy mouth for talking, the second's yawn can grow
/// neither deeper nor wider.
const LAST_ROWS: [u64; 2] = [42, 282];

/// A genome of bytes from a fixed seed (SplitMix64), as the grid tests make
/// their fixtures.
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

/// The images of one critter's row: for each mood, drawn, blinking, then
/// each talking step.
fn row(grid: &Grid) -> Vec<Vec<Option<Rgb>>> {
    let mut images = Vec::new();
    for mood in [Mood::Neutral, Mood::Happy, Mood::Sleepy] {
        for (blinking, step) in [(false, 0)]
            .into_iter()
            .chain([(true, 0)])
            .chain((1..=TALK_STEPS).map(|s| (false, s)))
        {
            let layer = grid
                .face_layer(mood, blinking, step)
                .expect("every step up to TALK_STEPS is drawn");
            images.push(grid.composite(&layer));
        }
    }
    images
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .expect("usage: face_sheet <out.png>");
    let mut rows = Vec::new();
    for &kind in MouthKind::ALL {
        let seed = (0..20_000)
            .find(|&seed| decode(&seeded(seed)).drawn_face().mouth == kind)
            .unwrap_or_else(|| panic!("a seeded critter draws a {kind:?} mouth"));
        println!("row {}: seed {seed}, a {kind:?} mouth", rows.len());
        rows.push(row(&decode(&seeded(seed)).grid()));
    }
    for seed in LAST_ROWS {
        println!(
            "row {}: seed {seed}, a mouth on the head's last rows",
            rows.len()
        );
        rows.push(row(&decode(&seeded(seed)).grid()));
    }
    let side = GRID_CELLS as usize * SCALE;
    let columns = rows[0].len();
    let width = GAP + columns * (side + GAP);
    let height = GAP + rows.len() * (side + GAP);
    let mut pixels = vec![255u8; width * height * 3];
    for (r, images) in rows.iter().enumerate() {
        for (c, image) in images.iter().enumerate() {
            let (x0, y0) = (GAP + c * (side + GAP), GAP + r * (side + GAP));
            for y in 0..side {
                for x in 0..side {
                    let cell = (y / SCALE) * GRID_CELLS as usize + x / SCALE;
                    let colour = image[cell].unwrap_or(BACKGROUND);
                    let at = ((y0 + y) * width + x0 + x) * 3;
                    pixels[at..at + 3].copy_from_slice(&[colour.r, colour.g, colour.b]);
                }
            }
        }
    }
    if let Some(dir) = Path::new(&out).parent() {
        fs::create_dir_all(dir).expect("make the output folder");
    }
    fs::write(&out, png(width, height, &pixels)).expect("write the sheet");
    println!("wrote {out}: {width} × {height}");
}

/// An RGB image as a PNG file, its image data stored without compression.
fn png(width: usize, height: usize, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * 3 + 1) * height);
    for line in rgb.chunks(width * 3) {
        raw.push(0); // no filter
        raw.extend_from_slice(line);
    }
    // A zlib stream of stored deflate blocks.
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    let mut file = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    for (kind, data) in [
        (b"IHDR", header.as_slice()),
        (b"IDAT", zlib.as_slice()),
        (b"IEND", &[][..]),
    ] {
        file.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = file.len();
        file.extend_from_slice(kind);
        file.extend_from_slice(data);
        let crc = crc32(&file[start..]);
        file.extend_from_slice(&crc.to_be_bytes());
    }
    file
}

/// The CRC-32 a PNG chunk carries.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
