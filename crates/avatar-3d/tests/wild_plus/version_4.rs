//! Version 4, whose shapes grow from the genome and some of whose creatures
//! are lopsided: its solids are sound and hold together, nothing the drawing
//! shows is missing, an even creature is its own mirror image, from the front
//! each covers its drawing, and it moves as version 3's creatures do.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use avatar_3d::mesh::{check, Mesh, Region};
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::motion::{Actor, Pose, Reaction, FLOOR_GIVE, REACTIONS};
use avatar_3d::wild_plus::{self, Depth, SCALE};
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::{probe_genome, GENOME_LEN};
use avatar_wild_plus::layout::{DrawOrder, Geometry, OutlineStep, PartShape};
use avatar_wild_plus::{Layout, Version};

use crate::contact::apart;
use crate::motion::{lowest, moved_off, skins, witnesses};
use crate::support::{degenerate, median};

type Genome = Box<[u8; GENOME_LEN]>;

/// The two bytes of the genome that say how lopsided a creature is.
const LOPSIDED: [usize; 2] = [3072, 3073];
/// The most triangles a creature may have.
const MOST_TRIANGLES: usize = 12_000;
/// The canvas a creature is drawn on.
const CANVAS: usize = 240;

/// The probe genome of seed `i` as lopsided as `strength` says, from 0,
/// even, to 255, the most there is.
fn genome(i: u64, strength: Option<u8>) -> Genome {
    let mut genome = Box::new(probe_genome(200_000 + i));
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

fn build(i: u64, genome: &[u8; GENOME_LEN], version: Version) -> Model {
    wild_plus::build_with(genome, version, BuildOptions::untextured())
        .unwrap_or_else(|e| panic!("creature {i}: {e}"))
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
        reports[..reports.len().min(40)].join("\n")
    );
}

/// Every part of random creatures and of creatures as lopsided as they get
/// is watertight and faces outward, touches what it grows from, and stands
/// on or over the floor, and none has too many triangles.
#[test]
fn every_version_4_creature_is_sound() {
    let reports = each(1_300, |i| {
        let model = build(i, &random_then_crooked(i, 1_000), Version::V4);
        let mut out = Vec::new();
        if model.triangle_count() > MOST_TRIANGLES {
            out.push(format!(
                "creature {i} has {} triangles",
                model.triangle_count()
            ));
        }
        for part in &model.parts {
            for found in [check::watertight(&part.mesh), check::outward(&part.mesh)] {
                if let Err(e) = found {
                    out.push(format!("creature {i}, {}: {e}", part.name));
                }
            }
            // Where a creature only just touches the floor, its sole can be
            // hardly wider than a hair, but no triangle is a mere line.
            if let Some(t) = degenerate(&part.mesh, 1e-8) {
                out.push(format!(
                    "creature {i}, {}: triangle {t} has no area",
                    part.name
                ));
            }
            if part.mesh.positions.iter().any(|p| p[1] < -1e-9) {
                out.push(format!("creature {i}, {}: below the floor", part.name));
            }
        }
        let loose = apart(&model);
        out.extend(loose.iter().map(|what| format!("creature {i}: {what}")));
        out
    });
    assert_none(&reports);
}

