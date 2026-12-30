//! Checks on many prints of every family.

use std::{collections::BTreeSet, ops::RangeInclusive, thread};

use avatar_svg::{wild::probe_genome, Mood, Paint, Primitive, RenderTree, Rgb, Segment, Shape};

use crate::{
    decode,
    genes::{Genes, FAMILY, GROUND, INK_RANKS, OWN, OWN_LEN},
    path::{Contour, Step},
    render::{self, least},
    render_tree, Family, GENOME_LEN, MOODS,
};

/// Full detail, the sizes apps draw an avatar at in lists and in the dock,
/// one just below the size where detail is left out, and one above it.
const SIZES: [u32; 6] = [0, 24, 28, 48, 96, 256];

/// The canvas in the hundredths of a unit that a tree holds.
const CANVAS: RangeInclusive<f64> = 0.0..=24_000.0;

type Genome = [u8; GENOME_LEN];

/// The genome with the two bytes that pick the family set to `family`.
fn set_family(mut genome: Genome, family: Family) -> Genome {
    let count = Family::ALL.len();
    let index = Family::ALL.iter().position(|&f| f == family).unwrap();
    let middle = (2 * index + 1) * 0x8000 / count;
    genome[FAMILY..FAMILY + 2].copy_from_slice(&(middle as u16).to_be_bytes());
    assert_eq!(decode(&genome).family, family);
    genome
}

/// A random genome made of 0x00 and 0xFF alone, so that nearly every length
/// and count in the pattern is the smallest or the largest it can be.
fn extreme_genome(seed: u64) -> Genome {
    probe_genome(seed).map(|byte| if byte % 2 == 0 { 0x00 } else { 0xFF })
}

/// The genomes one family is checked on.
fn genomes(family: Family) -> impl Iterator<Item = (String, Genome)> {
    let random = (0..300).map(|seed| (format!("random {seed}"), probe_genome(seed)));
    let extreme = (0..60).map(|seed| (format!("extreme {seed}"), extreme_genome(seed)));
    let even = [0x00, 0xFF].map(|byte| (format!("only {byte:#04X}"), [byte; GENOME_LEN]));
    random
        .chain(extreme)
        .chain(even)
        .map(move |(name, genome)| (format!("{family:?}, {name}"), set_family(genome, family)))
}

/// Runs a check on every family, each on its own thread.
fn for_every_family(check: impl Fn(Family) + Sync) {
    thread::scope(|scope| {
        for family in Family::ALL {
            let check = &check;
            scope.spawn(move || check(family));
        }
    });
}

fn shape_segments(shape: &Shape) -> impl Iterator<Item = &Segment> {
    let Shape::CompoundPath { subpaths, .. } = shape else {
        panic!("a print is drawn from compound paths alone")
    };
    subpaths.iter().flat_map(|subpath| &subpath.segments)
}

/// Every coordinate pair of a shape, those of the curves' handles included.
fn points(shape: &Shape) -> Vec<(i64, i64)> {
    let mut points = Vec::new();
    for segment in shape_segments(shape) {
        match *segment {
            Segment::MoveTo { x, y } | Segment::LineTo { x, y } => points.push((x, y)),
            Segment::CubicTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => points.extend([(cp1x, cp1y), (cp2x, cp2y), (x, y)]),
        }
    }
    points
}

/// Points on the shape's own line, close enough together to find how far it
/// reaches. The handles of a curve may lie farther out than the curve.
fn line_points(shape: &Shape) -> Vec<(f64, f64)> {
    let pair = |x: i64, y: i64| (x as f64, y as f64);
    let mut line = Vec::new();
    let mut last = (0.0, 0.0);
    for segment in shape_segments(shape) {
        let to = match *segment {
            Segment::MoveTo { x, y } | Segment::LineTo { x, y } => pair(x, y),
            Segment::CubicTo {
                cp1x,
                cp1y,
                cp2x,
                cp2y,
                x,
                y,
            } => {
                let (a, b, to) = (pair(cp1x, cp1y), pair(cp2x, cp2y), pair(x, y));
                line.extend((1..32).map(|k| {
                    let t = f64::from(k) / 32.0;
                    let s = 1.0 - t;
                    let share = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
                    let at = |p: [f64; 4]| (0..4).map(|i| share[i] * p[i]).sum::<f64>();
                    (at([last.0, a.0, b.0, to.0]), at([last.1, a.1, b.1, to.1]))
                }));
                to
            }
        };
        line.push(to);
        last = to;
    }
    line
}

fn shows(tree: &RenderTree, colour: Rgb) -> bool {
    tree.primitives.iter().any(|primitive| {
        primitive.paint == Paint::Solid { color: colour }
            || primitive
                .stroke
                .is_some_and(|stroke| stroke.color == colour)
    })
}

