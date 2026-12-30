//! Draws review sheets of random patterns.
//!
//! `sheet OUT.png random SEED COUNT COLUMNS PX`
//! `sheet OUT.png families SEED PER_FAMILY PX`: a row for each family
//! `sheet OUT.png moods SEED PX`: a row for each family, a column for each mood
//!
//! A last argument `RRGGBB` sets the page.

use std::{env, fs::File, io::BufWriter};

use avatar_abstract::{decode, render_tree, Family, GENOME_LEN, MOODS};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::{wild::probe_genome, Mood};

type Tile = ([u8; GENOME_LEN], Mood);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let page = match args.last() {
        Some(last)
            if last.len() == 6 && u32::from_str_radix(last, 16).is_ok() && args.len() > 5 =>
        {
            let page = u32::from_str_radix(last, 16)?;
            args.pop();
            page
        }
        _ => 0xFFFFFF,
    };
    let number = |i: usize| args[i].parse::<u64>();
    let (tiles, columns, px): (Vec<Tile>, usize, u32) = match args[1].as_str() {
        "random" => {
            let seed = number(2)?;
            let tiles = (0..number(3)?)
                .map(|i| (probe_genome(seed * 1000 + i), Mood::Neutral))
                .collect();
            (tiles, number(4)? as usize, number(5)? as u32)
        }
        "families" => {
            let (seed, each) = (number(2)?, number(3)? as usize);
            let tiles = Family::ALL
                .into_iter()
                .flat_map(|family| of_family(seed, family).take(each))
                .map(|genome| (genome, Mood::Neutral))
                .collect();
            (tiles, each, number(4)? as u32)
        }
        _ => {
            let seed = number(2)?;
            let tiles = Family::ALL
                .into_iter()
                .flat_map(|family| {
                    let genome = of_family(seed, family).next().expect("endless");
                    MOODS.map(|(_, mood)| (genome, mood))
                })
                .collect();
            (tiles, MOODS.len(), number(3)? as u32)
        }
    };
    let gap = (px as usize / 7).max(4);
    let edge = px as usize + gap;
    let (width, height) = (
        gap + columns * edge,
        gap + tiles.len().div_ceil(columns) * edge,
    );
    let page = [(page >> 16) as u8, (page >> 8) as u8, page as u8];
    let mut pixels = page.repeat(width * height);
    for (n, (genome, mood)) in tiles.iter().enumerate() {
        let tree = render_tree(genome, *mood, px);
        let tile = rasterize_tree(&tree, px, &ImageOptions::default())?;
        let (x0, y0) = (gap + n % columns * edge, gap + n / columns * edge);
        for (i, rgba) in tile.pixels.as_chunks::<4>().0.iter().enumerate() {
            let at = 3 * ((y0 + i / px as usize) * width + x0 + i % px as usize);
            for (out, &ink) in pixels[at..at + 3].iter_mut().zip(rgba) {
                let behind = u32::from(*out) * u32::from(255 - rgba[3]) / 255;
                *out = ink.saturating_add(behind as u8);
            }
        }
    }
    let file = BufWriter::new(File::create(&args[0])?);
    let mut encoder = png::Encoder::new(file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

/// Random genomes that draw one family.
fn of_family(seed: u64, family: Family) -> impl Iterator<Item = [u8; GENOME_LEN]> {
    (seed * 1000..)
        .map(probe_genome)
        .filter(move |genome| decode(genome).family == family)
}