/// A creature at strength 0 is built without the bend: its body is its own
/// mirror image and each part its twin's, bit for bit.
#[test]
fn an_even_creature_is_its_own_mirror_image() {
    let (odd, even) = (AtomicU64::new(0), AtomicU64::new(0));
    let reports = each(80, |i| {
        let genome = genome(i, Some(0));
        let layout = Layout::from_genome(&genome, Version::V4);
        assert!(layout.bend().is_none(), "creature {i}");
        let shape = wild_plus::shape(&layout, &Depth::new(&genome)).expect("a shape");
        let axis = layout.axis_x();
        let mut out = Vec::new();
        if let Err(e) = check::mirror_exact(&shape.body.solid.mesh, axis) {
            out.push(format!("creature {i}: {e}"));
        }
        for pair in shape.parts.windows(2) {
            let [a, b] = [&pair[0], &pair[1]];
            if layout.parts()[a.layout].pair != layout.parts()[b.layout].pair {
                continue;
            }
            // The drawing makes some limbs the odd one of their pair, an ear
            // that flops or a broken horn, and the big toe is on the same
            // side of both feet.
            let points = |k: usize| -> Vec<(f64, f64)> {
                let part = &layout.parts()[k];
                let shapes = part.shapes.iter().flat_map(shape_points);
                std::iter::once(part.root).chain(shapes).collect()
            };
            let (p, q) = (points(a.layout), points(b.layout));
            let mirrored = |(p, q): (&(f64, f64), &(f64, f64))| {
                (2.0 * axis - p.0 - q.0).abs() < 0.25 && (p.1 - q.1).abs() < 0.25
            };
            if p.len() != q.len() || !p.iter().zip(&q).all(mirrored) {
                odd.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            for (p, q) in a.pieces.iter().zip(&b.pieces) {
                if let Err(e) = check::mirror_pair_exact(&p.solid.mesh, &q.solid.mesh, axis) {
                    out.push(format!("creature {i}, part {}: {e}", a.layout));
                }
            }
            even.fetch_add(1, Ordering::Relaxed);
        }
        out
    });
    assert_none(&reports);
    let [odd, even] = [odd, even].map(AtomicU64::into_inner);
    assert!(5 * odd < even, "{odd} odd pairs, {even} even ones");
}

/// The points a shape is drawn through.
fn shape_points(shape: &PartShape) -> Vec<(f64, f64)> {
    match &shape.geometry {
        Geometry::Polygon(points) | Geometry::Line(points) => points.clone(),
        Geometry::Polygons(rings) => rings.concat(),
        Geometry::Tube { path, .. } => path.clone(),
        Geometry::Disc { centre, .. } => vec![*centre],
        _ => Vec::new(),
    }
}

/// One pixel for each canvas unit.
type Mask = Vec<bool>;

/// Fills what the closed rings `rings` cover together.
fn fill(mask: &mut Mask, ring: &[(f64, f64)]) {
    let Ok(region) = Region::new(&[ring.iter().map(|&(x, y)| [x, y]).collect()]) else {
        return;
    };
    for (j, row) in mask.chunks_mut(CANVAS).enumerate() {
        for [a, b] in region.spans_across(j as f64 + 0.5) {
            for (i, m) in row.iter_mut().enumerate() {
                *m |= (a..b).contains(&(i as f64 + 0.5));
            }
        }
    }
}

/// Fills everything nearer than `r` to the line `path`.
fn stroke(mask: &mut Mask, path: &[(f64, f64)], r: f64) {
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b.0 - a.0, b.1 - a.1);
        let l = (d.0 * d.0 + d.1 * d.1).max(1e-12);
        for (j, row) in mask.chunks_mut(CANVAS).enumerate() {
            for (i, m) in row.iter_mut().enumerate() {
                let p = (i as f64 + 0.5 - a.0, j as f64 + 0.5 - a.1);
                let t = ((p.0 * d.0 + p.1 * d.1) / l).clamp(0.0, 1.0);
                let q = (p.0 - t * d.0, p.1 - t * d.1);
                *m |= q.0 * q.0 + q.1 * q.1 <= r * r;
            }
        }
    }
}

/// What the drawing covers with one shape of a part, whose points `to`
/// moves to where they are drawn, its outline's ink included.
fn drawn_shape(shape: &PartShape, to: &dyn Fn((f64, f64)) -> (f64, f64)) -> Mask {
    let mut mask = vec![false; CANVAS * CANVAS];
    let all =
        |points: &[(f64, f64)]| -> Vec<(f64, f64)> { points.iter().map(|p| to(*p)).collect() };
    let ink = 0.5 * shape.outline.map_or(0.0, |o| o.width);
    match &shape.geometry {
        Geometry::Polygon(ring) => inked(&mut mask, all(ring), ink),
        Geometry::Polygons(rings) => rings.iter().for_each(|r| inked(&mut mask, all(r), ink)),
        Geometry::Tube { path, half_widths } => {
            stroke(&mut mask, &all(path), half_widths[0].max(ink));
        }
        Geometry::Line(path) => stroke(&mut mask, &all(path), ink),
        Geometry::Disc { centre, radius } => {
            let c = to(*centre);
            stroke(&mut mask, &[c, (c.0 + 1e-6, c.1)], *radius + ink);
        }
        _ => {}
    }
    mask
}

/// Fills a closed ring and the ink `ink` to either side of it.
fn inked(mask: &mut Mask, mut ring: Vec<(f64, f64)>, ink: f64) {
    fill(mask, &ring);
    ring.extend(ring.first().copied());
    if ink > 0.0 {
        stroke(mask, &ring, ink);
    }
}

