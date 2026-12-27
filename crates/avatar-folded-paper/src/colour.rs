//! The colours of a creature, all made from its body colour.
//! The fur scale keeps the identity colour at step 1 if its lightness is in
//! range.

use avatar_svg::wild::{
    decode_genome_in,
    oklab::{oklch, srgb, Oklch},
    palette,
    render::css_rgb,
    Scheme, GENOME_LEN,
};
use avatar_svg::Rgb;

use crate::tone::{Scale, Tone};

const RADIANS: f64 = std::f64::consts::PI / 180.0;
const BODY_LIGHTNESS: [f64; 2] = [0.26, 0.94];

/// The colours of one creature.
pub struct Palette {
    midtone: Rgb,
    colour: Oklch,
}

impl Palette {
    /// Makes the fur scale from the genome's identity colour.
    pub fn of_genome(genome: &[u8; GENOME_LEN]) -> Self {
        Self::of_body(body_colour(genome))
    }

    /// Builds the scales from an identity colour.
    pub fn of_body(body: Rgb) -> Self {
        let mut colour = oklch(body);
        let [dark, light] = BODY_LIGHTNESS;
        let lightness = colour.lightness.clamp(dark, light);
        let midtone = if colour.lightness == lightness {
            body
        } else {
            colour.lightness = lightness;
            srgb(colour)
        };
        Self { midtone, colour }
    }

    /// The tone's OKLab lightness before sRGB gamut mapping and rounding.
    pub fn lightness(&self, tone: Tone) -> f64 {
        let l = self.colour.lightness;
        let step = tone.step;
        match tone.scale {
            Scale::Fur => fold_lightness(l, step),
            Scale::Mark => fold_lightness(mark_lightness(l), step),
            Scale::Pale => {
                // Give the pale planes sufficient contrast on cream fur.
                let lit_fur = fold_lightness(l, 0.0);
                let dark = 0.83_f64.max(lit_fur + (1.0 - lit_fur) * 0.25);
                let middle = 0.90_f64.max(dark + (1.0 - dark) * 0.38);
                let light = 0.975_f64.max(middle + (1.0 - middle) * 0.55);
                at([light, middle, dark], step)
            }
            Scale::Beak => at([0.78, 0.66, 0.56, 0.46], step),
            Scale::Ink => {
                // Give the eyes and hooves sufficient contrast on the darkest fur.
                let dark = fold_lightness(l, 4.0);
                at([(dark - 0.10).min(0.23), (dark - 0.05).min(0.31)], step)
            }
            Scale::Light => 0.99,
            Scale::Blush => oklch(blush(step)).lightness,
        }
    }

    /// Fits the tone in sRGB and keeps its lightness and hue.
    pub fn rgb(&self, tone: Tone) -> Rgb {
        let Oklch {
            lightness: l,
            chroma: c,
            hue: h,
        } = self.colour;
        let step = tone.step;
        let (chroma, hue) = match tone.scale {
            Scale::Fur if step == 1.0 => return self.midtone,
            Scale::Fur => (fold_chroma(c, step), h),
            Scale::Mark if l < 0.68 => (fold_chroma(c * 0.45, step), h),
            Scale::Mark => (fold_chroma(c * 0.95, step), h + 12.0 * RADIANS),
            Scale::Pale => (at([0.014, 0.032, 0.045], step), h),
            Scale::Beak => {
                // Move to the other end of the warm range on orange or yellow fur.
                let hues = if (26.0 * RADIANS..66.0 * RADIANS).contains(&h) {
                    [96.0, 85.0, 85.0, 85.0]
                } else if (66.0 * RADIANS..120.0 * RADIANS).contains(&h) {
                    [26.0, 27.0, 27.0, 27.0]
                } else {
                    [70.0, 55.0, 55.0, 55.0]
                };
                (
                    at([0.145, 0.15, 0.14, 0.11], step),
                    at(hues, step) * RADIANS,
                )
            }
            Scale::Ink => (at([0.045, 0.06], step).min(c), h),
            Scale::Light => (0.006, h),
            Scale::Blush => return blush(step),
        };
        srgb(Oklch {
            lightness: self.lightness(tone),
            chroma,
            hue,
        })
    }
}

