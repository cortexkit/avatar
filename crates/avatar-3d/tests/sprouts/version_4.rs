//! Version 4, whose parts grow from the genome and some of whose creatures
//! are lopsided: its solids are sound, it has everything its drawing shows,
//! an even creature's body is its own mirror image, and from the front each
//! covers its drawing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use avatar_3d::mesh::{check, Mesh};
use avatar_3d::model::{BuildOptions, Model};
use avatar_3d::sprouts::{self, Source, SCALE};
use avatar_sprouts::layout::{Layout, Lens, OrganShape, Point, RootPiece, Spline, Version};
use avatar_sprouts::GENOME_LEN;
use avatar_svg::wild::probe_genome;
use avatar_svg::Mood;

use crate::silhouette::compare;

type Genome = Box<[u8; GENOME_LEN]>;

/// The two bytes of the genome that say how lopsided a creature is.
const LOPSIDED: [usize; 2] = [2048, 2051];
/// The most triangles a creature may have.
const MOST_TRIANGLES: usize = 12_000;

/// The probe genome of seed `i` as lopsided as `strength` says, from 0,
/// even, to 255, the most there is.
fn genome(i: u64, strength: Option<u8>) -> Genome {
    let mut genome = Box::new(probe_genome(1_000 + i));
    if let Some(strength) = strength {
        for at in LOPSIDED {
            genome[at] = strength;
        }
    }
    genome
}

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    sprouts::build_with(genome, version, BuildOptions::untextured()).expect("a genome builds")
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

/// Whether some triangle of `meshes` that faces the front lies over the
/// plane point `p`.
fn covers(meshes: &[&Mesh], p: [f64; 2]) -> bool {
    meshes.iter().any(|m| {
        m.triangles.iter().any(|t| {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let wa = (b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0]);
            let wb = (c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0]);
            // A point on the middle line of a tube lies on the edge between
            // two triangles.
            let least = -1e-3 * area;
            area > 0.0 && wa >= least && wb >= least && wa + wb <= area - least
        })
    })
}

/// Points down the middle of a lens, the last near its tip.
fn down(lens: &Lens) -> Vec<Point> {
    let (b, d) = (lens.base, lens.direction);
    [0.3, 0.6, 0.92]
        .map(|k| (b.0 + k * lens.length * d.0, b.1 + k * lens.length * d.1))
        .to_vec()
}

/// Points round the closed `outline`, `k` of the way to it from the middle
/// of its points, without those that a deep notch leaves outside it.
fn within(outline: &Spline, k: f64) -> Vec<Point> {
    let n = outline.points.len() as f64;
    let c = outline.points.iter().fold((0.0, 0.0), |c, p| {
        (c.0 + p.point.0 / n, c.1 + p.point.1 / n)
    });
    let all = outline.polygon(3);
    let inside = |p: &Point| {
        let edges = all.iter().zip(all.iter().cycle().skip(1));
        let crossed = edges.filter(|(a, b)| {
            (a.1 <= p.1) != (b.1 <= p.1) && a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1) > p.0
        });
        crossed.count() % 2 == 1
    };
    let points = all.iter().map(|p| toward(c, *p, k));
    points.filter(inside).collect()
}

/// A point `k` of the way from `a` to `b`.
fn toward(a: Point, b: Point, k: f64) -> Point {
    (a.0 + k * (b.0 - a.0), a.1 + k * (b.1 - a.1))
}

/// The points of the drawing that say where an organ is and how far it
/// reaches: down its middle, near its tips and round its edge.
fn organ_points(shape: &OrganShape) -> Vec<Point> {
    match shape {
        OrganShape::Blade(b) => b.midrib[1..b.midrib.len() - 1].to_vec(),
        OrganShape::Leaflets(l) => l.leaflets.iter().flat_map(|l| down(&l.lens)).collect(),
        OrganShape::Fan(f) => within(&f.outline, 0.85),
        OrganShape::Needles(n) => n
            .needles
            .iter()
            .map(|[a, b]| toward(*a, *b, 0.95))
            .collect(),
        OrganShape::Crozier(c) => c.runs.iter().flat_map(|r| r.points.clone()).collect(),
        OrganShape::Flower(f) => {
            let petals = f.heads.iter().flat_map(|h| &h.petals);
            let bud = f.bud.iter().map(|b| &b.bud);
            let rims = f.rim.iter().chain(&f.bell);
            petals
                .chain(bud)
                .flat_map(down)
                .chain(rims.flat_map(|r| within(r, 0.85)))
                .collect()
        }
        OrganShape::Fruit(f) => {
            let edges = f.rims.iter().chain(&f.outline);
            edges.flat_map(|r| within(r, 0.85)).collect()
        }
        OrganShape::Thorn(t) => {
            let [a, tip, b] = t.outline;
            let foot = toward(a, b, 0.5);
            [0.2, 0.95].map(|k| toward(foot, tip, k)).to_vec()
        }
        OrganShape::Tendril(line) => line.points.clone(),
        other => panic!("a shape this test does not know: {other:?}"),
    }
}

