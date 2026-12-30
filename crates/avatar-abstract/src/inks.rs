//! The inks a pattern is printed in.
//!
//! The identity colour is the ground of the print or the first ink on it.
//! The others come from a chart made by hand, because inks computed from
//! one hue look alike on every print. The genome ranks the chart, and an
//! ink is taken only if it stands clear of the ground and of the inks taken
//! before it.

use avatar_svg::wild::{decode_genome_in, oklab, palette, render::css_rgb, Scheme, GENOME_LEN};
use avatar_svg::Rgb;

use crate::genes;

const fn rgb(hex: u32) -> Rgb {
    Rgb {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

const PAPERS: usize = 8;
const DEEPS: usize = 8;

/// Eight papers, eight deep inks, and the bright ones.
const CHART: [Rgb; 32] = [
    rgb(0xF7F0E1), // cream
    rgb(0xFBE3AC), // butter
    rgb(0xF9D7E5), // blush
    rgb(0xCDECDF), // mint
    rgb(0xD5E6F9), // sky
    rgb(0xDFD5F8), // lilac
    rgb(0xF0DCC3), // sand
    rgb(0xF6CDB8), // peach
    rgb(0x1F3E76), // navy
    rgb(0x3D2A6C), // aubergine
    rgb(0x12594A), // forest
    rgb(0x7B2941), // burgundy
    rgb(0x282522), // charcoal
    rgb(0x51301F), // cocoa
    rgb(0x103F55), // petrol
    rgb(0x5E2150), // plum
    rgb(0xEA6D55), // coral
    rgb(0xEC8D35), // tangerine
    rgb(0xE2B039), // mustard
    rgb(0xE67FB5), // pink
    rgb(0xA57CE2), // violet
    rgb(0x3D94E4), // blue
    rgb(0x2FB396), // teal
    rgb(0xD9432F), // tomato
    rgb(0xC84C78), // rose
    rgb(0x7389EC), // periwinkle
    rgb(0x46BDCB), // turquoise
    rgb(0xBB7A30), // ochre
    rgb(0x8DB14A), // leaf
    rgb(0xF4A9A0), // salmon
    rgb(0x8C5AA8), // grape
    rgb(0xF5CF4E), // lemon
];

/// How many inks a pattern gets on top of its ground.
pub const FIGURE: usize = 4;

#[derive(Clone, Debug)]
pub struct Inks {
    pub identity: Rgb,
    /// The colour of the disc.
    pub ground: Rgb,
    /// The inks on the ground, the leading one first. The first is the
    /// identity colour unless that is the ground.
    pub figure: [Rgb; FIGURE],
}

/// The distance between two colours in OKLab. Black and white are 1 apart.
fn distance(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (oklab::oklab(a), oklab::oklab(b));
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

pub fn lightness(colour: Rgb) -> f64 {
    oklab::oklab(colour)[0]
}

/// The colour `t` of the way from `a` to `b`, mixed as light looks mixed.
pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let (a, b) = (oklab::oklab(a), oklab::oklab(b));
    let at = |i: usize| a[i] + (b[i] - a[i]) * t;
    let (x, y) = (at(1), at(2));
    let chroma = (x * x + y * y).sqrt();
    oklab::srgb(oklab::Oklch {
        lightness: at(0).clamp(0.0, 1.0),
        chroma,
        hue: if chroma > 0.0 {
            avatar_svg::wild::math::atan2(y, x)
        } else {
            0.0
        },
    })
}

/// The colour every type draws this genome in.
fn identity(genome: &[u8; GENOME_LEN]) -> Rgb {
    let creature = decode_genome_in(genome, Scheme::of_genome(genome));
    let colours = match &creature.tog {
        Some(tog) => palette::resolve_tog(tog),
        None => palette::resolve(creature.recipe, creature.hue),
    };
    css_rgb(&colours.body)
}

impl Inks {
    /// The inks for one family. `calm_ground` asks for the identity colour as
    /// the ground, for a family whose figure would leave too little of it.
    pub fn of_genome(genome: &[u8; GENOME_LEN], calm_ground: bool) -> Self {
        let identity = identity(genome);
        let mut ranked: Vec<usize> = (0..CHART.len()).collect();
        ranked.sort_by_key(|&i| std::cmp::Reverse(genome[genes::INK_RANKS + i]));

        // The ground must let the identity colour stand out, so a paper is
        // no choice for a pale identity, nor a deep ink for a dark one.
        let clear = |ink: Rgb| (lightness(ink) - lightness(identity)).abs() >= 0.22;
        let first = |mut wanted: std::ops::Range<usize>| {
            ranked
                .iter()
                .copied()
                .find(|&i| wanted.contains(&i) && clear(CHART[i]))
                .or_else(|| wanted.find(|&i| clear(CHART[i])))
                .map(|i| CHART[i])
        };
        let (papers, deeps) = (0..PAPERS, PAPERS..PAPERS + DEEPS);
        let ground = match genome[genes::GROUND] {
            _ if calm_ground => None,
            0..=114 => None,
            115..=184 => first(papers.clone()).or_else(|| first(deeps.clone())),
            _ => first(deeps).or_else(|| first(papers)),
        }
        .unwrap_or(identity);

        let mut figure = Vec::with_capacity(FIGURE);
        if ground != identity {
            figure.push(identity);
        }
        // Each pass asks for a little less, so that the list always fills.
        for ease in [1.0, 0.75, 0.5, 0.0] {
            for &i in &ranked {
                let ink = CHART[i];
                // The first ink on the identity colour carries the pattern.
                let step = if figure.is_empty() { 0.26 } else { 0.12 };
                if figure.len() < FIGURE
                    && (lightness(ink) - lightness(ground)).abs() >= step * ease
                    && distance(ink, ground) >= 0.2 * ease
                    && distance(ink, identity) >= 0.12 * ease
                    && figure
                        .iter()
                        .all(|&f| f != ink && distance(ink, f) >= 0.15 * ease)
                {
                    figure.push(ink);
                }
            }
        }
        Self {
            identity,
            ground,
            figure: figure.try_into().expect("the last pass takes any ink"),
        }
    }

    /// The `i`-th ink on the ground; the list starts again at its end.
    pub fn ink(&self, i: usize) -> Rgb {
        self.figure[i % FIGURE]
    }

    /// Whether the first ink on the ground is the identity colour.
    pub fn carries_identity(&self) -> bool {
        self.ground != self.identity
    }

    /// Picks one of the first `used` inks for one of many small elements.
    /// `u` is 0 to 1. The identity colour gets more than half of them if it
    /// is not the ground, so that a pattern of thin lines still shows it.
    pub fn throw(&self, u: f64, used: usize) -> usize {
        const LEAD: f64 = 0.58;
        let among = |u: f64, n: usize| ((u * n as f64) as usize).min(n - 1);
        if !self.carries_identity() {
            among(u, used)
        } else if u < LEAD || used < 2 {
            0
        } else {
            1 + among((u - LEAD) / (1.0 - LEAD), used - 1)
        }
    }

    /// The ink for a line beside the print: the one in the middle between
    /// black and white, so that it shows on a light and on a dark page. The
    /// identity colour goes first if it does.
    pub fn beside(&self) -> Rgb {
        let off = |c: Rgb| (lightness(c) - 0.62).abs();
        if off(self.identity) < 0.18 {
            return self.identity;
        }
        self.figure
            .into_iter()
            .chain([self.ground])
            .reduce(|a, b| if off(b) < off(a) { b } else { a })
            .expect("a pattern has inks")
    }
}