fn fold_chroma(c: f64, step: f64) -> f64 {
    c * at([0.58, 1.0, 1.0, 0.95, 0.80], step)
}

fn mark_lightness(l: f64) -> f64 {
    if l < 0.68 {
        0.87_f64.min(l + 0.29)
    } else {
        l - 0.20
    }
}

fn blush(step: f64) -> Rgb {
    let channel = |values| at(values, step).round() as u8;
    Rgb {
        r: channel([233.0, 207.0, 173.0]),
        g: channel([131.0, 95.0, 68.0]),
        b: channel([117.0, 85.0, 63.0]),
    }
}

fn fold_lightness(l: f64, step: f64) -> f64 {
    // Decrease the shadow range near black to keep contrast between the dark planes.
    let rise = 0.12_f64.min(0.97 - l);
    let drop = 0.32_f64.min(l * 0.48);
    l + at(
        [
            rise,
            0.0,
            -drop * (9.0 / 32.0),
            -drop * (18.0 / 32.0),
            -drop,
        ],
        step,
    )
}

fn at<const N: usize>(values: [f64; N], step: f64) -> f64 {
    let step = step.clamp(0.0, (N - 1) as f64);
    let index = (step as usize).min(N - 2);
    let fraction = step - index as f64;
    values[index] + (values[index + 1] - values[index]) * fraction
}

