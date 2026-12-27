use avatar_svg::Mood;

use crate::{
    animal::{corner, room, tone, Corner, Layer},
    colour::Palette,
    decode::{Coat, Creature, Rare},
    genes::{self as at, shade},
    geom::{mirror, rot, Point},
    head, marks, mood,
    scene::Plane,
    tabs::Tabs,
    tone::{Scale, Tone},
};

fn corner_of(p: &Creature<'_>, q: Corner, side: usize) -> Point {
    let (x, y, id) = corner(q);
    let g = p.genes;
    let id = id as usize;
    let room = room(p.body.rooms, id);
    let i = id * 2;
    let ground = y >= 248.0;
    let mut dx = g.s(at::BODY + i) * room;
    let mut dy = if ground {
        0.0
    } else {
        g.s(at::BODY + i + 1) * room * 0.8
    };
    // Use a common corner to keep the middle fold closed.
    if (x - 128.0).abs() < 0.5 {
        return [x + dx * 0.3, y + dy];
    }
    if side == 1 {
        dx += g.s(at::BODY_RIGHT + i) * room * 0.3;
        if !ground {
            dy += g.s(at::BODY_RIGHT + i + 1) * room * 0.3;
        }
    }
    if x > 128.0 {
        dx = -dx;
    }
    [if side == 0 { x + dx } else { 256.0 - x - dx }, y + dy]
}

fn put(out: &mut Vec<Plane>, points: Vec<Point>, tone: Tone) {
    put_sheet(out, points, tone, Tabs::NONE, 0);
}

fn put_sheet(out: &mut Vec<Plane>, points: Vec<Point>, tone: Tone, tabs: Tabs, side: usize) {
    if points.len() > 2 {
        out.push(Plane {
            points: tabs.sheet(points, side),
            tone,
        });
    }
}