/// What the drawing covers with the body, and with the ink of its outline if
/// `inked`.
fn drawn_body(layout: &Layout, ink: bool) -> Mask {
    let to = |p: (f64, f64)| layout.bend().map_or(p, |b| b.at(p));
    // The bend moves the ends of the curves and the points that pull them,
    // as the drawing does.
    let mut outline = layout.outline().clone();
    outline.start = to(outline.start);
    for step in &mut outline.steps {
        *step = match *step {
            OutlineStep::Line(p) => OutlineStep::Line(to(p)),
            OutlineStep::Cubic(a, b, p) => OutlineStep::Cubic(to(a), to(b), to(p)),
        };
    }
    let mut mask = vec![false; CANVAS * CANVAS];
    let ink = if ink {
        0.5 * layout.outline_width()
    } else {
        0.0
    };
    inked(&mut mask, outline.polygon(6), ink);
    mask
}

/// The drawing of each shape of each part, with the part's and the shape's
/// index.
fn drawn_shapes(layout: &Layout) -> Vec<(usize, usize, Mask)> {
    let mut out = Vec::new();
    for (i, part) in layout.parts().iter().enumerate() {
        let to = |p: (f64, f64)| layout.bend().map_or(p, |b| b.part_at(i, p));
        for (k, shape) in part.shapes.iter().enumerate() {
            out.push((i, k, drawn_shape(shape, &to)));
        }
    }
    out
}

/// What `meshes` cover seen straight from the front.
fn silhouette<'a>(model: &Model, meshes: impl Iterator<Item = &'a Mesh>) -> Mask {
    let ext = wild_plus::extension(model);
    let mut mask = vec![false; CANVAS * CANVAS];
    for mesh in meshes {
        for t in &mesh.triangles {
            let ring = t.map(|v| {
                let p = mesh.positions[v as usize];
                (ext.axis + p[0] / SCALE, ext.cut - p[1] / SCALE)
            });
            pixels(ring, |k, _| mask[k] = true);
        }
    }
    mask
}

/// Calls `at` for every pixel whose middle the triangle covers, with the
/// pixel's index and the shares its corners have in the place.
fn pixels([a, b, c]: [(f64, f64); 3], mut at: impl FnMut(usize, [f64; 3])) {
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area == 0.0 {
        return;
    }
    let span = |a: f64, b: f64, c: f64| {
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let edge = CANVAS as f64;
        (lo.clamp(0.0, edge) as usize)..(hi.ceil().clamp(0.0, edge) as usize)
    };
    for j in span(a.1, b.1, c.1) {
        for i in span(a.0, b.0, c.0) {
            let p = (i as f64 + 0.5, j as f64 + 0.5);
            let wa = ((b.0 - p.0) * (c.1 - p.1) - (b.1 - p.1) * (c.0 - p.0)) / area;
            let wb = ((c.0 - p.0) * (a.1 - p.1) - (c.1 - p.1) * (a.0 - p.0)) / area;
            let wc = 1.0 - wa - wb;
            if wa >= 0.0 && wb >= 0.0 && wc >= 0.0 {
                at(j * CANVAS + i, [wa, wb, wc]);
            }
        }
    }
}

fn count(mask: &Mask) -> usize {
    mask.iter().filter(|m| **m).count()
}

fn both(a: &Mask, b: &Mask) -> usize {
    a.iter().zip(b).filter(|(a, b)| **a && **b).count()
}

/// Leaves out the rows below the floor, which cuts the creature off.
fn above(mask: &Mask, model: &Model) -> Mask {
    let rows = (wild_plus::extension(model).cut - 0.5).ceil().max(0.0) as usize;
    let mut mask = mask.clone();
    mask[rows.min(CANVAS) * CANVAS..].fill(false);
    mask
}

/// What a pixel shows: nothing, the body, or a shape of a part, given by the
/// part's and the shape's index.
type Shown = Option<Option<(usize, usize)>>;

