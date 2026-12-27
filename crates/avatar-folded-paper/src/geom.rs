use avatar_svg::wild::math::{cos, sin};

pub(crate) type Point = [f64; 2];

pub(crate) fn mirror([x, y]: Point) -> Point {
    [256.0 - x, y]
}

pub(crate) fn rot(angle: f64, [x, y]: Point) -> impl Fn(Point) -> Point {
    let angle = angle * std::f64::consts::PI / 180.0;
    let (c, s) = (cos(angle), sin(angle));
    move |[qx, qy]| {
        [
            x + (qx - x) * c - (qy - y) * s,
            y + (qx - x) * s + (qy - y) * c,
        ]
    }
}

fn edges(points: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
}

pub(crate) fn signed_double_area(points: &[Point]) -> f64 {
    edges(points).fold(0.0, |sum, ([ax, ay], [bx, by])| sum + (ax * by - bx * ay))
}

pub(crate) fn area(points: &[Point]) -> f64 {
    (signed_double_area(points) / 2.0).abs()
}

pub(crate) fn grow(points: &mut [Point], amount: f64) {
    let [x, y] = points
        .iter()
        .fold([0.0, 0.0], |[x, y], p| [x + p[0], y + p[1]]);
    let x = x / points.len() as f64;
    let y = y / points.len() as f64;
    for [px, py] in points {
        let (dx, dy) = (*px - x, *py - y);
        let radius = (dx * dx + dy * dy).sqrt();
        let radius = if radius == 0.0 { 1.0 } else { radius };
        *px += dx / radius * amount;
        *py += dy / radius * amount;
    }
}

fn cross([ax, ay]: Point, [bx, by]: Point, [qx, qy]: Point) -> f64 {
    (bx - ax) * (qy - ay) - (by - ay) * (qx - ax)
}

pub(crate) fn lerp([ax, ay]: Point, [bx, by]: Point, t: f64) -> Point {
    [ax + (bx - ax) * t, ay + (by - ay) * t]
}

pub(crate) fn clip(subject: &[Point], region: &[Point]) -> Vec<Point> {
    let sign = if signed_double_area(region) > 0.0 {
        1.0
    } else {
        -1.0
    };
    let mut out = subject.to_vec();
    for (a, b) in edges(region) {
        let Some(&last) = out.last() else { break };
        let mut start = last;
        let mut ds = cross(a, b, start) * sign;
        for end in std::mem::take(&mut out) {
            let de = cross(a, b, end) * sign;
            if (ds >= 0.0) != (de >= 0.0) {
                out.push(lerp(start, end, ds / (ds - de)));
            }
            if de >= 0.0 {
                out.push(end);
            }
            start = end;
            ds = de;
        }
    }
    out
}

pub(crate) fn holds(points: &[Point], q: Point) -> bool {
    let sum = edges(points)
        .map(|(a, b)| {
            let d = cross(a, b, q);
            i32::from(d > 0.0) - i32::from(d < 0.0)
        })
        .sum::<i32>();
    sum.unsigned_abs() as usize == points.len()
}

pub(crate) fn reflect([qx, qy]: Point, [ax, ay]: Point, [bx, by]: Point) -> Point {
    let (dx, dy) = (bx - ax, by - ay);
    let t = ((qx - ax) * dx + (qy - ay) * dy) / (dx * dx + dy * dy);
    [2.0 * (ax + dx * t) - qx, 2.0 * (ay + dy * t) - qy]
}