pub(crate) fn whole(p: &Creature<'_>, chin: f64, mood: Mood, palette: &Palette) -> Vec<Plane> {
    let a = &p.body;
    let g = p.genes;
    let mut out = Vec::new();
    let stand = |[x, y]: Point| {
        let t = (250.0 - y) / 118.0;
        [
            128.0 + (x - 128.0) * p.body_width * (1.0 + p.seat * (0.5 - t.min(1.4))) + p.lean * t,
            250.0 - (250.0 - y) * p.body_height,
        ]
    };
    let tail = a.tail.as_ref();
    let tail_side = tail.map(|t| if p.flip { 1 - t.side } else { t.side });
    // The tail can hide a raised arm. Raise the other arm if necessary.
    let free_side = usize::from(tail_side != Some(1));
    let raised_sides = match mood {
        Mood::Waiting => [free_side == 0, free_side == 1],
        Mood::Happy => [true, true],
        _ => [false, false],
    };
    let desk = mood == Mood::Working;
    let sock = |s| match p.coat {
        Coat::DarkSocks => Some(tone(Scale::Fur, 3.1 + s as f64 * 0.8)),
        Coat::PaleSocks => Some(tone(Scale::Pale, 0.2 + s as f64 * 0.8)),
        _ => None,
    };
    let saddle = |s| {
        if p.saddle_sides == 2 - s {
            return None;
        }
        let mut t = match p.coat {
            Coat::DarkSaddle => p.animal.saddle[0],
            Coat::PaleSaddle => p.animal.saddle[1],
            _ => return None,
        };
        t.step += s as f64;
        Some(t)
    };
    let hand_tone = |t: Tone, s| {
        if t.scale == Scale::Fur {
            sock(s).unwrap_or(t)
        } else {
            t
        }
    };
    let cuts = marks::splits(
        g,
        at::SPLIT + 24,
        3,
        a.planes
            .iter()
            .enumerate()
            .filter(|(_, q)| q.split())
            .map(|(i, q)| (i, q.points().len())),
    );
    let layer = |out: &mut Vec<Plane>, layer| {
        for (n, q) in a.planes.iter().enumerate() {
            if q.layer != layer || q.chest() && p.coat == Coat::NoChest || !q.in_mood(mood) {
                continue;
            }
            let flip = q.flip() && p.flip;
            for (s, raised) in raised_sides.into_iter().enumerate() {
                if (s == 1 && !q.mirror())
                    || (q.front != 0 && !a.keep_front && (raised || desk && q.front == 2))
                {
                    continue;
                }
                let mut points: Vec<_> = q.points().iter().map(|&v| corner_of(p, v, s)).collect();
                if q.chest() {
                    let top = points.iter().map(|v| v[1]).fold(1e9_f64, f64::min);
                    for [x, y] in &mut points {
                        *x = 128.0 + (*x - 128.0) * p.chest[0];
                        *y = top + (*y - top) * p.chest[1];
                    }
                }
                let sock_tone = q.paw().then(|| sock(s)).flatten();
                let saddle_tone = q.flank().then(|| saddle(s)).flatten();
                let base = sock_tone.or(saddle_tone).unwrap_or(q.tones()[s]);
                let mut t = g.light(base, at::LIGHT_BODY + n * 2 + s);
                if q.tail() {
                    let root = tail.expect("a tail plane needs a tail root").root;
                    let scale = 1.0 + 0.09 * g.s(at::FLIP + 1);
                    let turn = rot(5.0 * g.s(at::FLIP + 2), root);
                    for v in &mut points {
                        let dy = v[1] - root[1];
                        let [x, y] = turn([
                            root[0] + (v[0] - root[0]) * scale,
                            root[1] + dy.min(0.0) * scale + dy.max(0.0),
                        ]);
                        *v = [x, y.min(250.0)];
                    }
                }
                if flip {
                    for v in &mut points {
                        *v = mirror(*v);
                    }
                    t = shade(t, if points[0][0] > 128.0 { 0.5 } else { -0.5 });
                }
                if q.pale() && p.rare_on(Rare::Pale, s) {
                    t = tone(Scale::Pale, 0.4 + s as f64);
                }
                for v in &mut points {
                    *v = stand(*v);
                }
                put_sheet(out, points.clone(), t, q.tabs(), s);
                for c in cuts.iter().filter(|c| c.plane == n) {
                    put(out, c.polygon(&points, s), shade(t, c.light));
                }
            }
        }
    };
    layer(&mut out, Layer::Behind);
    layer(&mut out, Layer::Body);
    let [x, y] = stand([128.0 + a.dx, a.chin]);
    let dip = a.dip[mood::index(mood)];
    let size = a.head_size * p.head_scale;
    out.extend(head::head(p, mood, palette).into_iter().map(|mut f| {
        for v in &mut f.points {
            *v = [x + (v[0] - 128.0) * size, y + dip + (v[1] - chin) * size];
        }
        f
    }));
    layer(&mut out, Layer::Over);
    let limb = |points: &[crate::data::storage::PackedPoint], s| {
        points
            .iter()
            .map(|p| p.get())
            .map(|v| stand(if s == 0 { v } else { mirror(v) }))
            .collect()
    };
    let arms = &a.arms;
    for (s, raised) in raised_sides.into_iter().enumerate() {
        if raised {
            let tone = a
                .wings
                .then(|| saddle(s))
                .flatten()
                .unwrap_or(a.arm_tones[s]);
            put(&mut out, limb(arms.arm, s), tone);
            put(&mut out, limb(arms.hand, s), hand_tone(a.hand_tones[s], s));
        }
    }
    if desk {
        let lap = arms.lap;
        put(
            &mut out,
            lap.iter().map(|p| p.get()).collect(),
            tone(Scale::Ink, 1.0),
        );
        put(
            &mut out,
            lap.iter().map(|p| mirror(p.get())).collect(),
            tone(Scale::Ink, 0.0),
        );
        let y = (lap[0].get()[1] + lap[1].get()[1]) / 2.0;
        // Use a light tone to make dark hooves visible on the laptop.
        let hand = a.desk_hand.unwrap_or_else(|| {
            if a.hand_tones[0].scale == Scale::Ink {
                [tone(Scale::Fur, 0.4), tone(Scale::Fur, 1.4)]
            } else {
                a.hand_tones
            }
        });
        put(
            &mut out,
            vec![[120.0, y], [128.0, y - 6.0], [136.0, y], [128.0, y + 6.0]],
            tone(Scale::Pale, 1.0),
        );
        for (s, t) in hand.into_iter().enumerate() {
            put(&mut out, limb(arms.lap_hand, s), hand_tone(t, s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::ANIMALS;

    #[test]
    fn blocked_keeps_the_neutral_body() {
        for animal in &ANIMALS {
            for (pose, body) in animal.get().bodies.iter().enumerate() {
                for (plane, q) in body.get().planes.iter().enumerate() {
                    assert_eq!(
                        q.in_mood(Mood::Neutral),
                        q.in_mood(Mood::Blocked),
                        "{} body {pose}: plane {plane}",
                        animal.name
                    );
                }
            }
        }
    }

    #[test]
    fn blocked_never_lifts_the_head() {
        let blocked = mood::pose(Mood::Blocked).dy;
        for animal in &ANIMALS {
            for (pose, body) in animal.get().bodies.iter().enumerate() {
                let body = body.get();
                // The worried head sinks a little. A low body gives some of
                // that back, but the animal must not stretch its neck.
                let sunk = blocked * body.head_size + body.dip[mood::index(Mood::Blocked)];
                assert!(sunk > -2.0, "{} body {pose}: {sunk:.1}", animal.name);
            }
        }
    }
}
