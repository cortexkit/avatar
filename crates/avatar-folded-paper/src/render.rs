//! Writing planes as a render tree.

use avatar_svg::{FillRule, Paint, Primitive, RenderTree, Segment, Shape};

use crate::{colour::Palette, scene::Plane};

/// The edge of the picture in canvas units.
const CANVAS: u32 = 240;

/// The square the planes lie in.
const SPACE: f64 = 256.0;

pub fn tree(planes: &[Plane], palette: &Palette) -> RenderTree {
    RenderTree {
        canvas: CANVAS,
        background: None,
        pixel_grid: None,
        primitives: planes
            .iter()
            .filter(|plane| plane.points.len() > 2)
            .map(|plane| primitive(plane, palette))
            .collect(),
    }
}

fn primitive(plane: &Plane, palette: &Palette) -> Primitive {
    Primitive {
        shape: Shape::Path {
            segments: plane
                .points
                .iter()
                .enumerate()
                .map(|(i, q)| {
                    let (x, y) = (hundredths(q[0]), hundredths(q[1]));
                    if i == 0 {
                        Segment::MoveTo { x, y }
                    } else {
                        Segment::LineTo { x, y }
                    }
                })
                .collect(),
            closed: true,
            fill_rule: FillRule::NonZero,
        },
        transform: None,
        paint: Paint::Solid {
            color: palette.rgb(plane.tone),
        },
        stroke: None,
        opacity: None,
        clip: None,
        effects: Vec::new(),
        label: "folded-paper-plane".to_owned(),
        role: None,
    }
}

/// A coordinate in the hundredths of a canvas unit that the tree holds.
fn hundredths(v: f64) -> i64 {
    (v * f64::from(CANVAS) / SPACE * 100.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        tone::{Scale, Tone},
        GENOME_LEN,
    };

    const PX: usize = 48;
    const SAMPLE: usize = 8;

    fn seam_pixels(tree: &RenderTree) -> (usize, usize) {
        let small = avatar_raster::rasterize_tree(tree, PX as u32, &Default::default()).unwrap();
        let edge = PX * SAMPLE;
        let svg = String::from_utf8(avatar_svg::serialize_tree(tree)).unwrap();
        let crisp = svg.replacen("<svg ", "<svg shape-rendering=\"crispEdges\" ", 1);
        assert_ne!(crisp, svg);
        let big = avatar_raster::rasterize_svg(
            crisp.as_bytes(),
            edge as u32,
            avatar_raster::Alpha::Straight,
        )
        .unwrap();
        let alpha = |image: &avatar_raster::Image, side: usize, x: usize, y: usize| {
            usize::from(image.pixels[(y * side + x) * 4 + 3])
        };
        assert!(big
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| matches!(p[3], 0 | 255)));
        let samples = SAMPLE * SAMPLE;
        let mut covered = 0;
        let mut bad = 0;
        for y in 1..PX - 1 {
            for x in 1..PX - 1 {
                let mut sum = 0;
                for dy in 0..SAMPLE {
                    for dx in 0..SAMPLE {
                        sum += alpha(&big, edge, x * SAMPLE + dx, y * SAMPLE + dy);
                    }
                }
                // Partly covered edge pixels are not evidence of a join.
                if sum >= 250 * samples {
                    covered += 1;
                    if sum > (alpha(&small, PX, x, y) + 8) * samples {
                        bad += 1;
                    }
                }
            }
        }
        (covered, bad)
    }

    #[test]
    fn seam_measurement_distinguishes_an_exposed_join_from_an_overlap() {
        let palette = Palette::of_genome(&[0; GENOME_LEN]);
        let tone = Tone {
            scale: Scale::Fur,
            step: 1.0,
        };
        let halves = |tab: f64| {
            [
                Plane {
                    points: vec![
                        [32.0, 32.0],
                        [224.0, 32.0],
                        [224.0, 224.0],
                        [128.0 - tab, 128.0 + tab],
                    ],
                    tone,
                },
                Plane {
                    points: vec![[32.0, 32.0], [224.0, 224.0], [32.0, 224.0]],
                    tone,
                },
            ]
        };
        let (covered, bare) = seam_pixels(&tree(&halves(0.0), &palette));
        let (covered_with_tab, tabbed) = seam_pixels(&tree(&halves(12.0), &palette));
        assert_eq!(covered, covered_with_tab);
        assert!(bare > 0 && tabbed < bare, "{bare} versus {tabbed}");
    }

    #[test]
    fn version_one_animals_keep_joins_covered_at_48_px() {
        const ANIMALS: usize = 55;
        let mut covered = 0;
        let mut bad = 0;
        for seed in 1..=3u32 {
            let mut state = seed;
            let mut genome: [u8; GENOME_LEN] = std::array::from_fn(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            });
            for animal in 0..ANIMALS {
                let selector = (animal * 65_536).div_ceil(ANIMALS) as u16;
                genome[1024..1026].copy_from_slice(&selector.to_be_bytes());
                let tree = crate::render_tree(&genome, avatar_svg::Mood::Neutral);
                let (count, leaks) = seam_pixels(&tree);
                assert!(count > 0, "animal {animal}, seed {seed}");
                covered += count;
                bad += leaks;
            }
        }
        assert!(
            bad * 250 <= covered,
            "{bad}/{covered} covered pixels show a seam"
        );
    }

    #[test]
    fn planes_keep_painter_order_on_the_tree_grid() {
        let palette = Palette::of_genome(&[0; GENOME_LEN]);
        let tone = Tone {
            scale: Scale::Fur,
            step: 1.0,
        };
        let planes = [
            Plane {
                points: vec![[128.0, 0.0], [256.0, 256.0], [0.0, 128.0]],
                tone,
            },
            Plane {
                points: vec![[1.0, 2.0], [5.0, 11.0], [0.0, 0.0]],
                tone,
            },
        ];
        let tree = tree(&planes, &palette);
        assert_eq!(tree.extent(), 24_000);
        assert_eq!(tree.primitives.len(), planes.len());
        for (plane, expected) in tree.primitives.iter().zip([
            vec![
                Segment::MoveTo { x: 12_000, y: 0 },
                Segment::LineTo {
                    x: 24_000,
                    y: 24_000,
                },
                Segment::LineTo { x: 0, y: 12_000 },
            ],
            vec![
                Segment::MoveTo { x: 94, y: 188 },
                Segment::LineTo { x: 469, y: 1031 },
                Segment::LineTo { x: 0, y: 0 },
            ],
        ]) {
            let Shape::Path {
                segments,
                closed,
                fill_rule,
            } = &plane.shape
            else {
                panic!("not a polygon")
            };
            assert_eq!(*segments, expected);
            assert!(*closed);
            assert_eq!(*fill_rule, FillRule::NonZero);
            assert_eq!(
                plane.paint,
                Paint::Solid {
                    color: palette.rgb(tone)
                }
            );
        }
    }
}
