use crate::{
    animal::{corner, room, Corner},
    decode::Creature,
    genes as at,
    geom::{mirror, Point},
};

pub(crate) fn shape(p: &Creature<'_>, [x, y]: Point) -> Point {
    let top = p.animal.top;
    let snout = p.animal.eye[1] + 8.0;
    let t = ((y - top) / (206.0 - top)).clamp(0.0, 1.0);
    let k = p.width * (1.0 + p.taper * (1.0 - 2.0 * t) + p.bulge * (4.0 * t * (1.0 - t) - 0.5));
    let y = if y > snout {
        snout + (y - snout) * p.muzzle
    } else {
        y
    };
    [128.0 + (x - 128.0) * k, 206.0 + (y - 206.0) * p.height]
}

pub(crate) fn moved_corner(p: &Creature<'_>, q: Corner, side: usize) -> Point {
    let (x, y, id) = corner(q);
    let Ok(id) = usize::try_from(id) else {
        return if side == 0 { [x, y] } else { mirror([x, y]) };
    };
    let g = p.genes;
    let room = room(p.animal.head_rooms, id);
    let i = id * 2;
    let mut dx = g.soft(at::HEAD + i);
    let mut dy = g.soft(at::HEAD + i + 1);
    if (x - 128.0).abs() < 0.01 {
        return [128.0 + dx * room * 0.4, y + dy * room * 0.8];
    }
    dx *= room;
    dy *= room * 0.85;
    if side == 0 {
        [x + dx, y + dy]
    } else {
        dx += g.s(at::HEAD_RIGHT + i) * room * 0.28;
        dy += g.s(at::HEAD_RIGHT + i + 1) * room * 0.28;
        [256.0 - x - dx, y + dy]
    }
}

pub(crate) fn chin(p: &Creature<'_>) -> f64 {
    // The head sits on the body at the lowest corner of its unposed outline.
    p.animal
        .head
        .iter()
        .flat_map(|q| q.points())
        .fold(-1e9_f64, |bottom, &q| {
            bottom
                .max(shape(p, moved_corner(p, q, 0))[1])
                .max(shape(p, moved_corner(p, q, 1))[1])
        })
}
