use avatar_svg::{wild::GENOME_LEN, Mood};

use crate::{
    animal::{Animal, Body, EarShape, Kind, Mark},
    colour::body_colour,
    data::{self, ANIMALS},
    genes::{self as at, Reader},
    tone::Scale,
    FoldedPaper,
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Rare {
    High,
    Eyes,
    Notch,
    Short,
    Pale,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Coat {
    None,
    DarkSocks,
    PaleSocks,
    DarkSaddle,
    PaleSaddle,
    DarkEars,
    NoChest,
}

fn coats(animal: &Animal, kind: &Kind, body: &Body) -> ([Coat; 8], usize) {
    // A plane that only appears in another mood cannot qualify a coat.
    let planes = body.planes.iter().filter(|q| q.in_mood(Mood::Neutral));
    let mut coats = [Coat::None; 8];
    let mut count = 1;
    if planes.clone().any(|q| q.paw()) {
        coats[count..count + 2].copy_from_slice(&[Coat::DarkSocks, Coat::PaleSocks]);
        count += 2;
    }
    if planes.clone().any(|q| q.flank()) {
        coats[count..count + 3].copy_from_slice(&[
            Coat::DarkSaddle,
            Coat::DarkSaddle,
            Coat::PaleSaddle,
        ]);
        count += 3;
    }
    if kind.ears.as_ref().is_some_and(|ear| {
        ear.planes.is_none_or(|planes| {
            planes
                .iter()
                .any(|q| !q.inner && q.tones()[0].scale == Scale::Fur)
        })
    }) {
        coats[count] = Coat::DarkEars;
        count += 1;
    }
    if animal.plain && planes.clone().any(|q| q.chest()) {
        coats[count] = Coat::NoChest;
        count += 1;
    }
    (coats, count)
}

fn pick_coat(byte: u8, animal: &Animal, kind: &Kind, body: &Body) -> Coat {
    if byte < 56 {
        return Coat::None;
    }
    let (choices, count) = coats(animal, kind, body);
    choices[usize::from(byte - 56) * count / 200]
}

fn rare_choices(g: Reader<'_>, animal: &Animal, kind: &Kind, body: &Body) -> ([Rare; 6], usize) {
    let mut choices = [Rare::High; 6];
    let mut count = 1;
    if animal.iris.is_none() {
        choices[count] = Rare::Eyes;
        count += 1;
    }
    if kind.ears.as_ref().is_some_and(|ear| {
        ear.planes.is_none() && !(ear.shape == EarShape::Point && g.u(at::EAR + 4) < ear.fold)
    }) {
        choices[count] = Rare::Notch;
        count += 1;
    }
    if animal.parts.iter().chain(kind.parts).any(|q| q.short()) {
        choices[count] = Rare::Short;
        count += 1;
    }
    if body
        .planes
        .iter()
        .any(|q| q.pale() && q.in_mood(Mood::Neutral))
    {
        choices[count..count + 2].fill(Rare::Pale);
        count += 2;
    }
    (choices, count)
}

fn has_two_flanks(body: &Body) -> bool {
    body.planes
        .iter()
        .any(|q| q.flank() && q.mirror() && q.in_mood(Mood::Neutral))
}

pub(crate) struct EarGenes {
    pub width: f64,
    pub height: f64,
    pub lean: f64,
    pub turn: f64,
    pub fold: f64,
    pub hole: f64,
}

pub(crate) struct EyeGenes {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub lift: f64,
    pub light: [f64; 2],
    pub size: [f64; 2],
    pub dx: [f64; 2],
    pub dy: [f64; 2],
    pub lid: f64,
    pub slant: f64,
    pub width: f64,
}

pub(crate) struct MouthGenes {
    pub width: f64,
    pub y: f64,
    pub bend: f64,
}

pub(crate) struct Creature<'a> {
    pub genes: Reader<'a>,
    pub animal: Animal,
    pub kind: Kind,
    pub body: Body,
    pub width: f64,
    pub height: f64,
    pub taper: f64,
    pub bulge: f64,
    pub muzzle: f64,
    pub chest: [f64; 2],
    pub length: f64,
    pub body_width: f64,
    pub body_height: f64,
    pub seat: f64,
    pub lean: f64,
    pub head_scale: f64,
    pub head_tilt: f64,
    pub coat: Coat,
    // 0 permits each side, 1 permits the left side, and 2 permits the right side.
    pub saddle_sides: usize,
    pub ear: EarGenes,
    pub eye: EyeGenes,
    pub mouth: MouthGenes,
    pub mark: Mark,
    pub region: [f64; 14],
    pub flip: bool,
    pub rare: Option<Rare>,
    pub rare_side: usize,
    pub rare_size: f64,
}

fn animal_index(genome: &[u8; GENOME_LEN]) -> usize {
    let value = u16::from_be_bytes([genome[at::ANIMAL], genome[at::ANIMAL + 1]]);
    usize::from(value) * ANIMALS.len() / 65_536
}

#[cfg(test)]
pub(crate) fn animal(genome: &[u8; GENOME_LEN]) -> &'static crate::data::storage::PackedAnimal {
    &ANIMALS[animal_index(genome)]
}

