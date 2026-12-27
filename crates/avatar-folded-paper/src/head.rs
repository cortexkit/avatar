use avatar_svg::Mood;

mod eyes;

use crate::{
    animal::{corner, room, tone, Corner, Layer, Mark, Part},
    colour::Palette,
    decode::{Coat, Creature, Rare},
    ears,
    genes::{self as at, lim, shade},
    geom::{area, clip, mirror, rot, Point},
    marks,
    mood::{self, Mouth, Pose},
    scene::Plane,
    skull,
    tabs::Tabs,
    tone::{Scale, Tone},
};

struct MarkedPlane {
    points: Vec<Point>,
    lid_tone: Tone,
    mean_step: f64,
}

struct Face {
    folds: Vec<([Plane; 2], Tabs)>,
    markings: Vec<MarkedPlane>,
}

struct Head<'a, 'g> {
    p: &'a Creature<'g>,
    pose: Pose,
    turn: f64,
    sleep: f64,
    lift: f64,
    out: Vec<Plane>,
}

impl Head<'_, '_> {
    fn put(&mut self, points: Vec<Point>, tone: Tone, exact: bool) {
        self.draw(points, tone, exact, Tabs::NONE, 0);
    }

    fn sheet(&mut self, points: Vec<Point>, tone: Tone, tabs: Tabs, side: usize) {
        self.draw(points, tone, false, tabs, side);
    }

    fn draw(&mut self, mut points: Vec<Point>, tone: Tone, exact: bool, tabs: Tabs, side: usize) {
        if points.len() < 3 {
            return;
        }
        let position = self.position();
        for q in &mut points {
            *q = position(*q);
        }
        if !exact {
            points = tabs.sheet(points, side);
        }
        self.out.push(Plane { points, tone });
    }

    fn position(&self) -> impl Fn(Point) -> Point {
        let turn = rot(self.turn, [128.0, 200.0]);
        let dx = self.pose.dx;
        let dy = self.pose.dy * self.sleep;
        move |point| {
            let [x, y] = turn(point);
            [x + dx, y + dy]
        }
    }

    fn eye_location(p: &Creature<'_>) -> Point {
        let a = &p.animal;
        [a.eye[0] + p.eye.x * a.eye_room, a.eye[1] + p.eye.y * 4.0]
    }

    fn eye_lift(p: &Creature<'_>, pose: &Pose) -> f64 {
        p.animal
            .lift
            .map_or(0.0, |r| lim(r, p.eye.lift) - pose.ear * 0.12)
    }

    fn angle(p: &Creature<'_>, pose: &Pose) -> f64 {
        pose.turn + p.head_tilt + (if p.flip { -1.0 } else { 1.0 }) * p.body.tilt
    }

    fn shape(&self, q: Point) -> Point {
        skull::shape(self.p, q)
    }

    fn corner(&self, q: Corner, side: usize) -> Point {
        skull::moved_corner(self.p, q, side)
    }

    fn shape_plane(&self, points: &[Corner], side: usize) -> Vec<Point> {
        points
            .iter()
            .map(|q| self.shape(self.corner(*q, side)))
            .collect()
    }

    fn part(&self, part: &Part, side: usize, flip: bool) -> Vec<Point> {
        let p = self.p;
        let g = p.genes;
        let i = at::GROUP + part.group() * 6;
        let mut size = lim(part.size(), (g.s(i) * 0.6 + p.length * 0.4 + 1.0) / 2.0);
        let mut angle = part.turn() * g.s(i + 1);
        let fold = part.tabs().middle != 0;
        if side == 1 && !fold {
            size *= 1.0 + 0.05 * g.s(i + 2);
            angle += 1.6 * g.s(i + 3);
        }
        if part.short() && p.rare_on(Rare::Short, side) {
            size *= 0.66 + 0.1 * p.rare_size;
        }
        // If a part touches the middle fold, rotation can open a gap.
        let [rx, ry] = if fold {
            [128.0, part.root()[1]]
        } else {
            part.root()
        };
        let turn = rot(
            if fold {
                0.0
            } else {
                angle + self.pose.ear * part.swing()
            },
            [rx, ry],
        );
        part.points()
            .iter()
            .map(|q| {
                let (mut x, mut y, id) = corner(*q);
                let id = id as usize;
                let m = room(p.kind.rooms, id);
                let on_fold = fold && x == 128.0;
                x += if on_fold {
                    0.0
                } else {
                    g.s(at::PART + id * 2) * m
                };
                y += g.s(at::PART + id * 2 + 1) * m;
                if side == 1 && !on_fold {
                    x += g.s(at::PART_RIGHT + id * 2) * m * 0.3;
                    y += g.s(at::PART_RIGHT + id * 2 + 1) * m * 0.3;
                }
                let z = turn([rx + (x - rx) * size, ry + (y - ry) * size]);
                self.shape(if side == 1 || flip { mirror(z) } else { z })
            })
            .collect()
    }