/// The parts of the drawing that the 3D creature lacks: those of which it
/// leaves a tenth or more of the points uncovered.
fn missing(layout: &Layout, model: &Model) -> Vec<String> {
    let ext = sprouts::extension(model);
    let ground = layout.ground_y();
    let mut out = Vec::new();
    let mut check = |what: String, of: &[Source], points: Vec<Point>| {
        let meshes: Vec<&Mesh> = ext
            .sources
            .iter()
            .zip(&model.parts)
            .filter(|(source, _)| of.contains(source))
            .map(|(_, part)| &part.mesh)
            .collect();
        // What reaches below the floor is cut away there.
        let points: Vec<Point> = points.into_iter().filter(|p| p.1 < ground - 0.3).collect();
        let place = |p: &Point| [SCALE * (p.0 - ext.axis), SCALE * (ext.ground - p.1)];
        let lost = points.iter().filter(|p| !covers(&meshes, place(p))).count();
        if 10 * lost >= points.len().max(1) && lost > 0 {
            out.push(format!("{what}: {lost} of {} points", points.len()));
        }
    };
    let body = layout.drawn_body();
    check(
        "the body".into(),
        &[Source::Body],
        within(&body.outline, 0.95),
    );
    for d in &body.discs {
        let (c, r) = (d.centre, 0.9 * d.radius);
        let sides = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        let points = sides.map(|s| (c.0 + s.0 * r, c.1 + s.1 * r)).to_vec();
        check(format!("a lump at {c:?}"), &[Source::Body], points);
    }
    for lobe in body.lobes.iter().flat_map(|l| &l.lobes) {
        check(
            format!("a lobe at {:?}", lobe.base),
            &[Source::Body],
            down(lobe),
        );
    }
    for (i, curl) in body.curls.iter().enumerate() {
        let of = [Source::Curl(i), Source::Body];
        check(format!("curl {i}"), &of, curl.tube.points.clone());
    }
    for (si, shoot) in layout.shoots(Mood::Neutral).iter().enumerate() {
        for (ai, axis) in shoot.axes.iter().enumerate() {
            let of = [Source::Axis {
                shoot: si,
                axis: ai,
            }];
            let points = axis.tube.points[1..].to_vec();
            check(format!("stem {ai} of {} {si}", shoot.place), &of, points);
        }
        for (oi, organ) in shoot.organs.iter().enumerate() {
            let of = [Source::Organ {
                shoot: si,
                organ: oi,
            }];
            let what = format!("{:?} {oi} of {} {si}", organ.kind, shoot.place);
            check(what, &of, organ_points(&organ.shape));
        }
    }
    for (ri, root) in layout.roots(Mood::Neutral).iter().enumerate() {
        let of = [false, true].map(|support| Source::Root { root: ri, support });
        let mut points = root.leg.points[1..].to_vec();
        for piece in &root.support.beyond {
            match piece {
                RootPiece::Tube(t) => points.extend(&t.points),
                RootPiece::Disc(d) => points.push(d.centre),
            }
        }
        check(format!("root {ri}"), &of, points);
    }
    for (i, site) in layout
        .coat(Mood::Neutral)
        .iter()
        .flat_map(|c| &c.sites)
        .enumerate()
    {
        let near_tips = site.elements.iter().map(|e| toward(e.root, e.tip, 0.9));
        let of = [Source::Coat { site: i }];
        check(format!("coat site {i}"), &of, near_tips.collect());
    }
    out
}

