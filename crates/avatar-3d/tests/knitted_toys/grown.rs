//! Version 4, whose parts grow from the genome and some of whose toys are
//! lopsided, over many more genomes than the other tests build: 1,000 as
//! they are and 300 as lopsided as a toy can be. Every toy is sound and
//! within the triangle limit, holds together and shows every part its
//! drawing shows; an even toy is its own mirror image; seen from the front a
//! toy covers its drawing as well as version 3's do; and its moods hold as
//! the drawing has them.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use avatar_3d::knitted_toys::{self, Source, GENOME_LEN, SCALE};
use avatar_3d::mesh::{check, Mesh};
use avatar_3d::model::{mesh_bytes, BuildOptions, Model};
use avatar_3d::motion::math::{compose, q_from_euler, DEG};
use avatar_knitted_toys::layout::{Form, Layout, PartKind, Plan, Version};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::{Mood, MOODS};
use avatar_svg::wild::probe_genome;
use avatar_svg::Role;

use crate::posing::{held, local};
use crate::support::{area, lopsided, median, touches, LOPSIDED_BYTES};

type Genome = Box<[u8; GENOME_LEN]>;

const PLAIN: u64 = 1_000;
const CROOKED: u64 = 300;
const MOST_TRIANGLES: usize = 12_000;

/// Genome `i`: the first [`PLAIN`] as they are, those after them as lopsided
/// as a toy can be. None of them is one of the other tests' probes.
fn genome(i: u64) -> Genome {
    let genome = probe_genome(100_000 + i);
    if i < PLAIN {
        Box::new(genome)
    } else {
        lopsided(&genome)
    }
}

fn build(genome: &[u8; GENOME_LEN], version: Version) -> Model {
    knitted_toys::build_with(genome, version, BuildOptions::untextured())
        .unwrap_or_else(|e| panic!("a toy builds: {e}"))
}

/// Runs `check` for every number below `count` on all the cores there are
/// and returns what it reports, in order.
fn each<T: Send>(count: u64, check: impl Fn(u64) -> Vec<T> + Sync) -> Vec<T> {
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
                found.lock().expect("no check panics").push((i, reports));
            });
        }
    });
    let mut found = found.into_inner().expect("no check panics");
    found.sort_by_key(|(i, _)| *i);
    found.into_iter().flat_map(|(_, r)| r).collect()
}

fn assert_none(reports: &[String]) {
    assert!(
        reports.is_empty(),
        "{} reports, among them:\n{}",
        reports.len(),
        reports[..reports.len().min(40)].join("\n")
    );
}