    fn draw_parts(&mut self, layer: Layer) {
        let p = self.p;
        for (n, q) in p.animal.parts.iter().chain(p.kind.parts).enumerate() {
            if q.layer != layer {
                continue;
            }
            let flip = q.flip() && p.flip;
            let tones = q.tones();
            let left = if flip {
                shade(tones[0], if q.root()[0] < 128.0 { 0.5 } else { -0.5 })
            } else {
                tones[0]
            };
            self.sheet(
                self.part(q, 0, flip),
                p.genes.light(left, at::LIGHT_PART + n * 2),
                q.tabs(),
                0,
            );
            if q.mirror() {
                self.sheet(
                    self.part(q, 1, flip),
                    p.genes.light(tones[1], at::LIGHT_PART + n * 2 + 1),
                    q.tabs(),
                    1,
                );
            }
        }
    }

    fn ears_and_crest(&mut self) {
        let p = self.p;
        let tips = p.mark == Mark::Tips;
        let ear_pose = self.pose.ear;
        if let Some(k) = &p.kind.crest {
            for (i, (pts, t, a)) in ears::crest(p, k).enumerate() {
                let angle = if ear_pose > -30.0 {
                    a * ear_pose / 60.0
                } else {
                    -40.0 - a * 0.3
                };
                let turn = rot(angle, [k.at[0], k.at[1] + 6.0]);
                self.put(
                    pts.into_iter().map(|q| self.shape(turn(q))).collect(),
                    p.genes.light(t, at::LIGHT_EAR + i * 2),
                    false,
                );
                if tips {
                    let y = k.at[1] - 38.0;
                    let z = clip(
                        &pts,
                        &[[-99.0, -80.0], [356.0, -80.0], [356.0, y], [-99.0, y]],
                    );
                    self.put(
                        z.into_iter().map(|q| self.shape(turn(q))).collect(),
                        tone(Scale::Mark, t.step),
                        false,
                    );
                }
            }
        }
        if let Some(e) = &p.kind.ears {
            let [x, y] = self.shape([
                e.at[0] + p.genes.soft(at::EAR + 5) * 8.0,
                e.at[1] + p.genes.soft(at::EAR + 6) * 6.0,
            ]);
            let lift = self.lift;
            for s in 0..2 {
                let (facets, mut angle) = ears::facets(p, e, s);
                if e.one == Some(s) {
                    angle = -lim([128.0, 158.0], if s == 0 { p.ear.lean } else { p.ear.turn });
                }
                let droop = if angle < -100.0 {
                    -ear_pose * 0.25
                } else {
                    ear_pose * e.swing
                };
                let turn = rot(angle + droop, [0.0, 0.0]);
                let place = |q| {
                    let [qx, qy] = turn(q);
                    let v = [x + qx, y + qy + lift];
                    if s == 0 {
                        v
                    } else {
                        mirror(v)
                    }
                };
                for (i, q) in facets.into_iter().enumerate() {
                    let t = q.tones[s];
                    let lit = if p.coat == Coat::DarkEars && !q.inner && t.scale == Scale::Fur {
                        tone(Scale::Fur, (t.step + 2.4).min(4.0))
                    } else {
                        t
                    };
                    self.put(
                        q.points.iter().copied().map(place).collect(),
                        p.genes.light(lit, at::LIGHT_EAR + i * 2 + s),
                        false,
                    );
                    if !q.inner && tips {
                        let hi = q.points.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min);
                        let z = clip(
                            &q.points,
                            &[
                                [-200.0, hi - 5.0],
                                [200.0, hi - 5.0],
                                [200.0, hi * 0.6],
                                [-200.0, hi * 0.6],
                            ],
                        );
                        self.put(
                            z.into_iter().map(place).collect(),
                            tone(Scale::Mark, t.step),
                            false,
                        );
                    }
                }
            }
        }
    }

    fn beak_and_nose(&mut self) {
        let p = self.p;
        if let Some(nose) = &p.animal.nose {
            self.put(self.shape_plane(nose.points, 0), nose.tone, false);
        }
        if let Some(b) = &p.kind.beak {
            let open = if self.pose.mouth == Mouth::Grin {
                12.0
            } else {
                0.0
            };
            if let Some(low) = &b.lower {
                let place = |q, s| {
                    let [x, y] = self.corner(q, s);
                    self.shape([
                        x,
                        y + if corner(q).1 > b.hinge + 1.0 {
                            open
                        } else {
                            0.0
                        },
                    ])
                };
                let pts = low
                    .points
                    .iter()
                    .map(|&q| place(q, 0))
                    .chain(
                        low.points
                            .iter()
                            .rev()
                            .filter(|&&q| q[0] != 12_800)
                            .map(|&q| place(q, 1)),
                    )
                    .collect();
                self.put(
                    pts,
                    if open != 0.0 {
                        tone(Scale::Ink, 0.0)
                    } else {
                        low.tone
                    },
                    false,
                );
            }
            for (i, q) in b.planes.iter().enumerate() {
                for s in 0..2 {
                    self.sheet(
                        self.shape_plane(q.points(), s),
                        p.genes.light(q.tones()[s], at::LIGHT_HEAD + 32 + i * 2 + s),
                        q.tabs(),
                        s,
                    );
                }
            }
        }
    }

    fn face_and_markings(&mut self, [ex, ey]: Point) -> Face {
        let p = self.p;
        let a = &p.animal;
        let g = p.genes;
        let cuts = marks::splits(
            g,
            at::SPLIT,
            2,
            a.head
                .iter()
                .enumerate()
                .filter(|(_, q)| q.split())
                .map(|(i, q)| (i, q.points().len())),
        );
        let mut planes: Vec<([Plane; 2], Tabs)> = Vec::new();
        for (i, q) in a.head.iter().enumerate() {
            let base: [Plane; 2] = std::array::from_fn(|s| {
                let mut t = q.tones()[s];
                if q.fold() {
                    t = shade(t, 0.5 * g.s(at::LIGHT_HEAD + 48 + i * 2 % 8 + s));
                }
                Plane {
                    points: self.shape_plane(q.points(), s),
                    tone: g.light(t, at::LIGHT_HEAD + i * 2 + s),
                }
            });
            let pieces = cuts
                .iter()
                .filter(|c| c.plane == i)
                .map(|c| {
                    std::array::from_fn(|s| Plane {
                        points: c.polygon(&base[s].points, s),
                        tone: shade(base[s].tone, c.light),
                    })
                })
                .collect::<Vec<_>>();
            planes.push((base, q.tabs()));
            planes.extend(pieces.into_iter().map(|p| (p, Tabs::NONE)));
        }
        for ([left, right], tabs) in &planes {
            self.sheet(left.points.clone(), left.tone, *tabs, 0);
            self.sheet(
                right.points.clone(),
                if p.mark == Mark::Half {
                    tone(Scale::Mark, right.tone.step)
                } else {
                    right.tone
                },
                *tabs,
                1,
            );
        }
        let mut marked = Vec::new();
        // Cut the markings at the folds so each eyelid can use the colour below it.
        for o in a.markings {
            let room = o.room();
            let tones = o.tones();
            for s in 0..if o.mirror() { 2 } else { 1 } {
                let r: Vec<_> = o
                    .points()
                    .iter()
                    .map(|&v| {
                        let (x, y, id) = corner(v);
                        let i = id as usize * 2;
                        let mut dx = g.s(at::OWN + i) * room;
                        let mut dy = g.s(at::OWN + i + 1) * room;
                        if s == 1 {
                            dx += g.s(at::OWN_RIGHT + i) * room * 0.35;
                            dy += g.s(at::OWN_RIGHT + i + 1) * room * 0.35;
                        }
                        self.shape([if s == 0 { x + dx } else { 256.0 - x - dx }, y + dy])
                    })
                    .collect();
                for (pair, _) in &planes {
                    for (q, t) in pair.iter().zip(tones) {
                        let z = clip(&q.points, &r);
                        if z.len() < 3 || area(&z) < 6.0 {
                            continue;
                        }
                        if o.lid() {
                            marked.push(MarkedPlane {
                                points: z.clone(),
                                lid_tone: t,
                                mean_step: (tones[0].step + tones[1].step) / 2.0,
                            });
                        }
                        self.put(z, t, false);
                    }
                }
            }
        }
        for (r, scale) in marks::regions(
            p.mark,
            ex,
            a.mark_y.filter(|&y| y != 0.0).unwrap_or(ey),
            a.top,
            p.region,
        ) {
            let r: Vec<_> = r.into_iter().map(|v| self.shape(v)).collect();
            for (pair, _) in &planes {
                for (s, q) in pair.iter().enumerate() {
                    let t = q.tone;
                    if t.scale == Scale::Pale
                        && (scale == Scale::Pale || scale == Scale::Mark && !a.disc)
                    {
                        continue;
                    }
                    let z = clip(&q.points, &r);
                    if z.len() < 3 || area(&z) < 6.0 {
                        continue;
                    }
                    if scale == Scale::Mark {
                        marked.push(MarkedPlane {
                            points: z.clone(),
                            lid_tone: tone(Scale::Mark, 1.0 + s as f64),
                            mean_step: 1.5,
                        });
                    }
                    let step = match scale {
                        Scale::Pale => (t.step - 1.0).clamp(0.0, 2.0),
                        Scale::Blush => 0.0,
                        _ => t.step,
                    };
                    self.put(z, tone(scale, step), false);
                }
            }
        }
        Face {
            folds: planes,
            markings: marked,
        }
    }
}