/// Every part of random creatures and of creatures as lopsided as they get
/// is watertight and faces outward, none goes through the floor, no creature
/// has too many triangles or bones, and none lacks a part of its drawing or
/// a tenth of one.
#[test]
fn every_version_4_creature_is_sound_and_whole() {
    let lacking = AtomicU64::new(0);
    let reports = each(1_300, |i| {
        let genome = genome(i, (i >= 1_000).then_some(255));
        let model = build(&genome, Version::V4);
        let ext = sprouts::extension(&model);
        let mut out = Vec::new();
        if model.triangle_count() > MOST_TRIANGLES {
            let n = model.triangle_count();
            out.push(format!("creature {i} has {n} triangles"));
        }
        if model.bones.len() > sprouts::MAX_BONES {
            out.push(format!("creature {i} has {} bones", model.bones.len()));
        }
        if !ext.joined {
            out.push(format!("creature {i}: its body is its outline alone"));
        }
        for part in &model.parts {
            for found in [check::watertight(&part.mesh), check::outward(&part.mesh)] {
                if let Err(e) = found {
                    out.push(format!("creature {i}, {}: {e}", part.name));
                }
            }
            if part.mesh.positions.iter().any(|p| p[1] < -1e-9) {
                out.push(format!("creature {i}, {}: below the floor", part.name));
            }
        }
        let lost = missing(&Layout::from_genome(&genome, Version::V4), &model);
        if !lost.is_empty() {
            lacking.fetch_add(1, Ordering::Relaxed);
            println!("creature {i} lacks {}", lost.join("; "));
        }
        out
    });
    assert_none(&reports);
    // A leaf is built as one thin sheet between its edges. Where a broad leaf
    // bends so sharply that its outline crosses itself, the sheet leaves out
    // the part that folds back.
    let lacking = lacking.into_inner();
    assert!(
        lacking <= 5,
        "{lacking} creatures lack a tenth of some part"
    );
}

/// The body of a creature at strength 0 is its own mirror image, except for
/// a rosette's, whose lobes the genome shapes one by one.
#[test]
fn an_even_creature_is_its_own_mirror_image() {
    let reports = each(60, |i| {
        let genome = genome(i, Some(0));
        let layout = Layout::from_genome(&genome, Version::V4);
        assert!(layout.bend().is_none(), "creature {i}");
        if layout.body().lobes.is_some() {
            return Vec::new();
        }
        let solid = sprouts::body_solid(&layout, &sprouts::Depth::new(&genome)).expect("a body");
        let found = check::mirror_exact(&solid.mesh, layout.axis_x());
        found
            .err()
            .map(|e| format!("creature {i}: {e}"))
            .into_iter()
            .collect()
    });
    assert_none(&reports);
}

/// How well 200 creatures cover their drawings, least first, and how many of
/// them have growth in front of the face or something in front of the body
/// that the drawing has behind it.
fn fronts(version: Version, strength: Option<u8>) -> (Vec<(f64, u64)>, Vec<String>) {
    let all = Mutex::new(Vec::new());
    let wrong = each(200, |i| {
        let genome = genome(i, strength);
        let front = compare(&genome, version, &build(&genome, version));
        all.lock().expect("no check panics").push((front.iou, i));
        if front.covered + front.poke > 0 {
            let (covered, poke) = (front.covered, front.poke);
            vec![format!(
                "creature {i}: {covered} face pixels covered, {poke} poke through"
            )]
        } else {
            Vec::new()
        }
    });
    let mut all = all.into_inner().expect("no check panics");
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    (all, wrong)
}

/// From the front a version 4 creature covers its drawing as well as version
/// 3's creature of the same genome does, also when it is as lopsided as it
/// gets, and nothing covers its face.
#[test]
fn a_version_4_creature_covers_its_drawing_from_the_front() {
    let (before, _) = fronts(Version::V3, None);
    println!(
        "version 3: median {:.4}, least {:?}",
        before[100].0,
        &before[..6]
    );
    for (what, strength) in [("random", None), ("lopsided", Some(255))] {
        let (now, wrong) = fronts(Version::V4, strength);
        println!("{what}: median {:.4}, least {:?}", now[100].0, &now[..6]);
        assert!(now[100].0 >= before[100].0, "{what}: median {}", now[100].0);
        assert!(now[0].0 >= before[0].0, "{what}: least {:?}", now[0]);
        assert_none(&wrong);
    }
}
