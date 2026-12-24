//! Version 6, whose parts grow from the genome and some of whose creatures
//! are lopsided: its solids are sound and hold together, an even creature is
//! its own mirror image, and from the front each covers its drawing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use avatar_3d::mesh::{check, Mesh, Region};
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::wild::{self, AXIS};
use avatar_svg::wild::{probe_genome, Generation, Layout, GENOME_LEN};

use crate::support::{iou, silhouette_3d, CANVAS};

type Genome = Box<[u8; GENOME_LEN]>;

/// The two bytes of the genome that say how lopsided a creature is.
const LOPSIDED: [usize; 2] = [2048, 2051];
/// The most triangles a creature may have.
const MOST_TRIANGLES: usize = 12_000;

/// The probe genome of seed `i` as lopsided as `strength` says, from 0,
/// even, to 255, the most there is.
fn genome(i: u64, strength: Option<u8>) -> Genome {
    let mut genome = Box::new(probe_genome(100_000 + i));
    if let Some(strength) = strength {
        for at in LOPSIDED {
            genome[at] = strength;
        }
    }
    genome
}

/// Genome `i` of this module: the first `plain` as they are, and those after
/// them as lopsided as a creature gets.
fn random_then_crooked(i: u64, plain: u64) -> Genome {
    genome(i, (i >= plain).then_some(255))
}

fn build(genome: &[u8; GENOME_LEN], generation: Generation) -> Result<Model, wild::WildError> {
    wild::build_with(genome, generation, BuildOptions::untextured())
}

/// Runs `check` for every number below `count` on all the cores there are
/// and returns what it reports, in order.
fn each(count: u64, check: impl Fn(u64) -> Vec<String> + Sync) -> Vec<String> {
    let next = AtomicU64::new(0);
    let found = Mutex::new(Vec::new());
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..cores {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= count {
                    break;
                }
                let reports = check(i);
                found.lock().expect("no check panics").extend(reports);
            });
        }
    });
    let mut found = found.into_inner().expect("no check panics");
    found.sort();
    found
}

fn assert_none(reports: &[String]) {
    assert!(
        reports.is_empty(),
        "{} reports, among them:\n{}",
        reports.len(),
        reports[..reports.len().min(30)].join("\n")
    );
}