/// Uses the same body colour as `creature.wild` version 4.
/// Bytes 160 to 162 select the colour. Bit 0 of byte 16,002 selects the scheme.
pub fn body_colour(genome: &[u8; GENOME_LEN]) -> Rgb {
    let creature = decode_genome_in(genome, Scheme::of_genome(genome));
    let colours = match &creature.tog {
        Some(tog) => palette::resolve_tog(tog),
        None => palette::resolve(creature.recipe, creature.hue),
    };
    css_rgb(&colours.body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use avatar_svg::wild::{oklab::oklab, tog::tog_entry};
    use std::collections::BTreeSet;

    fn identities() -> BTreeSet<(u8, u8, u8)> {
        // Wild uses four recipes and rounds the hue to the nearest degree.
        // Each TOG slot uses colour 1 for the body.
        let today = [0, 2, 3, 4].into_iter().flat_map(|recipe| {
            (0..=360).map(move |hue| css_rgb(&palette::resolve(recipe, f64::from(hue)).body))
        });
        today
            .chain((0..2048).map(|slot| tog_entry(slot)[1]))
            .map(|Rgb { r, g, b }| (r, g, b))
            .collect()
    }

    fn lab(colours: &Palette, scale: Scale, step: f64) -> [f64; 3] {
        oklab(colours.rgb(Tone { scale, step }))
    }

    fn distance([l, a, b]: [f64; 3], [m, c, d]: [f64; 3]) -> f64 {
        ((l - m) * (l - m) + (a - c) * (a - c) + (b - d) * (b - d)).sqrt()
    }

    #[test]
    fn palettes_keep_separation_for_both_schemes_on_light_and_dark_pages() {
        use Scale::{Beak, Blush, Fur, Ink, Mark, Pale};
        let identities = identities();
        let limits = [
            ("adjacent fur steps", 0.025),
            ("f0 to f2", 0.06),
            ("f0 to f4", 0.14),
            ("p2 to f0", 0.004),
            ("k2 to f4", 0.045),
            ("mark to fur at the same step", 0.10),
            ("b0 to f1", 0.04),
            ("all integer beak and fur pairs", 0.02),
        ];
        let mut least = [f64::INFINITY; 8];
        let mut least_background = [(f64::INFINITY, None); 6];
        let mut shifted = BTreeSet::new();
        for &(r, g, b) in &identities {
            let body = Rgb { r, g, b };
            let background = palette::dark_background(body, 0, 0);
            let colours = Palette::of_body(body);
            let midtone = colours.rgb(Tone {
                scale: Fur,
                step: 1.0,
            });
            let [dark, light] = BODY_LIGHTNESS;
            let original = oklab(body)[0];
            if midtone != body {
                assert!(!(dark..=light).contains(&original), "{body:?}");
                shifted.insert((r, g, b));
            } else {
                assert!(
                    (dark - 0.002..=light + 0.002).contains(&original),
                    "{body:?}"
                );
            }
            let fur: [[f64; 3]; 5] = std::array::from_fn(|i| lab(&colours, Fur, i as f64));
            let beak: [[f64; 3]; 4] = std::array::from_fn(|i| lab(&colours, Beak, i as f64));
            let ink = lab(&colours, Ink, 1.0);
            assert!(lab(&colours, Ink, 0.0)[0] < ink[0], "{body:?}: ink");
            for (scale, count) in [(Fur, 4), (Mark, 4), (Pale, 2), (Beak, 3), (Blush, 2)] {
                let mut last = lab(&colours, scale, 0.0);
                for quarter in 1..=count * 4 {
                    let next = lab(&colours, scale, f64::from(quarter) / 4.0);
                    assert!(
                        last[0] >= next[0],
                        "{body:?}: {scale:?} at quarter {quarter}, {last:?} to {next:?}"
                    );
                    last = next;
                }
            }

            let pale = lab(&colours, Pale, 2.0);
            assert!(pale[0] > fur[0][0], "{body:?}: pale parts");
            assert!(fur[4][0] > ink[0], "{body:?}: ink on fur");
            let min_mark = (0..=16)
                .map(|i| {
                    let step = f64::from(i) / 4.0;
                    distance(lab(&colours, Mark, step), lab(&colours, Fur, step))
                })
                .fold(f64::INFINITY, f64::min);
            let min_beak = beak
                .into_iter()
                .flat_map(|beak| fur.map(|fur| distance(beak, fur)))
                .fold(f64::INFINITY, f64::min);
            let checks = [
                fur.windows(2)
                    .map(|pair| distance(pair[0], pair[1]))
                    .fold(f64::INFINITY, f64::min),
                distance(fur[0], fur[2]),
                distance(fur[0], fur[4]),
                distance(pale, fur[0]),
                distance(ink, fur[4]),
                min_mark,
                distance(beak[0], fur[1]),
                min_beak,
            ];
            let background_lab = oklab(background);
            let tones = fur.into_iter().chain([pale]);
            for (minimum, tone) in least_background.iter_mut().zip(tones) {
                let actual = distance(tone, background_lab);
                if actual < minimum.0 {
                    *minimum = (actual, Some((body, background)));
                }
            }
            for (index, actual) in checks.into_iter().enumerate() {
                least[index] = least[index].min(actual);
            }
        }
        println!(
            "{} identities; {} shifted midtones",
            identities.len(),
            shifted.len()
        );
        assert_eq!(shifted.len(), 210);
        assert!(shifted.contains(&(0, 0, 0)));
        println!("minimum OKLab distances: {least:.5?}");
        for (tone, (actual, pair)) in ["f0", "f1", "f2", "f3", "f4", "p2"]
            .into_iter()
            .zip(least_background)
        {
            println!("{tone} to dark background: {actual:.5} (identity, background): {pair:?}");
        }
        for (actual, (pair, limit)) in least.into_iter().zip(limits) {
            assert!(actual >= limit, "{pair}: {actual:.5} < {limit:.5}");
        }
        // The shadows of a very dark body may blend into the dark page;
        // the lit side and the pale parts may not.
        for (name, index, limit) in [("f0", 0, 0.11), ("p2", 5, 0.56)] {
            let actual = least_background[index].0;
            assert!(
                actual >= limit,
                "{name} to dark background: {actual:.5} < {limit:.5}"
            );
        }
    }
}
