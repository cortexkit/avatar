//! Draw one genome per row, in all seven moods, at 160 pixels per tile.
//!
//! `cargo run -p cortexkit-avatar-folded-paper --example review_sheet -- SHEET.png GENOME.hex ...`

mod support;

use std::{env, fs::File, io::BufWriter, path::Path};

use avatar_folded_paper::{render_tree, MOODS};
use avatar_raster::{rasterize_tree, ImageOptions};

const PX: usize = 160;
const GAP: usize = 6;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [out, first, rest @ ..] = args.as_slice() else {
        return Err("usage: review_sheet SHEET.png GENOME.hex ...".into());
    };
    let width = GAP + MOODS.len() * (PX + GAP);
    let height = GAP + (1 + rest.len()) * (PX + GAP);
    let mut pixels = vec![214; width * height * 3];
    for (row, path) in std::iter::once(first).chain(rest).enumerate() {
        let genome = support::genome(Path::new(path))?;
        let y0 = GAP + row * (PX + GAP);
        for (col, (_, mood)) in MOODS.into_iter().enumerate() {
            let x0 = GAP + col * (PX + GAP);
            let tree = render_tree(&genome, mood);
            let tile = rasterize_tree(&tree, PX as u32, &ImageOptions::default())?;
            for (i, rgba) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
                let offset = 3 * ((y0 + i / PX) * width + x0 + i % PX);
                // The rasterizer returns premultiplied channels, so only the white needs scaling.
                for (dst, &src) in pixels[offset..offset + 3].iter_mut().zip(rgba) {
                    *dst = src + (255 - rgba[3]);
                }
            }
        }
    }
    let mut encoder = png::Encoder::new(
        BufWriter::new(File::create(out)?),
        width as u32,
        height as u32,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