/// What each pixel of the drawing shows, without the face, the paint on the
/// skin and the outlines.
fn shown_2d(layout: &Layout) -> Vec<Shown> {
    let mut shown = vec![None; CANVAS * CANVAS];
    let shapes = drawn_shapes(layout);
    let glow =
        |i: usize, k: usize| matches!(layout.parts()[i].shapes[k].geometry, Geometry::Glow { .. });
    let paint = |shown: &mut Vec<Shown>, mask: &Mask, what: Option<(usize, usize)>| {
        for (shown, _) in shown.iter_mut().zip(mask).filter(|(_, m)| **m) {
            *shown = Some(what);
        }
    };
    let group = |shown: &mut Vec<Shown>, order: DrawOrder| {
        for (i, k, mask) in &shapes {
            if layout.parts()[*i].order == order && !glow(*i, *k) {
                paint(shown, mask, Some((*i, *k)));
            }
        }
    };
    group(&mut shown, DrawOrder::Back);
    group(&mut shown, DrawOrder::Behind);
    paint(&mut shown, &drawn_body(layout, true), None);
    group(&mut shown, DrawOrder::Over);
    group(&mut shown, DrawOrder::Front);
    // An eye is drawn over the end of its stalk.
    for eye in layout.stalk_eyes() {
        let mut mask = vec![false; CANVAS * CANVAS];
        let c = eye.drawn;
        stroke(&mut mask, &[c, (c.0 + 1e-6, c.1)], eye.radius);
        paint(&mut shown, &mask, None);
    }
    shown
}

/// What each pixel of `model`, seen straight from the front, shows.
fn shown_3d(layout: &Layout, model: &Model) -> Vec<Shown> {
    let ext = wild_plus::extension(model);
    let built = wild_plus::shape(layout, &ext.depth).expect("a shape");
    // What each part of the model was built from.
    let mut from = vec![None; model.parts.len()];
    for (part, chain) in built.parts.iter().zip(&ext.chains) {
        // An eye's ball comes after the shapes; it covers its stalk, and the
        // drawing draws the eye there, not the stalk.
        for (piece, &k) in part.pieces.iter().zip(&chain.parts) {
            from[k] = Some((part.layout, piece.shape));
        }
    }
    let mut shown = vec![None; CANVAS * CANVAS];
    let mut near = vec![f64::NEG_INFINITY; CANVAS * CANVAS];
    for (part, from) in model.parts.iter().zip(from) {
        let mesh = &part.mesh;
        for t in &mesh.triangles {
            let corners = t.map(|v| mesh.positions[v as usize]);
            let ring = corners.map(|p| (ext.axis + p[0] / SCALE, ext.cut - p[1] / SCALE));
            pixels(ring, |k, w| {
                let z = w[0] * corners[0][2] + w[1] * corners[1][2] + w[2] * corners[2][2];
                if z > near[k] {
                    near[k] = z;
                    shown[k] = Some(from);
                }
            });
        }
    }
    shown
}