pub(crate) fn head(p: &Creature<'_>, mood: Mood, palette: &Palette) -> Vec<Plane> {
    let a = &p.animal;
    let pose = mood::pose(mood);
    let lift = Head::eye_lift(p, &pose);
    let turn = Head::angle(p, &pose);
    let sleep = if mood == Mood::Sleepy { a.sleep } else { 1.0 };
    let eye = Head::eye_location(p);
    let mut h = Head {
        p,
        pose,
        turn,
        sleep,
        lift,
        out: Vec::new(),
    };
    h.draw_parts(Layer::Behind);
    h.draw_parts(Layer::Back);
    h.ears_and_crest();
    h.draw_parts(Layer::Mid);
    let mut bumps = Vec::new();
    for (i, q) in a.bumps.iter().enumerate() {
        for s in 0..2 {
            let points: Vec<_> = q
                .points()
                .iter()
                .map(|&v| {
                    let [x, y] = h.corner(v, s);
                    h.shape([
                        x,
                        y + if corner(v).1 < a.eye[1] + 12.0 {
                            lift
                        } else {
                            0.0
                        },
                    ])
                })
                .collect();
            bumps.push(points.clone());
            h.sheet(
                points,
                p.genes.light(q.tones()[s], at::LIGHT_HEAD + 40 + i * 2 + s),
                q.tabs(),
                s,
            );
        }
    }
    let face = h.face_and_markings(eye);
    h.draw_parts(Layer::Front);
    h.beak_and_nose();
    h.eyes(eye, a.eye[2] * p.eye.radius, &face, &bumps, palette);
    if let Some([y, w]) = a.mouth {
        let yy = y + p.mouth.y;
        let zz = h.shape([128.0, yy])[1];
        let mx = 0.6 * p.genes.soft(at::MOUTH + 3);
        let kind = h.pose.mouth;
        let z = mood::mouth(kind, yy, w * p.mouth.width, p.mouth.bend)
            .map(|[x, y]| [x + mx, y - yy + zz]);
        h.put(
            z.to_vec(),
            tone(Scale::Ink, if kind == Mouth::Grin { 1.0 } else { 0.0 }),
            true,
        );
    }
    h.draw_parts(Layer::Over);
    h.out
}
