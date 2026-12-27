use super::{Face, Head};
use crate::{
    animal::{tone, Mark},
    colour::Palette,
    decode::{Creature, Rare},
    genes as at,
    geom::{holds, Point},
    mood::{self, Eye},
    tone::{Scale, Tone},
};

const INK: Tone = tone(Scale::Ink, 0.0);
const DISC: [Point; 8] = [
    [-0.42, -1.0],
    [0.42, -1.0],
    [1.0, -0.4],
    [1.0, 0.42],
    [0.42, 1.0],
    [-0.42, 1.0],
    [-1.0, 0.42],
    [-1.0, -0.4],
];

fn side_sign(side: usize) -> f64 {
    if side == 0 {
        -1.0
    } else {
        1.0
    }
}

fn eye_centres(p: &Creature<'_>, [ex, ey]: Point, lift: f64) -> [Point; 2] {
    std::array::from_fn(|side| {
        let high = if p.rare_on(Rare::High, side) {
            6.0 + 3.0 * p.rare_size
        } else {
            0.0
        };
        crate::skull::shape(
            p,
            [
                128.0 + side_sign(side) * (128.0 - ex) + p.eye.dx[side],
                ey + lift + p.eye.dy[side] - high,
            ],
        )
    })
}

impl Face {
    fn eye_tones(&self, p: &Creature<'_>, centre: Point, side: usize, shut: bool) -> (Tone, Tone) {
        let a = &p.animal;
        let mut lid = if let Some(lids) = a.lid {
            lids[side]
        } else if a.disc {
            tone(
                if shut { Scale::Fur } else { Scale::Pale },
                1.0 + side as f64,
            )
        } else {
            tone(Scale::Fur, (1 + side + usize::from(shut)) as f64)
        };
        let half = p.mark == Mark::Half && side == 1;
        if half {
            lid = tone(Scale::Mark, if shut && !a.disc { 3.0 } else { 2.0 });
        }
        // Use the mean step so light on one side does not hide the other eye.
        let mut ground = tone(Scale::Fur, 1.5);
        for ([left, right], _) in &self.folds {
            let plane = if side == 0 { left } else { right };
            if holds(&plane.points, centre) {
                ground = if half {
                    tone(Scale::Mark, right.tone.step)
                } else {
                    tone(left.tone.scale, (left.tone.step + right.tone.step) / 2.0)
                };
            }
        }
        for mark in &self.markings {
            if holds(&mark.points, centre) {
                lid = mark.lid_tone;
                ground = tone(lid.scale, mark.mean_step);
            }
        }
        if let Some([left, right]) = a.lid {
            if ground.scale == Scale::Fur && left.scale == Scale::Fur {
                ground.step = ground.step.max((left.step + right.step) / 2.0);
            }
        }
        (lid, ground)
    }

    fn disc(
        &self,
        p: &Creature<'_>,
        centre: Point,
        radius: f64,
        sign: f64,
        bumps: &[Vec<Point>],
    ) -> Vec<Point> {
        let radius = radius * 1.36;
        DISC.into_iter()
            .enumerate()
            .map(|(i, [x, y])| {
                let x = sign
                    * radius
                    * p.eye.width
                    * x
                    * (1.0 + 0.06 * p.genes.s(at::EYE_OUTLINE + i * 2));
                let y = radius * y * (1.0 + 0.06 * p.genes.s(at::EYE_OUTLINE + 1 + i * 2));
                let mut scale = 1.0;
                loop {
                    let point = [centre[0] + x * scale, centre[1] + y * scale];
                    // Move corners in so the disc stays on a narrow face.
                    if bumps.iter().any(|z| holds(z, point))
                        || self
                            .folds
                            .iter()
                            .any(|(pair, _)| pair.iter().any(|z| holds(&z.points, point)))
                    {
                        break point;
                    }
                    scale -= 0.09;
                    if scale <= 0.7 {
                        break point;
                    }
                }
            })
            .collect()
    }
}