/// Nothing the drawing shows is missing in 3D: every shape of a part is
/// built, and no thin stretch of the body, a tentacle's end or a tuft of its
/// coat, is gone. And where the drawing shows a shape, that shape is seen
/// there, or right beside it, from the front. Few are not: where several
/// parts cross, one cannot lie before all of the others and still grow from
/// the body.
#[test]
fn nothing_the_drawing_shows_is_missing() {
    let reports = each(1_000, |i| {
        let genome = genome(i, None);
        let layout = Layout::from_genome(&genome, Version::V4);
        let model = build(i, &genome, Version::V4);
        let floor = wild_plus::extension(&model).cut.floor() as usize;
        let (flat, solid) = (shown_2d(&layout), shown_3d(&layout, &model));
        let mut seen: BTreeMap<(usize, usize), [usize; 3]> = BTreeMap::new();
        for (k, what) in flat.iter().enumerate().take(floor.min(CANVAS) * CANVAS) {
            let Some(Some(what)) = what else {
                continue;
            };
            // A line is hardly wider than a pixel, and one drawn beside the
            // tip of an ear is moved onto it. A band drawn straight across a
            // limb is seen as a bow on one that leans.
            let shape = &layout.parts()[what.0].shapes[what.1];
            let thin = matches!(shape.geometry, Geometry::Line(_)) || shape.piece == "band";
            let far: isize = if thin { 3 } else { 1 };
            let around = (-far..=far)
                .flat_map(|j| (-far..=far).map(move |i| k as isize + j * CANVAS as isize + i));
            let mut around =
                around.filter_map(|k| usize::try_from(k).ok().and_then(|k| solid.get(k)));
            let there = around.any(|s| *s == Some(Some(*what)));
            // Where the two parts of a mirrored pair cross, the drawing draws
            // one over the other. In depth both are at one place, or the
            // creature would not be its own mirror image.
            let pair = |part: usize| layout.parts()[part].pair;
            let twin = matches!(solid[k], Some(Some((part, _)))
                if part != what.0 && pair(part) == pair(what.0));
            let [all, found, by_twin] = seen.entry(*what).or_default();
            *all += 1;
            *found += usize::from(there);
            *by_twin += usize::from(!there && twin);
        }
        let mut out = Vec::new();
        let ext = wild_plus::extension(&model);
        for (part, chain) in layout.parts().iter().zip(&ext.chains) {
            let solid = |s: &&PartShape| !matches!(s.geometry, Geometry::Glow { .. });
            let drawn = part.shapes.iter().filter(solid).count();
            let built = chain.parts.len() - usize::from(part.stalk_eye.is_some());
            if built < drawn {
                out.push(format!(
                    "GONE, creature {i}, {}: {built} of {drawn} shapes",
                    part.name
                ));
            }
        }
        for ((part, k), [all, found, by_twin]) in seen {
            if all >= 12 && 2 * (found + by_twin) < all {
                let part = &layout.parts()[part];
                let what = part.shapes[k].piece;
                out.push(format!(
                    "{} {what}, creature {i}, {}: {found} of {all} pixels",
                    part.kind, part.name
                ));
            }
        }
        let body = above(&drawn_body(&layout, false), &model);
        let covered: Mask = solid.iter().map(Option::is_some).collect();
        let gone = largest_gap(&body, &covered);
        if gone > 40 {
            out.push(format!(
                "GONE, creature {i}, body: {gone} pixels in one place"
            ));
        }
        out
    });
    // How often each kind of thing is, with a few places to look at.
    let mut kinds: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for report in &reports {
        if let Some((kind, place)) = report.split_once(", ") {
            kinds.entry(kind).or_default().push(place);
        }
    }
    println!("{} missing in 1000 creatures", reports.len());
    for (kind, places) in kinds {
        let some = places.iter().step_by(places.len().div_ceil(4));
        let some: Vec<&&str> = some.collect();
        println!("{kind}: {}, such as {some:?}", places.len());
    }
    let (gone, hidden): (Vec<String>, Vec<String>) =
        reports.into_iter().partition(|r| r.starts_with("GONE"));
    assert_none(&gone);
    // One in every hundred creatures or so, each with a pair of them.
    assert!(hidden.len() < 50, "{} hidden", hidden.len());
}

/// The size of the largest connected piece of `drawn` that `solid` doesn't
/// cover.
fn largest_gap(drawn: &Mask, solid: &Mask) -> usize {
    let missing: Mask = drawn.iter().zip(solid).map(|(d, s)| *d && !*s).collect();
    let mut seen = vec![false; missing.len()];
    let mut largest = 0;
    for start in 0..missing.len() {
        if !missing[start] || seen[start] {
            continue;
        }
        let (mut open, mut size) = (vec![start], 0);
        seen[start] = true;
        while let Some(k) = open.pop() {
            size += 1;
            let (i, j) = (k % CANVAS, k / CANVAS);
            let mut next = |ok: bool, k: usize| {
                if ok && missing[k] && !seen[k] {
                    seen[k] = true;
                    open.push(k);
                }
            };
            next(i > 0, k.wrapping_sub(1));
            next(i + 1 < CANVAS, k + 1);
            next(j > 0, k.wrapping_sub(CANVAS));
            next(j + 1 < CANVAS, k + CANVAS);
        }
        largest = largest.max(size);
    }
    largest
}

/// The shares of what the 3D or the 2D creature covers above the floor that
/// both do, over 200 creatures, least first.
fn overlaps(version: Version, strength: Option<u8>) -> Vec<(f64, u64)> {
    let all = Mutex::new(Vec::new());
    each(200, |i| {
        let genome = genome(i, strength);
        let layout = Layout::from_genome(&genome, version);
        let model = build(i, &genome, version);
        let mut drawn = drawn_body(&layout, true);
        for (_, _, mask) in drawn_shapes(&layout) {
            drawn.iter_mut().zip(mask).for_each(|(d, m)| *d |= m);
        }
        let drawn = above(&drawn, &model);
        let solid = silhouette(&model, model.parts.iter().map(|p| &p.mesh));
        let shared = both(&drawn, &solid) as f64;
        let share = shared / (count(&drawn) + count(&solid)) as f64;
        all.lock()
            .expect("no check panics")
            .push((share / (1.0 - share), i));
        Vec::new()
    });
    let mut all = all.into_inner().expect("no check panics");
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all
}