struct Selection {
    head_index: usize,
    body_index: usize,
    kind: Kind,
    body: Body,
    coat: Coat,
    mark: Mark,
    rare: Option<Rare>,
}

fn select(g: Reader<'_>, animal: &Animal) -> Selection {
    let total = animal.kinds.iter().fold(0.0, |sum, k| sum + k.weight());
    let target = g.u(at::KIND) * 0.9999;
    let mut cumulative = 0.0;
    let mut head_index = 0;
    for (i, k) in animal.kinds.iter().enumerate() {
        cumulative += k.weight() / total;
        head_index = i;
        if target < cumulative {
            break;
        }
    }
    let kind = animal.kinds[head_index].get();
    let body_index = g.pick(at::POSTURE + 3, animal.bodies.len());
    let body = animal.bodies[body_index].get();
    let coat = pick_coat(g.0[at::POSTURE + 4], animal, &kind, &body);
    let mark = animal.marks[g.pick(at::MARK, animal.marks.len())];

    let rare = (g.0[at::RARE] < 9).then(|| {
        let (choices, count) = rare_choices(g, animal, &kind, &body);
        choices[g.pick(at::RARE + 1, count)]
    });

    Selection {
        head_index,
        body_index,
        kind,
        body,
        coat,
        mark,
        rare,
    }
}

pub(crate) fn description(genome: &[u8; GENOME_LEN]) -> FoldedPaper {
    let index = animal_index(genome);
    let selected = select(Reader(genome), &ANIMALS[index].get());
    FoldedPaper {
        animal: data::name(index),
        head: selected.head_index,
        body: selected.body_index,
        marking: match selected.mark {
            Mark::None => "none",
            Mark::Blaze => "blaze",
            Mark::Patch => "patch",
            Mark::Cheeks => "cheeks",
            Mark::Crown => "crown",
            Mark::Stripes => "stripes",
            Mark::Half => "half",
            Mark::Tips => "tips",
        },
        coat: match selected.coat {
            Coat::None => "none",
            Coat::DarkSocks => "dark socks",
            Coat::PaleSocks => "pale socks",
            Coat::DarkSaddle => "dark saddle",
            Coat::PaleSaddle => "pale saddle",
            Coat::DarkEars => "dark ears",
            Coat::NoChest => "no chest marking",
        },
        rare: selected.rare.map(|rare| match rare {
            Rare::High => "raised eye",
            Rare::Eyes => "pale iris",
            Rare::Notch => "ear notch",
            Rare::Short => "short part",
            Rare::Pale => "pale patch",
        }),
        body_rgb: body_colour(genome),
    }
}

