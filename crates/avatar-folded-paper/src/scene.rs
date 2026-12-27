//! From a genome and a mood to the planes of the whole animal.

use avatar_svg::{wild::GENOME_LEN, Mood};

use crate::{body, colour::Palette, decode, mood, skull, tone::Tone};

/// One flat plane of paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    /// The corners, in a square of 256 units with y pointing down.
    pub points: Vec<[f64; 2]>,
    pub tone: Tone,
}

/// The planes of the creature, back to front.
/// The palette controls the light discs behind dark eyes.
pub fn scene(genome: &[u8; GENOME_LEN], mood: Mood, palette: &Palette) -> Vec<Plane> {
    let p = decode::decode(genome);
    let chin = skull::chin(&p);
    let mut planes = Vec::new();
    let [mut x0, mut x1, mut y0, mut y1]: [f64; 4] = [1e9, -1e9, 1e9, -1e9];
    // Fit all moods together so that changing the pose does not change the size.
    for m in mood::ALL {
        let drawing = body::whole(&p, chin, m, palette);
        for &[x, y] in drawing.iter().flat_map(|f| &f.points) {
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
        }
        if m == mood {
            planes = drawing;
        }
    }
    let scale = (126.0 / (128.0 - x0).max(x1 - 128.0)).min(250.0 / (y1 - y0));
    for [x, y] in planes.iter_mut().flat_map(|f| &mut f.points) {
        *x = 128.0 + (*x - 128.0) * scale;
        *y = 253.0 + (*y - y1) * scale;
    }
    planes
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{data::ANIMALS, genes};

    pub(crate) fn sample(seed: u32) -> Box<[u8; GENOME_LEN]> {
        let mut a = (seed + 1).wrapping_mul(2_654_435_761) ^ 0x51ed270b;
        let mut genome = Box::new([0; GENOME_LEN]);
        for b in genome.iter_mut() {
            a = a.wrapping_add(0x6d2b79f5);
            let t = (a ^ (a >> 15)).wrapping_mul(1 | a);
            let t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
            *b = (t >> 24) as u8;
        }
        genome
    }

    #[test]
    fn version_one_descriptions_are_pinned() {
        let traits = [
            ("rhino", 3, 0, "none", "none", None, [181, 159, 135]),
            ("otter", 1, 3, "none", "none", None, [49, 0, 205]),
            ("chameleon", 1, 3, "none", "none", None, [181, 177, 135]),
            ("mouse", 2, 1, "blaze", "pale socks", None, [45, 39, 119]),
            ("otter", 1, 0, "none", "dark ears", None, [46, 77, 196]),
            (
                "beaver",
                0,
                1,
                "crown",
                "dark saddle",
                None,
                [179, 239, 223],
            ),
            ("fennec", 2, 2, "none", "dark socks", None, [236, 179, 239]),
            (
                "lemur",
                1,
                0,
                "none",
                "no chest marking",
                None,
                [239, 180, 179],
            ),
            (
                "crocodile",
                1,
                3,
                "none",
                "pale socks",
                None,
                [181, 135, 164],
            ),
            ("duck", 1, 3, "blaze", "none", None, [91, 41, 56]),
            ("hound", 0, 2, "none", "none", None, [135, 174, 181]),
            ("owl", 4, 2, "blaze", "none", None, [179, 239, 185]),
            ("duck", 1, 1, "none", "dark saddle", None, [206, 0, 221]),
            (
                "hedgehog",
                0,
                1,
                "cheeks",
                "dark saddle",
                None,
                [63, 41, 91],
            ),
            ("pig", 0, 1, "patch", "dark saddle", None, [82, 41, 91]),
            ("meerkat", 1, 3, "none", "none", None, [1, 242, 217]),
            ("songbird", 0, 3, "none", "none", None, [0, 110, 214]),
            ("chameleon", 1, 0, "none", "none", None, [235, 96, 92]),
            ("leopard", 1, 2, "none", "none", None, [43, 255, 87]),
            ("parrot", 1, 0, "none", "dark saddle", None, [135, 142, 181]),
        ];
        for (seed, (animal, head, body, marking, coat, rare, [r, g, b])) in
            traits.into_iter().enumerate()
        {
            assert_eq!(
                crate::decode(&sample(seed as u32)),
                crate::FoldedPaper {
                    animal,
                    head,
                    body,
                    marking,
                    coat,
                    rare,
                    body_rgb: avatar_svg::Rgb { r, g, b },
                },
                "seed {seed}"
            );
        }

        let mut genome = sample(0);
        genome[genes::RARE..genes::RARE + 2].fill(0);
        assert_eq!(crate::decode(&genome).rare, Some("raised eye"));
    }

    fn check(genome: &[u8; GENOME_LEN]) {
        let palette = Palette::of_genome(genome);
        for mood in mood::ALL {
            let drawing = scene(genome, mood, &palette);
            assert!(!drawing.is_empty(), "{mood:?}");
            assert!(
                drawing.iter().all(|plane| {
                    plane.points.len() >= 3
                        && plane.tone.step.is_finite()
                        && plane.points.iter().flatten().all(|coord| coord.is_finite())
                }),
                "{} {mood:?}",
                decode::animal(genome).name
            );
        }
    }

    #[test]
    fn every_species_in_every_mood() {
        for (i, species) in ANIMALS.iter().enumerate() {
            let word = (((2 * i + 1) * 32_768) / ANIMALS.len()) as u16;
            for seed in 0..50 {
                let mut genome = sample(seed);
                genome[genes::ANIMAL..genes::ANIMAL + 2].copy_from_slice(&word.to_be_bytes());
                assert_eq!(decode::animal(&genome).name, species.name);
                check(&genome);
            }
        }
    }

    #[test]
    fn extreme_genomes_in_every_mood() {
        check(&[0; GENOME_LEN]);
        check(&[255; GENOME_LEN]);
    }

    #[test]
    fn dark_fox_has_a_pale_eye_disc() {
        use crate::colour::Palette;
        use crate::tone::Scale;
        use avatar_svg::wild::oklab::oklab;

        let index = ANIMALS
            .iter()
            .position(|animal| animal.name == "fox")
            .unwrap();
        let word = (((2 * index + 1) * 32_768) / ANIMALS.len()) as u16;
        let genome = (0..200)
            .map(sample)
            .find(|genome| {
                oklab(Palette::of_genome(genome).rgb(Tone {
                    scale: Scale::Fur,
                    step: 1.0,
                }))[0]
                    < 0.40
            })
            .expect("a dark body colour");
        let mut genome = genome;
        genome[genes::ANIMAL..genes::ANIMAL + 2].copy_from_slice(&word.to_be_bytes());
        genome[genes::MARK] = 0;
        let drawing = scene(&genome, Mood::Neutral, &Palette::of_genome(&genome));
        assert!(
            drawing.iter().any(|plane| {
                plane.points.len() == 8
                    && plane.tone
                        == Tone {
                            scale: Scale::Pale,
                            step: 1.4,
                        }
            }),
            "a dark fox needs a pale eye disc"
        );
        let light = Palette::of_body(avatar_svg::Rgb {
            r: 255,
            g: 255,
            b: 255,
        });
        let dark = Palette::of_genome(&genome);
        let light_count = scene(&genome, Mood::Neutral, &light).len();
        assert!((1..=8).contains(&(drawing.len() - light_count)));
        for mood in mood::ALL {
            let light_count = scene(&genome, mood, &light).len();
            let dark_count = scene(&genome, mood, &dark).len();
            assert!(dark_count.abs_diff(light_count) <= 8, "{mood:?}");
        }
    }
}