/// From the front a version 4 creature covers its drawing as well as version
/// 3's creature of the same genome does, also when it is as lopsided as it
/// gets.
#[test]
fn a_version_4_creature_covers_its_drawing_from_the_front() {
    let measures = [
        overlaps(Version::V3, None),
        overlaps(Version::V4, None),
        overlaps(Version::V4, Some(255)),
    ];
    for m in &measures {
        println!("median {:.4}, least {:?}", m[100].0, &m[..8]);
    }
    let [before, random, crooked] =
        measures.map(|m| (median(m.iter().map(|m| m.0).collect()), m[0].0));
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

/// Every mood at rest, and in the neutral mood every reaction at a few times
/// spread over it and at its peak, without idle motion.
fn poses(model: &Model) -> Vec<(String, Pose)> {
    const STEPS: u32 = 5;
    let still = |mood| Actor::new(model, mood).without_idle();
    let mut out: Vec<(String, Pose)> = MOODS
        .iter()
        .map(|mood| (format!("{mood:?}"), still(*mood).evaluate(0.0)))
        .collect();
    for reaction in REACTIONS {
        let clip = model.motion.reaction(reaction);
        let mut actor = still(Mood::Neutral);
        actor.play(0.0, reaction);
        let spread = (1..STEPS).map(|k| clip.duration * f64::from(k) / f64::from(STEPS));
        for t in spread.chain(clip.peak) {
            out.push((format!("{} at {t:.2}", reaction.name()), actor.evaluate(t)));
        }
    }
    out
}

/// The farthest a turning part may come off what it grows from, in canvas
/// units. A tail or a claw that only just reaches the body lifts off it a
/// little in some moods. At version 3 the farthest of 160 creatures' parts
/// come off by 4.7.
const LIFTS: f64 = 3.5;

/// No mood and no reaction takes a part off the body farther than at version
/// 3 or through the floor, also on a creature as lopsided as it gets.
#[test]
fn a_moving_version_4_creature_holds_together() {
    let reports = each(40, |i| {
        let model = build(i, &random_then_crooked(i, 20), Version::V4);
        let hosts = witnesses(&model, 24);
        let mut out = Vec::new();
        for (what, pose) in poses(&model) {
            let skins = skins(&model, &pose);
            for (part, list) in &hosts {
                if let Some(gap) =
                    moved_off(&model, &skins, list).filter(|gap| *gap > LIFTS * SCALE)
                {
                    out.push(format!(
                        "creature {i}, {what}: {} is {:.2} canvas units off",
                        model.parts[*part].name,
                        gap / SCALE
                    ));
                }
            }
            let low = lowest(&model, &skins, 0..model.parts.len());
            if low < -FLOOR_GIVE {
                out.push(format!("creature {i}, {what}: a vertex at {low}"));
            }
        }
        out
    });
    assert_none(&reports);
}

/// Blocked is version 3's worried waiting and not version 2's anger, which
/// shakes the trunk and hops.
#[test]
fn a_blocked_creature_waits_as_version_3_does() {
    for i in 0..12 {
        let genome = genome(i, None);
        // The farthest the trunk turns to a side or the creature leaves the
        // floor.
        let unrest = |version| {
            let model = build(i, &genome, version);
            let [root, body] = ["root", "body"].map(|b| model.bone(b).expect("a trunk"));
            let mut actor = Actor::new(&model, Mood::Blocked).without_idle();
            actor.play(0.0, Reaction::Blocked);
            (1..28)
                .map(|k| {
                    let pose = actor.evaluate(0.06 * f64::from(k));
                    pose.bones[body][8].abs().max(pose.bones[root][13].abs())
                })
                .fold(0.0, f64::max)
        };
        let [angry, waiting, now] = [Version::V2, Version::V3, Version::V4].map(unrest);
        assert!(angry > 0.03, "creature {i}: version 2 is at rest, {angry}");
        assert!(
            waiting < 1e-9 && now < 1e-9,
            "creature {i}: {waiting} at version 3, {now} at version 4"
        );
    }
}