impl Head<'_, '_> {
    pub(super) fn eyes(
        &mut self,
        eye_location: Point,
        radius: f64,
        face: &Face,
        bumps: &[Vec<Point>],
        palette: &Palette,
    ) {
        let p = self.p;
        let eye = self.pose.eye;
        let shut = eye == Eye::Shut;
        let centres = eye_centres(p, eye_location, self.lift);
        let position = self.position();
        let ink_lightness = palette.lightness(INK);
        let mut low_contrast = centres.map(|centre| {
            let centre = position(centre);
            let ground = self
                .out
                .iter()
                .rev()
                .find(|plane| holds(&plane.points, centre))
                .map_or(tone(Scale::Fur, 1.5), |plane| plane.tone);
            // Keep a margin because sRGB rounding can decrease contrast.
            palette.lightness(ground) - ink_lightness < 0.25
        });
        if p.mark != Mark::Half
            && !centres
                .iter()
                .any(|&centre| face.markings.iter().any(|mark| holds(&mark.points, centre)))
        {
            // Use the same discs if the two eyes are not on a marking.
            low_contrast = [low_contrast[0] || low_contrast[1]; 2];
        }
        for (side, centre) in centres.into_iter().enumerate() {
            let sign = side_sign(side);
            let radius = radius * p.eye.size[side];
            let e = mood::eye(eye, centre, radius, sign, &p.eye, p.genes);
            let (mut lid, ground) = face.eye_tones(p, centre, side, shut);
            // A light disc helps the reader see the eye on dark fur at small sizes.
            let dim = p.animal.iris.is_none()
                && (low_contrast[side] || palette.lightness(ground) - ink_lightness < 0.3);
            if dim {
                self.put(
                    face.disc(p, centre, radius, sign, bumps),
                    tone(Scale::Pale, if side == 0 { 1.4 } else { 2.0 }),
                    true,
                );
                lid = tone(Scale::Pale, if side == 0 { 2.2 } else { 2.7 });
            }
            if let Some(points) = e.lid {
                self.put(points.to_vec(), lid, true);
            }
            self.put(e.ink.to_vec(), INK, true);
            if (p.animal.iris.is_some() || p.rare_on(Rare::Eyes, side)) && !shut && eye != Eye::Joy
            {
                let [x, y] = e
                    .ink
                    .iter()
                    .fold([0.0, 0.0], |[x, y], q| [x + q[0] / 8.0, y + q[1] / 8.0]);
                for (k, t) in [
                    (
                        0.8,
                        p.animal
                            .iris
                            .unwrap_or(tone(Scale::Pale, 1.0 + p.rare_size)),
                    ),
                    (0.44, INK),
                ] {
                    self.put(
                        e.ink
                            .iter()
                            .map(|v| [x + (v[0] - x) * k, y + (v[1] - y) * k])
                            .collect(),
                        t,
                        true,
                    );
                }
            }
            if let Some(light) = e.light {
                self.put(light.to_vec(), tone(Scale::Light, 0.0), true);
            }
            if let Some(brow) = e.brow {
                self.put(
                    brow.to_vec(),
                    if dim { tone(Scale::Pale, 1.4) } else { INK },
                    true,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, geom::rot, head, scene::tests::sample};
    use avatar_svg::{wild::oklab::oklab, Mood};
    use std::collections::BTreeMap;

    fn contains(polygon: &[Point], [x, y]: Point) -> bool {
        polygon.iter().zip(polygon.iter().cycle().skip(1)).fold(
            false,
            |inside, (&[ax, ay], &[bx, by])| {
                if (ay > y) != (by > y) && x < ax + (bx - ax) * (y - ay) / (by - ay) {
                    !inside
                } else {
                    inside
                }
            },
        )
    }

    #[test]
    fn open_eye_ink_contrasts_with_its_ground() {
        let mut disc_genomes = 0;
        let mut discs_by_scheme = [0; 2];
        let mut least = (f64::INFINITY, 0, 0, "", None);
        let mut low_by_animal = BTreeMap::<_, usize>::new();
        let mut missing_ground = 0;
        for seed in 0..2000 {
            let mut genome = sample(seed);
            let mut any_disc = false;
            let mut plane_counts = [0; 2];
            for (scheme, disc_count) in discs_by_scheme.iter_mut().enumerate() {
                genome[16002] = (genome[16002] & !1) | scheme as u8;
                let p = decode::decode(&genome);
                let palette = Palette::of_genome(&genome);
                let drawing = head::head(&p, Mood::Neutral, &palette);
                plane_counts[scheme] = drawing.len();
                let pose = mood::pose(Mood::Neutral);
                let turn = rot(Head::angle(&p, &pose), [128.0, 200.0]);
                let centres =
                    eye_centres(&p, Head::eye_location(&p), Head::eye_lift(&p, &pose)).map(turn);
                let glints: Vec<_> = drawing
                    .windows(2)
                    .enumerate()
                    .filter_map(|(i, pair)| {
                        (pair[0].tone == INK
                            && pair[0].points.len() == 8
                            && pair[1].tone == tone(Scale::Light, 0.0)
                            && pair[1].points.len() == 4)
                            .then_some(i)
                    })
                    .collect();
                assert_eq!(
                    glints.len(),
                    2,
                    "open eyes of {} seed {seed}",
                    p.animal.name
                );
                let mut has_disc = false;
                for (side, pupil) in glints.into_iter().enumerate() {
                    let ink_index = pupil
                        - if p.animal.iris.is_some() || p.rare_on(Rare::Eyes, side) {
                            2
                        } else {
                            0
                        };
                    let ink = &drawing[ink_index];
                    assert_eq!(ink.tone, INK);
                    let point = centres[side];
                    let ground = drawing[..ink_index]
                        .iter()
                        .rev()
                        .find(|plane| contains(&plane.points, point));
                    if let Some(plane) = ground {
                        let disc_tone = tone(Scale::Pale, if side == 0 { 1.4 } else { 2.0 });
                        let disc = plane.tone == disc_tone
                            && plane.points.len() == 8
                            && std::ptr::eq(plane, &drawing[ink_index - 1]);
                        has_disc |= disc;
                        let visible_ground = if pupil != ink_index {
                            &drawing[pupil - 1]
                        } else {
                            plane
                        };
                        let contrast = (oklab(palette.rgb(ink.tone))[0]
                            - oklab(palette.rgb(visible_ground.tone))[0])
                            .abs();
                        if contrast < least.0 {
                            least = (
                                contrast,
                                seed,
                                scheme,
                                p.animal.name,
                                Some(visible_ground.tone),
                            );
                        }
                        if contrast < 0.24 {
                            *low_by_animal.entry(p.animal.name).or_default() += 1;
                        }
                    } else {
                        missing_ground += 1;
                    }
                }
                *disc_count += usize::from(has_disc);
                any_disc |= has_disc;
            }
            assert!(
                plane_counts[0].abs_diff(plane_counts[1]) <= 8,
                "seed {seed}"
            );
            disc_genomes += usize::from(any_disc);
        }
        eprintln!("open eye contrast: least {least:?}; {disc_genomes}/2000 genomes with a disc; per scheme {discs_by_scheme:?}");
        eprintln!("open eyes with no plane underneath: {missing_ground}");
        assert!(
            least.0 >= 0.24,
            "open eye contrast below 0.24: {least:?}; {low_by_animal:?}"
        );
        assert_eq!(missing_ground, 0);
        assert!(disc_genomes > 0, "the sample must exercise the disc");
    }
}
