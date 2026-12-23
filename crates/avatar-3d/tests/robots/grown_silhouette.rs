//! Straight from the front at rest, a version 4 robot covers what its 2D
//! drawing covers, at least as well as version 3 does.

use std::sync::Mutex;

use avatar_3d::model::Model;
use avatar_3d::robot::Version;
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{decode_v3, decode_v4, Mood, FULL_DETAIL_PX};

use crate::grown::{each, genome, median, untextured};

/// The edge of the masks: one pixel a drawing unit.
const PX: usize = 240;

/// What the front of the model covers of its picture, a pixel counted when
/// its middle is.
fn covered(model: &Model) -> Vec<bool> {
    let picture = model.picture().expect("a robot has a picture");
    let mut mask = vec![false; PX * PX];
    let k = PX as f64 / picture.canvas;
    for part in &model.parts {
        for t in &part.mesh.triangles {
            let [a, b, c] = t.map(|v| {
                let p = part.mesh.positions[v as usize];
                [
                    k * (p[0] / picture.scale + picture.origin[0]) - 0.5,
                    k * (picture.origin[1] - p[1] / picture.scale) - 0.5,
                ]
            });
            let span = |i: usize| {
                let lo = a[i].min(b[i]).min(c[i]).ceil().max(0.0);
                let hi = a[i].max(b[i]).max(c[i]).floor().min(PX as f64 - 1.0);
                (lo as i64)..=(hi as i64)
            };
            let side = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| {
                (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
            };
            for y in span(1) {
                for x in span(0) {
                    let p = [x as f64, y as f64];
                    let s = [side(a, b, p), side(b, c, p), side(c, a, p)];
                    if s.iter().all(|s| *s >= 0.0) || s.iter().all(|s| *s <= 0.0) {
                        mask[y as usize * PX + x as usize] = true;
                    }
                }
            }
        }
    }
    mask
}

/// The share of what either covers that both do.
fn overlap(i: u64, version: Version) -> f64 {
    let genome = genome(i, 200);
    let creature = match version {
        Version::V3 => decode_v3(&genome),
        _ => decode_v4(&genome),
    };
    let mut tree = creature.render_tree(Mood::Neutral, Some(FULL_DETAIL_PX));
    tree.primitives.retain(|p| p.label != "rb-shadow");
    let image =
        rasterize_tree(&tree, PX as u32, &ImageOptions::default()).expect("the drawing rasterizes");
    let drawn = image.pixels.chunks(4).map(|p| p[3] >= 128);
    let (mut both, mut either) = (0, 0);
    for (a, b) in drawn.zip(covered(&untextured(&genome, version))) {
        both += u32::from(a && b);
        either += u32::from(a || b);
    }
    f64::from(both) / f64::from(either)
}

#[test]
fn a_grown_robot_covers_its_drawing_from_the_front() {
    let measure = |version| {
        let all = Mutex::new(Vec::new());
        each(200, |i| {
            let share = overlap(i, version);
            all.lock().expect("no check panics").push((share, i));
            Vec::new()
        });
        let mut all = all.into_inner().expect("no check panics");
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut shares: Vec<f64> = all.iter().map(|a| a.0).collect();
        (median(&mut shares), all[0], all[..6].to_vec())
    };
    let (before, after) = (measure(Version::V3), measure(Version::V4));
    println!("overlap with the drawing, median, worst and the six worst robots:");
    println!("version 3 {before:.4?}\nversion 4 {after:.4?}");
    assert!(after.0 >= before.0, "{} against {}", after.0, before.0);
    assert!(
        after.1 .0 >= before.1 .0,
        "{:?} against {:?}",
        after.1,
        before.1
    );
}