pub(crate) fn decode(genome: &[u8; GENOME_LEN]) -> Creature<'_> {
    let g = Reader(genome);
    let animal = ANIMALS[animal_index(genome)].get();
    let Selection {
        kind,
        body,
        coat,
        mark,
        rare,
        ..
    } = select(g, &animal);
    let bones = &animal.bones;
    let build = g.soft(at::BUILD);
    let age = g.soft(at::BUILD + 1);
    let length = g.soft(at::BUILD + 2);
    let bone_offset = at::BONES;
    let eye = at::EYE;

    Creature {
        genes: g,
        width: 1.0 + bones.width * (0.09 * build - 0.03 * length + 0.06 * g.soft(bone_offset)),
        height: 1.0 + bones.height * (0.045 * age + 0.07 * g.soft(bone_offset + 1)),
        taper: bones.taper * (-0.03 * age + 0.065 * g.soft(bone_offset + 2)),
        bulge: bones.bulge * (-0.03 * age + 0.02 * build + 0.045 * g.soft(bone_offset + 3)),
        muzzle: 1.0 + bones.muzzle * (0.19 * g.soft(bone_offset + 5) - 0.03 * age),
        chest: [
            1.0 - 0.36 * g.u(bone_offset + 6),
            1.0 - 0.46 * g.u(bone_offset + 7),
        ],
        length,
        body_width: body.width
            * (1.0
                + 0.6 * bones.body * (0.15 * build + 0.03 * age + 0.13 * g.soft(bone_offset + 4))),
        body_height: 1.0 - 0.025 * age + 0.12 * g.soft(at::POSTURE),
        seat: 0.13 * g.soft(at::POSTURE + 1),
        lean: 3.0 * g.soft(at::POSTURE + 2),
        head_scale: 1.0 + 0.13 * g.soft(at::POSTURE + 5) + 0.03 * age,
        head_tilt: 9.0 * g.soft(at::POSTURE + 6),
        coat,
        saddle_sides: if has_two_flanks(&body) {
            g.pick(at::POSTURE + 7, 3)
        } else {
            0
        },
        ear: EarGenes {
            width: (0.5 + 0.22 * build + 0.5 * g.soft(at::EAR)).clamp(-0.22, 1.22),
            height: (0.5 + 0.4 * length + 0.4 * g.soft(at::EAR + 1)).clamp(-0.22, 1.22),
            lean: g.u(at::EAR + 2),
            turn: g.u(at::EAR + 3),
            fold: g.u(at::EAR + 4),
            hole: g.u(at::EAR_IN),
        },
        eye: EyeGenes {
            x: 1.5 * g.soft(eye),
            y: 0.35 * -age + 0.65 * g.soft(eye + 1),
            radius: 1.05 - 0.07 * age + 0.2 * g.soft(eye + 2),
            lift: g.u(eye + 3),
            light: [g.s(eye + 4), g.s(eye + 5)],
            size: std::array::from_fn(|s| 1.0 + 0.045 * g.soft(eye + 6 + s)),
            dx: std::array::from_fn(|s| 1.3 * g.soft(eye + 8 + s)),
            dy: std::array::from_fn(|s| 1.3 * g.soft(eye + 10 + s)),
            lid: (0.62 * g.u(at::EYE_LID) - 0.2).max(0.0),
            slant: 0.2 * g.s(at::EYE_SLANT),
            width: 1.0 + 0.13 * g.soft(at::EYE_WIDTH),
        },
        mouth: MouthGenes {
            width: 1.0 + 0.2 * g.soft(at::MOUTH),
            y: g.s(at::MOUTH + 1) * 2.0,
            bend: g.s(at::MOUTH + 2),
        },
        mark,
        region: std::array::from_fn(|i| g.s(at::REGION + i)),
        flip: g.bit(at::FLIP),
        rare,
        rare_side: usize::from(g.bit(at::RARE + 2)),
        rare_size: g.u(at::RARE + 3),
        animal,
        kind,
        body,
    }
}

impl Creature<'_> {
    pub fn rare_on(&self, feature: Rare, side: usize) -> bool {
        self.rare == Some(feature) && self.rare_side == side
    }

    pub fn ear_corner(&self, side: usize, i: usize) -> f64 {
        let left = self.genes.s(at::EAR_LEFT + i);
        if side == 0 {
            left
        } else {
            left * 0.8 + self.genes.s(at::EAR_RIGHT + i) * 0.3
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{body, colour::Palette, scene::tests::sample, skull};

    #[test]
    fn offered_traits_change_the_neutral_drawing() {
        for (index, species) in ANIMALS.iter().enumerate() {
            let word = (((2 * index + 1) * 32_768) / ANIMALS.len()) as u16;
            for seed in 1..=16 {
                let mut genome = sample(seed);
                genome[at::ANIMAL..at::ANIMAL + 2].copy_from_slice(&word.to_be_bytes());
                let palette = Palette::of_genome(&genome);
                let mut p = decode(&genome);
                let chin = skull::chin(&p);
                let draw = |p: &Creature<'_>| body::whole(p, chin, Mood::Neutral, &palette);
                p.coat = Coat::None;
                p.rare = None;
                let base = draw(&p);
                let (coats, count) = coats(&p.animal, &p.kind, &p.body);
                let sides = if has_two_flanks(&p.body) { 3 } else { 1 };
                for coat in &coats[1..count] {
                    p.coat = *coat;
                    for side in 0..sides {
                        p.saddle_sides = side;
                        assert!(
                            draw(&p) != base,
                            "{} seed {seed}: coat {} side {side}",
                            species.name,
                            *coat as u8
                        );
                    }
                }
                p.coat = Coat::None;
                let (features, count) = rare_choices(p.genes, &p.animal, &p.kind, &p.body);
                for feature in &features[..count] {
                    p.rare = Some(*feature);
                    for side in 0..2 {
                        p.rare_side = side;
                        assert!(
                            draw(&p) != base,
                            "{} seed {seed}: rare {} side {side}",
                            species.name,
                            *feature as u8
                        );
                    }
                }
                p.rare = None;
                p.mark = Mark::None;
                let plain = draw(&p);
                for &mark in p.animal.marks.iter().filter(|&&mark| mark != Mark::None) {
                    p.mark = mark;
                    assert!(
                        draw(&p) != plain,
                        "{} seed {seed}: mark {}",
                        species.name,
                        mark as u8
                    );
                }
            }
        }
    }
}