fn is_finite(contour: &Contour) -> bool {
    let start = [contour.start];
    let steps = contour.steps.iter().flat_map(|step| match *step {
        Step::Line(p) => vec![p],
        Step::Cubic(a, b, c) => vec![a, b, c],
    });
    start
        .into_iter()
        .chain(steps)
        .all(|(x, y)| x.is_finite() && y.is_finite())
}

/// Checks one genome at every size in every mood: there is a pattern, the
/// print has the identity colour in it, and nothing leaves the canvas.
fn check_print(name: &str, genome: &Genome) {
    let traits = decode(genome);
    let inks = traits.family.inks(genome);
    for px in SIZES {
        // The tree holds whole numbers, in which an undefined coordinate
        // would look like any other, so the pattern is checked before.
        let layers = traits.family.draw(Genes(genome), &inks, least(px));
        let name = format!("{name} at {px} px");
        let mut contours = layers.iter().flat_map(|layer| &layer.contours).peekable();
        assert!(contours.peek().is_some(), "{name}: a bare disc");
        assert!(contours.all(is_finite), "{name}: an undefined coordinate");
        for (_, mood) in MOODS {
            let tree = render::tree(&layers, &inks, mood);
            assert!(
                shows(&tree, traits.identity),
                "{name}: no identity colour in {mood:?}"
            );
            assert_eq!(
                tree.primitives[0].paint,
                Paint::Solid {
                    color: traits.ground
                },
                "{name}: the ground in {mood:?}"
            );
            // A clip hides what a layer has outside the print. What has no
            // clip is the print's own outline and the line beside it.
            let free: Vec<_> = tree
                .primitives
                .iter()
                .filter(|p| p.clip.is_none())
                .collect();
            for primitive in &tree.primitives {
                match &primitive.clip {
                    Some(clip) => assert!(
                        free.iter().any(|ground| ground.shape == *clip),
                        "{name}: a clip that is no outline in {mood:?}"
                    ),
                    None => {
                        let reach = primitive.stroke.map_or(0.0, |s| s.width as f64 / 2.0);
                        for (x, y) in line_points(&primitive.shape) {
                            assert!(
                                [x - reach, x + reach, y - reach, y + reach]
                                    .iter()
                                    .all(|v| CANVAS.contains(v)),
                                "{name}: ({x}, {y}) is outside the canvas in {mood:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn every_print_has_a_pattern_and_the_identity_colour_and_stays_on_the_canvas() {
    for_every_family(|family| {
        for (name, genome) in genomes(family) {
            check_print(&name, &genome);
        }
    });
}

/// Genomes that need the rules for a rare print. Without them, the first two
/// lists would draw prints without the identity colour, and the others bare
/// discs in small pictures.
#[test]
fn rare_prints_have_a_pattern_and_the_identity_colour() {
    let tiles = [1886, 3860, 5061, 6150, 9020, 10021, 11814];
    let dots = [569, 6750, 8359, 47719, 52357];
    let bare_dots = [67, 174, 223, 382, 725, 988];
    let random = |family: Family, seed: u64| (family, seed, probe_genome(seed));
    let extreme = |family: Family, seed: u64| (family, seed, extreme_genome(seed));
    let genomes = (tiles.map(|seed| random(Family::Tiles, seed)).into_iter())
        .chain(dots.map(|seed| random(Family::Dots, seed)))
        .chain(bare_dots.map(|seed| extreme(Family::Dots, seed)));
    for (family, seed, genome) in genomes {
        let genome = set_family(genome, family);
        check_print(&format!("{family:?} {seed}"), &genome);
    }
}

#[test]
fn no_line_is_thinner_than_a_pixel_in_a_small_picture() {
    for_every_family(|family| {
        for (name, genome) in genomes(family) {
            for px in [28, 48] {
                let tree = render_tree(&genome, Mood::Neutral, px);
                for stroke in tree.primitives.iter().filter_map(|p| p.stroke) {
                    assert!(
                        stroke.width * i64::from(px) >= tree.extent(),
                        "{name} at {px} px: a line {} hundredths wide",
                        stroke.width
                    );
                }
            }
        }
    });
}

/// The pieces of a print: the outline of each and the layers in it.
fn pieces(tree: &RenderTree) -> Vec<(&Primitive, Vec<&Primitive>)> {
    let mut pieces: Vec<(&Primitive, Vec<&Primitive>)> = Vec::new();
    for primitive in &tree.primitives {
        if primitive.clip.is_some() {
            pieces.last_mut().unwrap().1.push(primitive);
        } else if primitive.paint != Paint::None {
            pieces.push((primitive, Vec::new()));
        }
    }
    pieces
}

/// Checks that `layers` are the layers of a neutral print, made smaller and
/// moved as a whole.
fn assert_same_pattern(name: &str, neutral: &[&Primitive], layers: &[&Primitive]) {
    assert_eq!(layers.len(), neutral.len(), "{name}: layers");
    let all = |layers: &[&Primitive]| -> Vec<(i64, i64)> {
        layers.iter().flat_map(|p| points(&p.shape)).collect()
    };
    let (from, to) = (all(neutral), all(layers));
    assert_eq!(from.len(), to.len(), "{name}: coordinates");
    let ends = |points: &[(i64, i64)]| {
        let xs = points.iter().map(|p| p.0);
        (xs.clone().min().unwrap() as f64, xs.max().unwrap() as f64)
    };
    let ((left, right), (new_left, new_right)) = (ends(&from), ends(&to));
    let scale = (new_right - new_left) / (right - left);
    assert!((0.7..=1.0).contains(&scale), "{name}: scale {scale}");
    let top = to[0].1 as f64 - from[0].1 as f64 * scale;
    for (a, b) in from.iter().zip(&to) {
        let x = (a.0 as f64 - left) * scale + new_left;
        let y = a.1 as f64 * scale + top;
        // Each coordinate is rounded by itself, and so are those that the
        // scale and the shift are worked out from.
        assert!(
            (x - b.0 as f64).abs() < 4.0 && (y - b.1 as f64).abs() < 4.0,
            "{name}: {a:?} became {b:?}, not ({x}, {y})"
        );
    }
    for (a, b) in neutral.iter().zip(layers) {
        assert_eq!(a.paint, b.paint, "{name}: a layer's ink");
        assert_eq!(
            shape_segments(&a.shape).count(),
            shape_segments(&b.shape).count(),
            "{name}: a layer's segments"
        );
        let line = |p: &Primitive| p.stroke.map(|s| (s.color, s.cap, s.join));
        assert_eq!(line(a), line(b), "{name}: a layer's line");
        if let (Some(a), Some(b)) = (a.stroke, b.stroke) {
            let width = a.width as f64 * scale;
            assert!((width - b.width as f64).abs() < 2.0, "{name}: line width");
        }
    }
}

#[test]
fn a_mood_changes_only_the_outline_the_size_and_the_place_of_a_print() {
    for_every_family(|family| {
        for seed in 0..12 {
            let genome = set_family(probe_genome(seed), family);
            for px in [0, 28] {
                let neutral = render_tree(&genome, Mood::Neutral, px);
                let [(ground, neutral)] = &pieces(&neutral)[..] else {
                    panic!("the neutral print is one piece")
                };
                let mut outlines = BTreeSet::new();
                for (mood_name, mood) in MOODS {
                    let name = format!("{family:?} {seed} at {px} px, {mood_name}");
                    let tree = render_tree(&genome, mood, px);
                    let pieces = pieces(&tree);
                    let count = if mood == Mood::Blocked { 2 } else { 1 };
                    assert_eq!(pieces.len(), count, "{name}: pieces");
                    for (outline, layers) in &pieces {
                        assert_eq!(outline.paint, ground.paint, "{name}: the ground");
                        assert_same_pattern(&name, neutral, layers);
                    }
                    outlines.insert(points(&pieces[0].0.shape));
                }
                assert_eq!(outlines.len(), MOODS.len(), "two moods look alike");
            }
        }
    });
}

/// Every byte the generator does not document as read may change without
/// changing the print, so that a later version can give it a meaning.
#[test]
fn the_other_bytes_of_the_genome_change_nothing() {
    // The identity colour, which every type reads the same way.
    const COLOUR: RangeInclusive<usize> = 160..=162;
    const COLOUR_SCHEME: usize = 16_002;
    let read = |i: usize| {
        (FAMILY..FAMILY + 2).contains(&i)
            || i == GROUND
            || (INK_RANKS..INK_RANKS + 32).contains(&i)
            || (OWN..OWN + OWN_LEN).contains(&i)
            || COLOUR.contains(&i)
    };
    for_every_family(|family| {
        for seed in 0..12 {
            let genome = set_family(probe_genome(seed), family);
            let other = std::array::from_fn(|i| match genome[i] {
                byte if read(i) => byte,
                byte if i == COLOUR_SCHEME => byte ^ 0b1111_1110,
                byte => !byte,
            });
            assert_eq!(decode(&genome), decode(&other), "{family:?} {seed}");
            for (px, mood) in [(0, Mood::Neutral), (28, Mood::Blocked)] {
                assert!(
                    render_tree(&genome, mood, px) == render_tree(&other, mood, px),
                    "{family:?} {seed} at {px} px"
                );
            }
        }
    });
}