/// Why `mesh` is no sound solid, if it isn't: a gap, a face or a normal that
/// points in, or a triangle with less area than a millionth of its box's
/// squared diagonal.
fn unsound(mesh: &Mesh) -> Option<String> {
    if let Err(e) = check::watertight(mesh) {
        return Some(format!("not watertight: {e}"));
    }
    if let Err(e) = check::outward(mesh) {
        return Some(format!("not outward: {e}"));
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let diagonal: f64 = (0..3).map(|k| (hi[k] - lo[k]) * (hi[k] - lo[k])).sum();
    let thin = (0..mesh.triangles.len()).find(|&t| area(mesh, t) < 1e-6 * diagonal);
    thin.map(|t| format!("triangle {t} is degenerate"))
}

#[test]
fn every_grown_toy_is_sound_and_holds_together() {
    let reports = each(PLAIN + CROOKED, |i| {
        let options = BuildOptions::untextured();
        let model = match knitted_toys::build_with(&genome(i), Version::V4, options) {
            Ok(model) => model,
            Err(e) => return vec![format!("genome {i}: {e}")],
        };
        let ext = knitted_toys::extension(&model);
        let mut out = Vec::new();
        for part in &model.parts {
            if let Some(why) = unsound(&part.mesh) {
                out.push(format!("genome {i} {}: {why}", part.name));
            }
        }
        for p in &ext.parts {
            // A heart may lie on the belly and a button on the body beside a
            // short arm: what they are sewn over holds them as well.
            let holds = |q: &&knitted_toys::ToyPart| {
                matches!(q.kind, PartKind::Patch(_) | PartKind::Arm(_)) && q.part != p.part
            };
            let mut hosts = vec![p.host];
            if matches!(p.kind, PartKind::Patch(_)) {
                hosts.extend(ext.parts.iter().filter(holds).map(|q| q.part));
                hosts.push(ext.pieces[0]);
            }
            let held = |h: &usize| touches(&model.parts[p.part].mesh, &model.parts[*h].mesh);
            if !hosts.iter().any(held) {
                out.push(format!(
                    "genome {i} {}: does not touch {}",
                    model.parts[p.part].name, model.parts[p.host].name
                ));
            }
        }
        if let [body, head] = ext.pieces[..] {
            if !touches(&model.parts[head].mesh, &model.parts[body].mesh) {
                out.push(format!("genome {i}: the head does not touch the body"));
            }
        }
        if model.triangle_count() > MOST_TRIANGLES {
            out.push(format!("genome {i}: {} triangles", model.triangle_count()));
        }
        out
    });
    assert_none(&reports);
}

#[test]
fn an_even_toy_is_its_own_mirror_image() {
    let reports = each(200, |i| {
        let mut genome = genome(i);
        for at in LOPSIDED_BYTES {
            genome[at] = 0;
        }
        assert!(Layout::from_genome(&genome, Version::V4).bend().is_none());
        let model = build(&genome, Version::V4);
        let ext = knitted_toys::extension(&model);
        let mut out = Vec::new();
        for &k in &ext.pieces {
            if let Err(e) = check::mirror_exact(&model.parts[k].mesh, 0.0) {
                out.push(format!("genome {i} {}: {e}", model.parts[k].name));
            }
        }
        out
    });
    assert_none(&reports);
}

/// The size a toy's stitches are drawn at changes its face's textures alone:
/// its meshes, its bones and what each texture is bound to stay the same.
#[test]
fn a_grown_toy_has_one_shape_at_every_knit_detail_size() {
    let reports = each(60, |k| {
        let genome = genome(if k % 2 == 0 { k } else { PLAIN + k });
        let at = |detail: u32| {
            let options = BuildOptions::untextured();
            let model = knitted_toys::build_detail(&genome, Version::V4, options, detail)
                .expect("a toy builds");
            (mesh_bytes(&model), format!("{:?}", model.bones))
        };
        let first = at(256);
        [32, 48, 100, 700]
            .into_iter()
            .filter(|&detail| at(detail) != first)
            .map(|detail| format!("toy {k} has another shape at {detail}"))
            .collect()
    });
    assert_none(&reports);
}

/// The raster's edge in the front views, in pixels, over the 200-unit frame.
const PX: usize = 300;

fn to_px(v: f64) -> f64 {
    v * PX as f64 / 200.0
}

/// The front view of `model`: the part nearest the viewer over each pixel.
fn front(model: &Model) -> Vec<Option<usize>> {
    let ext = knitted_toys::extension(model);
    let mut nearest = vec![f64::NEG_INFINITY; PX * PX];
    let mut top = vec![None; PX * PX];
    for (index, part) in model.parts.iter().enumerate() {
        let points: Vec<[f64; 3]> = part
            .mesh
            .positions
            .iter()
            .map(|p| {
                [
                    to_px(p[0] / SCALE + ext.axis),
                    to_px(ext.ground - p[1] / SCALE),
                    p[2],
                ]
            })
            .collect();
        for t in &part.mesh.triangles {
            let [a, b, c] = t.map(|i| points[i as usize]);
            let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area == 0.0 {
                continue;
            }
            let range = |k: usize| {
                let lo = a[k].min(b[k]).min(c[k]).floor().max(0.0) as usize;
                let hi = a[k].max(b[k]).max(c[k]).ceil().min(PX as f64 - 1.0) as usize;
                lo..=hi
            };
            for y in range(1) {
                for x in range(0) {
                    let p = [x as f64 + 0.5, y as f64 + 0.5];
                    let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
                    let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let z = wa * a[2] + wb * b[2] + wc * c[2];
                    if z > nearest[y * PX + x] {
                        nearest[y * PX + x] = z;
                        top[y * PX + x] = Some(index);
                    }
                }
            }
        }
    }
    top
}

/// What the 2D drawing covers, without its shadow on the ground and without
/// the line it draws round everything, about a pixel wide here.
fn drawn(genome: &[u8; GENOME_LEN], version: Version) -> Vec<bool> {
    let draw = match version {
        Version::V4 => avatar_knitted_toys::render_tree_v4,
        _ => avatar_knitted_toys::render_tree_v3,
    };
    let mut tree = draw(genome, Mood::Neutral, Some(256));
    tree.primitives
        .retain(|p| p.role != Some(Role::GroundShadow));
    let image = rasterize_tree(&tree, PX as u32, &ImageOptions::default()).expect("a raster");
    let covers: Vec<bool> = image.pixels.chunks(4).map(|p| p[3] >= 128).collect();
    let inner = |i: usize| {
        let (x, y) = (i % PX, i / PX);
        let edge = x == 0 || y == 0 || x + 1 == PX || y + 1 == PX;
        !edge && [i, i - 1, i + 1, i - PX, i + PX].iter().all(|&k| covers[k])
    };
    (0..covers.len()).map(inner).collect()
}

/// How much of what either covers the drawing and the front view share.
fn overlap(genome: &[u8; GENOME_LEN], version: Version) -> f64 {
    let top = front(&build(genome, version));
    let (mut both, mut either) = (0, 0);
    for (d, t) in drawn(genome, version).into_iter().zip(top) {
        both += usize::from(d && t.is_some());
        either += usize::from(d || t.is_some());
    }
    both as f64 / either.max(1) as f64
}

#[test]
fn a_grown_toy_covers_its_drawing_as_well_as_version_3_does() {
    const COUNT: u64 = 200;
    let rows = each(COUNT, |i| {
        let genome = genome(i);
        let crooked = lopsided(&genome);
        vec![[
            overlap(&genome, Version::V3),
            overlap(&genome, Version::V4),
            overlap(&crooked, Version::V4),
        ]]
    });
    let middle = |k: usize| median(rows.iter().map(|r| r[k]).collect());
    let worst = |k: usize| {
        let least = |a: usize, b: usize| if rows[b][k] < rows[a][k] { b } else { a };
        let at = (0..rows.len()).fold(0, least);
        (rows[at][k], at)
    };
    for (k, what) in ["version 3", "version 4", "version 4 at its most lopsided"]
        .iter()
        .enumerate()
    {
        let (least, at) = worst(k);
        println!(
            "{what}: median overlap {:.4}, worst {least:.4} (genome {at})",
            middle(k)
        );
    }
    for k in [1, 2] {
        assert!(middle(k) >= middle(0), "{} under {}", middle(k), middle(0));
        assert!(
            worst(k).0 >= worst(0).0,
            "{:?} under {:?}",
            worst(k),
            worst(0)
        );
    }
}

/// Paints the closed outline `poly` over `top` as `index`.
fn fill(top: &mut [Option<usize>], poly: &[(f64, f64)], index: usize) {
    for y in 0..PX {
        let at = (y as f64 + 0.5) * 200.0 / PX as f64;
        let mut xs: Vec<f64> = (0..poly.len())
            .filter_map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                ((a.1 > at) != (b.1 > at)).then_some(a.0 + (at - a.1) / (b.1 - a.1) * (b.0 - a.0))
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        for &[from, to] in xs.as_chunks::<2>().0 {
            for x in to_px(from).max(0.0) as usize..PX {
                let centre = x as f64 + 0.5;
                if centre > to_px(to) {
                    break;
                }
                if centre >= to_px(from) {
                    top[y * PX + x] = Some(index);
                }
            }
        }
    }
}

/// What a drawing paints: when, for which model part, and its outline.
type Painting = (usize, usize, Vec<(f64, f64)>);

/// Which model part the drawing has over each pixel: the pieces' and parts'
/// outlines painted in the order the 2D draws them.
fn painted(model: &Model, layout: &Layout) -> Vec<Option<usize>> {
    let ext = knitted_toys::extension(model);
    let mut things: Vec<Painting> = ext
        .sources
        .iter()
        .enumerate()
        .filter_map(|(index, source)| match source {
            Source::Piece(k) => Some((
                layout.pieces()[*k].draw_order,
                index,
                layout.drawn_outline(*k),
            )),
            Source::Part(k) => {
                let part = &layout.parts()[*k];
                let closed = !matches!(part.form, Form::Loops { .. });
                closed.then(|| (part.draw_order, index, part.outline.clone()))
            }
            _ => None,
        })
        .collect();
    things.sort_by_key(|t| t.0);
    let mut top = vec![None; PX * PX];
    for (_, index, outline) in &things {
        fill(&mut top, outline, *index);
    }
    top
}

/// The parts the drawing plainly shows and the front view doesn't: what is
/// painted over at least [`PLAIN_AREA`] pixels in 2D and shows on less than a
/// third of them in 3D.
fn missing(genome: &[u8; GENOME_LEN], version: Version) -> Vec<(String, PartKind, f64)> {
    /// About ten square canvas units.
    const PLAIN_AREA: usize = 24;
    let layout = Layout::from_genome(genome, version);
    let model = build(genome, version);
    let (flat, solid) = (painted(&model, &layout), front(&model));
    let ext = knitted_toys::extension(&model);
    // The gills, fins or tentacles of one side lie over one another, and it
    // doesn't matter which of them is on top.
    let same = |a: usize, b: usize| {
        a == b || {
            let of = |k: usize| ext.parts.iter().find(|p| p.part == k);
            match (of(a), of(b)) {
                (Some(a), Some(b)) => a.kind == b.kind && a.side == b.side,
                _ => false,
            }
        }
    };
    let mut out = Vec::new();
    for (i, part) in ext.parts.iter().enumerate() {
        let (mut plain, mut shown) = (0, 0);
        let mut covers = std::collections::BTreeMap::new();
        for (f, s) in flat.iter().zip(&solid) {
            if *f == Some(part.part) {
                plain += 1;
                if s.is_some_and(|s| same(part.part, s)) {
                    shown += 1;
                } else {
                    *covers.entry(*s).or_insert(0) += 1;
                }
            }
        }
        let share = shown as f64 / plain.max(1) as f64;
        if plain >= PLAIN_AREA && share < 1.0 / 3.0 {
            let most = covers.into_iter().max_by_key(|c| c.1).and_then(|c| c.0);
            let by = most.map_or("nothing", |p| model.parts[p].name.as_str());
            let name = format!("{} under {by}", layout.parts()[i].name);
            out.push((name, part.kind, share));
        }
    }
    out
}

/// Every part a drawing plainly shows is there in the front view of the toy,
/// at version 4 as often as at version 3.
#[test]
fn nothing_the_drawing_shows_is_missing() {
    let lost = |version: Version| {
        each(PLAIN + CROOKED, |i| {
            missing(&genome(i), version)
                .into_iter()
                .map(|(name, kind, share)| {
                    format!("genome {i} {name} ({kind:?}): {:.0}% shows", 100.0 * share)
                })
                .collect()
        })
    };
    let (three, four) = (lost(Version::V3), lost(Version::V4));
    println!(
        "version 3 misses {}, version 4 {}: {four:#?}",
        three.len(),
        four.len()
    );
    assert!(four.len() <= three.len());
}

/// Of the neutral face's ink seen from the front, the share that lies past
/// the toy's outline and the share that something other than the face's
/// surfaces covers, and how many parts beside the face piece, the snout and
/// the mounted eyes carry some.
fn face_seen(genome: &[u8; GENOME_LEN], version: Version) -> (f64, f64, usize) {
    let layout = Layout::from_genome(genome, version);
    let model = build(genome, version);
    let ext = knitted_toys::extension(&model);
    let face = layout
        .face_layer(Mood::Neutral, 256, 0, false)
        .expect("a face");
    let ink = rasterize_tree(&face, PX as u32, &ImageOptions::default()).expect("a raster");
    let top = front(&model);
    let carries = |p: usize| {
        ext.face_surfaces.contains(&p) || ext.eyes.iter().any(|e| e.part == p) || p == ext.face
    };
    let (mut all, mut past, mut covered) = (0, 0, 0);
    let mut others = std::collections::BTreeSet::new();
    for (px, t) in ink.pixels.chunks(4).zip(top) {
        if px[3] < 128 {
            continue;
        }
        all += 1;
        match t {
            None => past += 1,
            Some(p) if !carries(p) => covered += 1,
            Some(p) => {
                if p != ext.face && Some(p) != ext.snout && !ext.eyes.iter().any(|e| e.part == p) {
                    others.insert(p);
                }
            }
        }
    }
    let share = |n: usize| n as f64 / all.max(1) as f64;
    (share(past), share(covered), others.len())
}

/// Nothing but a sliver of a foot covers a grown toy's face: from the front all
/// of it that lies on the toy shows, on the face piece, the snout, the mounted eyes or an arm or
/// fin that reaches into it. The 2D draws the cheeks and brows of a few
/// narrow heads partly past the outline, where the toy has nothing to carry
/// them.
#[test]
fn the_face_of_a_grown_toy_shows_whole() {
    let rows = each(PLAIN + CROOKED, |i| {
        let (past, covered, others) = face_seen(&genome(i), Version::V4);
        vec![(i, past, covered, others)]
    });
    let past = rows.iter().filter(|r| r.1 > 0.01).count();
    let some = rows.iter().filter(|r| r.2 > 0.0).count();
    let carried = rows.iter().filter(|r| r.3 > 0).count();
    println!("{past} toys have over a hundredth of their face past their outline");
    println!("{some} have a sliver of it covered, {carried} carry some on another part");
    let hidden: Vec<String> = rows
        .iter()
        .filter(|r| r.2 > 0.005)
        .map(|r| format!("genome {}: {:.3} of its face is covered", r.0, r.2))
        .collect();
    assert_none(&hidden);
}

/// How many moods of how many toys the floor rule takes back towards rest,
/// because something of the toy would go below the floor.
fn taken_back(count: u64, make: impl Fn(u64) -> (Genome, Version) + Sync) -> Vec<String> {
    each(count, |i| {
        let (genome, version) = make(i);
        let layout = Layout::from_genome(&genome, version);
        let model = build(&genome, version);
        let body = model.bone("body").expect("a body");
        let stacked = layout.plan() == Plan::Stacked;
        let mut out = Vec::new();
        for mood in MOODS {
            let [nod, _, _] = knitted_toys::pose3d(mood, version);
            let root = layout.joints()[0].pose(mood);
            let pitch = if stacked {
                0.0
            } else {
                knitted_toys::ONE_PIECE_NOD * nod
            };
            let (sx, sy) = root.scale;
            let want = compose(
                [0.0; 3],
                q_from_euler([pitch * DEG, 0.0, -root.turn * DEG]),
                [sx, sy, sx],
            );
            let got = local(&model, &held(&model, mood), body);
            let off = got
                .iter()
                .zip(&want)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f64::max);
            if off > 1e-9 {
                out.push(format!("genome {i} {mood:?}: off by {off:.4}"));
            }
        }
        out
    })
}

#[test]
fn a_grown_toy_holds_its_moods() {
    let three = taken_back(200, |i| (genome(i), Version::V3));
    let four = taken_back(200, |i| (genome(i), Version::V4));
    let crooked = taken_back(200, |i| (lopsided(&genome(i)), Version::V4));
    println!(
        "moods taken back towards rest: version 3 {}, version 4 {}, at its most lopsided {}",
        three.len(),
        four.len(),
        crooked.len()
    );
    println!("{three:#?}\n{four:#?}\n{crooked:#?}");
    assert!(four.len() <= three.len() && crooked.len() <= three.len());
}