/// Whether `p` lies inside the closed mesh `host`: the line from it toward
/// the viewer leaves the host once more than it enters it.
fn inside(p: [f64; 3], host: &Mesh) -> bool {
    let mut windings = 0;
    for t in &host.triangles {
        let [a, b, c] = t.map(|i| host.positions[i as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
        let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
        let wc = 1.0 - wa - wb;
        if wa >= 0.0 && wb >= 0.0 && wc >= 0.0 && wa * a[2] + wb * b[2] + wc * c[2] > p[2] {
            windings += if area > 0.0 { 1 } else { -1 };
        }
    }
    windings > 0
}

/// Every part of random creatures and of creatures as lopsided as they get
/// is watertight and faces outward, every limb is rooted in the body, no
/// part goes through the floor, and none has too many triangles.
#[test]
fn every_version_6_creature_is_sound() {
    let reports = each(1_300, |i| {
        let model = match build(&random_then_crooked(i, 1_000), Generation::V6) {
            Ok(model) => model,
            Err(e) => return vec![format!("creature {i}: {e}")],
        };
        let mut out = Vec::new();
        if model.triangle_count() > MOST_TRIANGLES {
            out.push(format!(
                "creature {i} has {} triangles",
                model.triangle_count()
            ));
        }
        let body = &model.parts[0].mesh;
        for (k, part) in model.parts.iter().enumerate() {
            for found in [check::watertight(&part.mesh), check::outward(&part.mesh)] {
                if let Err(e) = found {
                    out.push(format!("creature {i}, {}: {e}", part.name));
                }
            }
            if part.mesh.positions.iter().any(|p| p[1] < -1e-9) {
                out.push(format!("creature {i}, {}: below the floor", part.name));
            }
            let touches = |a: &Mesh, b: &Mesh| a.positions.iter().any(|p| inside(*p, b));
            if k > 0 && !touches(&part.mesh, body) && !touches(body, &part.mesh) {
                out.push(format!("creature {i}, {}: not rooted", part.name));
            }
        }
        out
    });
    assert_none(&reports);
}

/// A creature at strength 0 is built without the bend: its body is its own
/// mirror image and each limb its twin's, bit for bit.
#[test]
fn an_even_creature_is_its_own_mirror_image() {
    let reports = each(60, |i| {
        let genome = genome(i, Some(0));
        let layout = Layout::from_genome(&genome, Generation::V6).expect("a layout");
        assert!(layout.bend().is_none(), "creature {i}");
        let shape = wild::shape(&layout, &wild::Depth::new(&genome)).expect("a shape");
        let mut out = Vec::new();
        if let Err(e) = check::mirror_exact(&shape.body.mesh, AXIS) {
            out.push(format!("creature {i}: {e}"));
        }
        for pair in shape.tubes.chunks(2) {
            if let Err(e) = check::mirror_pair_exact(&pair[0].solid.mesh, &pair[1].solid.mesh, AXIS)
            {
                out.push(format!("creature {i}, limb {}: {e}", pair[0].limb));
            }
        }
        out
    });
    assert_none(&reports);
}

/// What the 2D body and limbs cover, one pixel a canvas unit, without their
/// outline strokes.
fn drawn(layout: &Layout) -> Vec<bool> {
    let mut mask = vec![false; CANVAS * CANVAS];
    let limbs = layout.drawn_limbs().filter(|l| !l.welded);
    for ring in std::iter::once(layout.outline()).chain(limbs.map(|l| &l.outline[..])) {
        let bent = |p: &(f64, f64)| layout.bend().map_or(*p, |b| b.at(*p));
        let ring: Vec<[f64; 2]> = ring.iter().map(bent).map(|(x, y)| [x, y]).collect();
        let region = Region::new(&[ring]).expect("a ring");
        for (j, row) in mask.chunks_mut(CANVAS).enumerate() {
            for [a, b] in region.spans_across(j as f64 + 0.5) {
                for (i, m) in row.iter_mut().enumerate() {
                    *m |= (a..b).contains(&(i as f64 + 0.5));
                }
            }
        }
    }
    mask
}

/// The shares of what the 3D or the 2D creature covers that both do, over
/// 200 creatures, least first: random ones, or as lopsided as they get.
fn overlaps(generation: Generation, strength: Option<u8>) -> Vec<(f64, u64)> {
    let all = Mutex::new(Vec::new());
    each(200, |i| {
        let genome = genome(i, strength);
        let layout = Layout::from_genome(&genome, generation).expect("a layout");
        let model = build(&genome, generation).expect("a model");
        let share = iou(&silhouette_3d(&model), &drawn(&layout));
        all.lock().expect("no check panics").push((share, i));
        Vec::new()
    });
    let mut all = all.into_inner().expect("no check panics");
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// From the front a version 6 creature covers its drawing as well as version
/// 5's creature of the same genome does, also when it is as lopsided as it
/// gets.
#[test]
fn a_version_6_creature_covers_its_drawing_from_the_front() {
    let measures = [
        overlaps(Generation::V5, None),
        overlaps(Generation::V6, None),
        overlaps(Generation::V6, Some(255)),
    ];
    for m in &measures {
        println!("median {:.4}, least {:?}", m[100].0, &m[..8]);
    }
    let [before, random, crooked] = measures.map(|m| (m[100].0, m[0].0));
    for (now, what) in [(random, "random"), (crooked, "lopsided")] {
        assert!(
            now.0 >= before.0,
            "{what}: median {} after {}",
            now.0,
            before.0
        );
        assert!(
            now.1 >= before.1,
            "{what}: least {} after {}",
            now.1,
            before.1
        );
    }
}

/// The pieces of the drawing that the 3D creature lacks, by their area in
/// square canvas units: patches of what the 2D body and limbs cover above
/// the floor that lie more than two units from all that the 3D creature
/// covers from the front.
fn missing(genome: &[u8; GENOME_LEN], generation: Generation) -> Vec<usize> {
    const NEAR: isize = 2;
    let layout = Layout::from_genome(genome, generation).expect("a layout");
    let model = build(genome, generation).expect("a model");
    let (has, wanted) = (silhouette_3d(&model), drawn(&layout));
    let floor = wild::extension(&model).cut;
    let size = CANVAS as isize;
    let at = |mask: &[bool], x: isize, y: isize| {
        (0..size).contains(&x) && (0..size).contains(&y) && mask[(y * size + x) as usize]
    };
    let mut lacks: Vec<bool> = (0..size * size)
        .map(|k| {
            let (x, y) = (k % size, k / size);
            wanted[k as usize]
                && (y as f64) < floor
                && !(-NEAR..=NEAR).any(|dy| {
                    (-NEAR..=NEAR)
                        .any(|dx| dx * dx + dy * dy <= NEAR * NEAR && at(&has, x + dx, y + dy))
                })
        })
        .collect();
    let mut areas = Vec::new();
    for k in 0..lacks.len() {
        if !std::mem::take(&mut lacks[k]) {
            continue;
        }
        let (mut area, mut open) = (0, vec![k as isize]);
        while let Some(k) = open.pop() {
            area += 1;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (x, y) = (k % size + dx, k / size + dy);
                    if at(&lacks, x, y) {
                        lacks[(y * size + x) as usize] = false;
                        open.push(y * size + x);
                    }
                }
            }
        }
        areas.push(area);
    }
    areas
}

/// Every part the drawing shows is there in 3D, also a fin on a neck of no
/// width, a needle beside a horn and the elbow of a limb behind the body: no
/// piece larger than two cells of the body's grid is missing. The last bits
/// of tips are smaller than that.
#[test]
fn nothing_the_drawing_shows_is_missing() {
    const TWO_CELLS: usize = 32;
    let reports = each(300, |i| {
        missing(&genome(i, None), Generation::V6)
            .into_iter()
            .filter(|area| *area > TWO_CELLS)
            .map(|area| format!("creature {i} lacks a piece of {area} square units"))
            .collect()
    });
    assert_none(&reports);
}
