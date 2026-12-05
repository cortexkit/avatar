//! The face: where its textures are bound, which triangles may show them,
//! and that every opaque texel of every face texture shows once, on the
//! surface that carries it.
//!
//! The face texture holds the head's and the snout's ink in one drawing
//! (the face layer without the mounted eyes) and shows on the snout's (or
//! beak's) front and on the face piece's front except where the snout
//! covers it, as the toy's design gives it; and, as the 2D draws the face
//! over everything, on the front of what the face's ink may fall on past
//! them, such as a belly patch a talking mouth opens over, or a stacked
//! toy's body below its head. That keeps every texel of the
//! 2D's ink on the toy once, but not always on its owner's surface: the
//! 2D draws a muzzle's mouth past the muzzle (on corpus `wild-port-0007`,
//! 541 of the happy face's 3,883 snout-owned pixels at 400 px lie outside
//! it, and its talking mouths spill further), and some head ink (eyes,
//! brows, cheeks, a mouth under a pig's snout or a bill) crosses the
//! snout's outline (up to 1,201 pixels on corpus `wild-port-0043`). Those
//! texels show on the other surface, so the test asserts that every texel
//! shows exactly once, on one of the face's surfaces, from the front and
//! (but for an open mouth, which a muzzle or a chin may partly hide) from
//! the stage's three-quarter views, and never from behind, and reports how
//! many of each owner's texels land on the other's surface without
//! asserting it. A mounted eye's texels show only on its own ball or
//! bump, and never in the face texture.

use avatar_3d::knitted_toys::{self, SCALE};
use avatar_3d::model::{
    facing, talk_index, BuildOptions, Facing, Model, MoodSet, TextureBinding, TextureContent,
    TextureSurface, AZIMUTH, ELEVATION, FACE,
};
use avatar_knitted_toys::layout::{EyeMount, FaceOwner, Layout, PartKind, SnoutKind, Version};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_svg::wild::layout::FaceCanvas;
use avatar_svg::wild::{math, probe_genome};
use avatar_svg::Mood;

use crate::support::{cases, models, Solid};

/// The texture edge the faces are drawn at here.
const PX: u32 = 128;

/// The edge, in pixels, of the depth buffer a view is judged with.
const DEPTH_PX: usize = 900;

/// How far behind the nearest surface, in canvas units, a point still
/// counts as seen: the depth buffer's own error at a surface's edge.
const SEEN: f64 = 0.35;
/// The probe genomes the faces are checked on: the first with stalk eyes,
/// with eye bumps and with a muzzle, at version 1.
fn probes() -> [(u64, &'static str); 3] {
    let first = |keep: &dyn Fn(&Layout) -> bool| {
        (0..)
            .find(|s| keep(&Layout::from_genome(&probe_genome(*s), Version::V1)))
            .expect("some probe genome qualifies")
    };
    [
        (first(&|l| l.eye_mount() == EyeMount::Stalks), "stalk eyes"),
        (first(&|l| l.eye_mount() == EyeMount::Bumps), "eye bumps"),
        (
            first(&|l| {
                l.parts()
                    .iter()
                    .any(|p| p.kind == PartKind::Snout(SnoutKind::Muzzle))
            }),
            "a muzzle",
        ),
    ]
}

/// Only the face's surfaces and the mounted eyes' carriers have a face
/// slot, and only their front-facing triangles over their canvases are
/// tagged textured front.
#[test]
fn only_the_face_surfaces_show_a_face() {
    for (case, model) in cases().iter().zip(models()) {
        let ext = knitted_toys::extension(model);
        let face_square = ext.canvases.face.bounds();
        assert_eq!(ext.face_surfaces[0], ext.face, "{}", case.label);
        for (i, part) in model.parts.iter().enumerate() {
            let canvas = if ext.face_surfaces.contains(&i) {
                assert_eq!(part.face_slot, FACE, "{} {}", case.label, part.name);
                Some(face_square)
            } else if let Some(eye) = ext.eyes.iter().find(|e| e.part == i) {
                assert_eq!(part.face_slot, eye.slot, "{} {}", case.label, part.name);
                let slot = (eye.slot - 2) as usize;
                Some(ext.canvases.eyes[slot].1.bounds())
            } else {
                assert_eq!(part.face_slot, 0, "{} {}", case.label, part.name);
                None
            };
            let mesh = &part.mesh;
            for (t, tri) in mesh.triangles.iter().enumerate() {
                if !mesh.textured_front[t] {
                    continue;
                }
                let b = canvas.unwrap_or_else(|| panic!("{} {} tagged", case.label, part.name));
                assert_eq!(
                    facing(mesh, t),
                    Facing::Front,
                    "{} {}",
                    case.label,
                    part.name
                );
                let ps = tri.map(|v| mesh.projection[v as usize]);
                let lo = [0, 1].map(|k| ps.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
                let hi = [0, 1].map(|k| ps.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
                assert!(
                    lo[0] <= b.right && hi[0] >= b.left && lo[1] <= b.bottom && hi[1] >= b.top,
                    "{} {} triangle {t}",
                    case.label,
                    part.name
                );
            }
        }
        // The mounted eyes lie on their own carriers, the left (−x) eye in
        // slot 2.
        for eye in &ext.eyes {
            let kind = knitted_toys::extension(model)
                .parts
                .iter()
                .find(|p| p.part == eye.part)
                .map(|p| p.kind);
            assert!(
                matches!(kind, Some(PartKind::EyeBall | PartKind::EyeBump)),
                "{}",
                case.label
            );
            let want = if eye.owner == FaceOwner::Eye(avatar_knitted_toys::layout::Side::Left) {
                2
            } else {
                3
            };
            assert_eq!(eye.slot, want, "{}", case.label);
        }
    }
}

/// The textures come in binding order: each mood's face pair on the face
/// piece, then each mounted eye's pairs on its carrier; and the face
/// texture is the face layer without the mounted eyes.
#[test]
fn the_textures_are_bound_in_order() {
    for (case, model) in cases().iter().zip(models()).step_by(5) {
        let ext = knitted_toys::extension(model);
        let mut k = 0;
        for mood in avatar_small_robots::MOODS {
            for blinking in [false, true] {
                let t = &model.textures[k];
                assert_eq!(t.binding.content, TextureContent::Face { mood, blinking });
                assert_eq!(t.binding.part, ext.face);
                assert_eq!(t.binding.surface, TextureSurface::TexturedFront);
                k += 1;
            }
        }
        for (eye, e) in ext.eyes.iter().enumerate() {
            for mood in avatar_small_robots::MOODS {
                for blinking in [false, true] {
                    let t = &model.textures[k];
                    assert_eq!(
                        t.binding.content,
                        TextureContent::StalkEye {
                            eye,
                            mood,
                            blinking
                        },
                        "{}",
                        case.label
                    );
                    assert_eq!(t.binding.part, e.part);
                    k += 1;
                }
            }
        }
        assert_eq!(k, model.textures.len(), "{}", case.label);
        // The face texture leaves out exactly the mounted eyes, which the
        // layout draws first.
        let layout = case.layout();
        for mood in [Mood::Neutral, Mood::Sad] {
            let whole = layout.face_layer(mood, 256, 0, false).expect("a face");
            let mut eyes = Vec::new();
            for side in [
                avatar_knitted_toys::layout::Side::Right,
                avatar_knitted_toys::layout::Side::Left,
            ] {
                if let Some(t) = layout.owner_layer(FaceOwner::Eye(side), mood, 256, 0, false) {
                    eyes.extend(t.primitives);
                }
            }
            assert_eq!(whole.primitives[..eyes.len()], eyes[..], "{}", case.label);
        }
    }
}

/// A view: turned `azimuth` degrees about the vertical, then seen from
/// `elevation` degrees above, orthographically.
#[derive(Clone, Copy)]
struct View {
    azimuth: f64,
    elevation: f64,
}

impl View {
    /// Model point `p` in view space: x right, y up, z toward the viewer.
    fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let (sa, ca) = (
            math::sin(self.azimuth.to_radians()),
            math::cos(self.azimuth.to_radians()),
        );
        let (se, ce) = (
            math::sin(self.elevation.to_radians()),
            math::cos(self.elevation.to_radians()),
        );
        let x = ca * p[0] + sa * p[2];
        let z = -sa * p[0] + ca * p[2];
        [x, ce * p[1] - se * z, se * p[1] + ce * z]
    }
}

/// The depth buffer of `model` seen from `view`: the nearest z over each
/// pixel of the square holding the toy; with each part's solid, which hides
/// whatever lies inside it however near its surface.
struct Depth<'a> {
    z: Vec<f64>,
    lo: [f64; 2],
    step: f64,
    solids: Vec<Solid<'a>>,
}

impl<'a> Depth<'a> {
    fn of(model: &'a Model, view: View) -> Self {
        let points: Vec<Vec<[f64; 3]>> = model
            .parts
            .iter()
            .map(|p| p.mesh.positions.iter().map(|q| view.apply(*q)).collect())
            .collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in points.iter().flatten() {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let step = (hi[0] - lo[0]).max(hi[1] - lo[1]) / (DEPTH_PX as f64 - 2.0);
        let lo = [lo[0] - step, lo[1] - step];
        let mut z = vec![f64::NEG_INFINITY; DEPTH_PX * DEPTH_PX];
        for (part, ps) in model.parts.iter().zip(&points) {
            for t in &part.mesh.triangles {
                let [a, b, c] = t.map(|i| {
                    let p = ps[i as usize];
                    [(p[0] - lo[0]) / step, (p[1] - lo[1]) / step, p[2]]
                });
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                if area == 0.0 {
                    continue;
                }
                let x0 = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
                let x1 = (a[0].max(b[0]).max(c[0]).ceil() as usize).min(DEPTH_PX - 1);
                let y0 = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
                let y1 = (a[1].max(b[1]).max(c[1]).ceil() as usize).min(DEPTH_PX - 1);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let p = [x as f64 + 0.5, y as f64 + 0.5];
                        let wa =
                            ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
                        let wb =
                            ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
                        let wc = 1.0 - wa - wb;
                        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                            continue;
                        }
                        let i = y * DEPTH_PX + x;
                        z[i] = z[i].max(wa * a[2] + wb * b[2] + wc * c[2]);
                    }
                }
            }
        }
        let solids = model
            .parts
            .iter()
            .map(|p| Solid::of(&p.mesh, (0..p.mesh.triangles.len()).collect()))
            .collect();
        Self {
            z,
            lo,
            step,
            solids,
        }
    }

    /// The part nearest the viewer over view-space point `p`, if any.
    fn top(&self, model: &Model, view: View, p: [f64; 3]) -> Option<usize> {
        let mut best = (f64::NEG_INFINITY, None);
        for (index, part) in model.parts.iter().enumerate() {
            for t in &part.mesh.triangles {
                let [a, b, c] = t.map(|i| view.apply(part.mesh.positions[i as usize]));
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                if area == 0.0 {
                    continue;
                }
                let wa = ((b[0] - p[0]) * (c[1] - p[1]) - (b[1] - p[1]) * (c[0] - p[0])) / area;
                let wb = ((c[0] - p[0]) * (a[1] - p[1]) - (c[1] - p[1]) * (a[0] - p[0])) / area;
                let wc = 1.0 - wa - wb;
                if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                    continue;
                }
                let z = wa * a[2] + wb * b[2] + wc * c[2];
                if z > best.0 {
                    best = (z, Some(index));
                }
            }
        }
        best.1
    }

    /// Whether view-space point `p` is seen: nothing lies more than
    /// [`SEEN`] in front of it over the pixels round it.
    fn sees(&self, p: [f64; 3]) -> bool {
        let (x, y) = (
            (p[0] - self.lo[0]) / self.step,
            (p[1] - self.lo[1]) / self.step,
        );
        let (x, y) = (x.floor() as i64, y.floor() as i64);
        let mut nearest = f64::INFINITY;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (i, j) = (x + dx, y + dy);
                if i < 0 || j < 0 || i >= DEPTH_PX as i64 || j >= DEPTH_PX as i64 {
                    continue;
                }
                nearest = nearest.min(self.z[j as usize * DEPTH_PX + i as usize]);
            }
        }
        p[2] >= nearest - SEEN * SCALE
    }
}

/// Where canvas point `q` lies on part `part`'s textured-front triangles
/// at rest, in model space, with that triangle's normal, if any does.
fn on_part(model: &Model, part: usize, q: [f64; 2]) -> Option<([f64; 3], [f64; 3])> {
    let mesh = &model.parts[part].mesh;
    for (t, tri) in mesh.triangles.iter().enumerate() {
        if !mesh.textured_front[t] {
            continue;
        }
        let [a, b, c] = tri.map(|v| mesh.projection[v as usize]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area == 0.0 {
            continue;
        }
        let wa = ((b[0] - q[0]) * (c[1] - q[1]) - (b[1] - q[1]) * (c[0] - q[0])) / area;
        let wb = ((c[0] - q[0]) * (a[1] - q[1]) - (c[1] - q[1]) * (a[0] - q[0])) / area;
        let wc = 1.0 - wa - wb;
        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
            continue;
        }
        let [pa, pb, pc] = tri.map(|v| mesh.positions[v as usize]);
        let (u, w) = (
            [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]],
            [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]],
        );
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        return Some(([0, 1, 2].map(|k| wa * pa[k] + wb * pb[k] + wc * pc[k]), n));
    }
    None
}

/// The canvas point of each opaque texel (alpha at least one half) of a
/// `PX`-pixel texture over `binding`'s canvas.
fn opaque(pixels: &[u8], binding: &TextureBinding) -> Vec<[f64; 2]> {
    let e = f64::from(binding.extent);
    let mut out = Vec::new();
    for j in 0..PX as usize {
        for i in 0..PX as usize {
            if pixels[4 * (j * PX as usize + i) + 3] >= 128 {
                out.push([
                    binding.origin[0] + (i as f64 + 0.5) / f64::from(PX) * e,
                    binding.origin[1] + (j as f64 + 0.5) / f64::from(PX) * e,
                ]);
            }
        }
    }
    out
}

/// For each canvas point, on how many places of `parts` it shows in
/// `view`: the places it is seen at on a triangle facing the viewer, two of
/// them counted once when they lie within a pixel of the depth buffer of
/// one another on screen (where a sewn-on surface meets the one under it,
/// both carry the same texel at the same place).
fn shown(
    model: &Model,
    parts: &[usize],
    points: &[[f64; 2]],
    depth: &Depth,
    view: View,
) -> Vec<usize> {
    points
        .iter()
        .map(|&q| seen_on(model, parts, q, depth, view).len())
        .collect()
}

/// The parts of `parts` canvas point `q` is seen on in `view`, as
/// [`shown`] counts them.
fn seen_on(model: &Model, parts: &[usize], q: [f64; 2], depth: &Depth, view: View) -> Vec<usize> {
    let mut places: Vec<([f64; 3], usize)> = Vec::new();
    for &part in parts {
        if let Some((p, n)) = on_part(model, part, q) {
            let v = view.apply(p);
            // A point inside another part's solid (the face piece's surface
            // under a snout or a felt patch sewn into it) never shows, though
            // the depth buffer may not tell it from the surface just over it.
            let buried = depth
                .solids
                .iter()
                .enumerate()
                .any(|(k, solid)| k != part && solid.contains(p));
            if view.apply(n)[2] > 0.0
                && !buried
                && depth.sees(v)
                && !places.iter().any(|(w, _)| {
                    (w[0] - v[0]).abs() <= depth.step && (w[1] - v[1]).abs() <= depth.step
                })
            {
                places.push((v, part));
            }
        }
    }
    places.into_iter().map(|(_, part)| part).collect()
}

/// An owner's ink alone, on the face canvas.
fn owner_texels(
    layout: &Layout,
    owner: FaceOwner,
    canvas: FaceCanvas,
    binding: &TextureBinding,
) -> Vec<[f64; 2]> {
    let Some(tree) = layout.owner_layer(owner, Mood::Neutral, 256, 0, false) else {
        return Vec::new();
    };
    let image =
        rasterize_tree(&canvas.place(&tree), PX, &ImageOptions::default()).expect("rasterizes");
    opaque(&image.pixels, binding)
}

/// On the stalk-eye, eye-bump and muzzle probes, every opaque texel of the
/// neutral face, as drawn, blinking and talking fully open, shows exactly
/// once from the front and, as drawn and blinking, from the stage's
/// three-quarter view on either side, on one of the face's surfaces; every
/// mounted eye's on its own carrier; and none from behind.
///
/// Talking from a three-quarter view is held to less. On the muzzle probe,
/// a stacked toy, the fully open mouth spills below the muzzle and below
/// the head onto the body; seen from 12 degrees above and 11 to the side,
/// the head's chin and the muzzle, which stand out, hide part of it (on
/// that probe 162 and 167 of 3,777 texels), as they would on a solid toy.
/// So in those views a talking texel may be hidden by the face's own
/// surfaces, but never be carried by nothing, hidden by another part or
/// shown twice; the counts are printed. A point inside another part's
/// solid, such as the face piece's surface under the snout, counts as
/// hidden however near the surface over it.
#[test]
fn every_face_texel_shows_once() {
    let views = [
        (
            "front",
            View {
                azimuth: 0.0,
                elevation: 0.0,
            },
        ),
        (
            "three-quarter right",
            View {
                azimuth: AZIMUTH,
                elevation: ELEVATION,
            },
        ),
        (
            "three-quarter left",
            View {
                azimuth: -AZIMUTH,
                elevation: ELEVATION,
            },
        ),
    ];
    let mut failures = Vec::new();
    for (seed, what) in probes() {
        let genome = probe_genome(seed);
        let options = BuildOptions::default()
            .with_texture_px(PX)
            .with_moods(MoodSet::NONE.with(Mood::Neutral));
        let model = knitted_toys::build_with(&genome, Version::V1, options).expect("builds");
        let ext = knitted_toys::extension(&model);
        let layout = Layout::from_genome(&genome, Version::V1);
        let face_parts: Vec<usize> = ext.face_surfaces.clone();
        // The face textures: as drawn, blinking, and talking fully open.
        let mut faces: Vec<(String, TextureBinding, Vec<u8>, Vec<usize>)> = Vec::new();
        for t in &model.textures {
            let parts = match t.binding.content {
                TextureContent::Face {
                    mood: Mood::Neutral,
                    ..
                } => face_parts.clone(),
                TextureContent::StalkEye {
                    eye,
                    mood: Mood::Neutral,
                    ..
                } => vec![ext.eyes[eye].part],
                _ => continue,
            };
            let pixels = t.pixels.clone().expect("the neutral set is drawn");
            faces.push((format!("{:?}", t.binding.content), t.binding, pixels, parts));
        }
        let talking = knitted_toys::talking_faces(&genome, Version::V1, Mood::Neutral, PX, 256);
        let face_binding = model.textures[0].binding;
        let full = talk_index(2, false).expect("an open mouth");
        if let Some((_, pixels)) = talking.into_iter().find(|(i, _)| *i == full) {
            faces.push(("talking".into(), face_binding, pixels, face_parts.clone()));
        }
        for (name, view) in views {
            let depth = Depth::of(&model, view);
            for (texture, binding, pixels, parts) in &faces {
                let points = opaque(pixels, binding);
                let counts = shown(&model, parts, &points, &depth, view);
                let twice = counts.iter().filter(|&&c| c > 1).count();
                // Why each unseen texel is unseen: no surface carries it, or
                // a part covers it.
                let mut lost = 0;
                let mut hidden_by_face = 0;
                let mut hidden_by_other: std::collections::BTreeMap<String, usize> =
                    Default::default();
                for (q, c) in points.iter().zip(&counts) {
                    if *c > 0 {
                        continue;
                    }
                    let on = parts
                        .iter()
                        .find_map(|&p| on_part(&model, p, *q).map(|x| x.0));
                    match on.map(|p| depth.top(&model, view, view.apply(p))) {
                        None => lost += 1,
                        Some(Some(k)) if ext.face_surfaces.contains(&k) => hidden_by_face += 1,
                        Some(k) => {
                            let who = k.map_or("nothing", |k| model.parts[k].name.as_str());
                            *hidden_by_other.entry(who.to_owned()).or_default() += 1;
                        }
                    }
                }
                let never = lost + hidden_by_face + hidden_by_other.values().sum::<usize>();
                println!(
                    "probe {seed} ({what}) {name} {texture}: {} opaque texels, {never} unseen \
                     ({hidden_by_face} behind the face's own surfaces), {twice} twice",
                    points.len()
                );
                // Seen at an angle, an open mouth spilling past a muzzle or
                // below a stacked head's chin is partly hidden by them, as
                // on a solid toy.
                let oblique_talking = name != "front" && texture == "talking";
                let ok = if oblique_talking {
                    lost == 0 && hidden_by_other.is_empty() && twice == 0
                } else {
                    never == 0 && twice == 0
                };
                if !ok {
                    // Where the texels shown twice are, and on what.
                    let doubled: Vec<String> = points
                        .iter()
                        .zip(&counts)
                        .filter(|(_, c)| **c > 1)
                        .map(|(q, _)| {
                            let on: Vec<&str> = seen_on(&model, parts, *q, &depth, view)
                                .into_iter()
                                .map(|k| model.parts[k].name.as_str())
                                .collect();
                            format!("({:.1}, {:.1}) on {}", q[0], q[1], on.join(" and "))
                        })
                        .collect();
                    failures.push(format!(
                        "probe {seed} ({what}) {name} {texture}: of {} texels {lost} carried by \
                         nothing, {hidden_by_face} hidden by the face's surfaces, hidden by others \
                         {hidden_by_other:?}, {twice} twice {doubled:?}",
                        points.len()
                    ));
                }
            }
        }
        // From behind, no face texel shows at all: only front-facing
        // triangles carry the faces, so none prints through to the back.
        let back = View {
            azimuth: 180.0,
            elevation: ELEVATION,
        };
        let depth = Depth::of(&model, back);
        for (texture, binding, pixels, parts) in &faces {
            let points = opaque(pixels, binding);
            let seen = shown(&model, parts, &points, &depth, back)
                .iter()
                .filter(|&&c| c > 0)
                .count();
            if seen > 0 {
                failures.push(format!(
                    "probe {seed} ({what}) back {texture}: {seen} texels seen from behind"
                ));
            }
        }
        // Each owner's ink, on which surface it shows from the front.
        if let Some(snout) = ext.snout {
            let canvas = ext.canvases.face;
            for owner in [FaceOwner::Head, FaceOwner::Snout] {
                let points = owner_texels(&layout, owner, canvas, &face_binding);
                let mine = if owner == FaceOwner::Head {
                    ext.face
                } else {
                    snout
                };
                let other = if owner == FaceOwner::Head {
                    snout
                } else {
                    ext.face
                };
                let depth = Depth::of(&model, views[0].1);
                let on_other = shown(&model, &[other], &points, &depth, views[0].1)
                    .iter()
                    .filter(|&&c| c > 0)
                    .count();
                let on_mine = shown(&model, &[mine], &points, &depth, views[0].1)
                    .iter()
                    .filter(|&&c| c > 0)
                    .count();
                println!(
                    "probe {seed} ({what}): {owner:?}'s {} texels show {on_mine} on its own surface and {on_other} on the other",
                    points.len()
                );
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The face texture holds none of a mounted eye's ink: over every case
/// with mounted eyes, the face texture's drawing has no primitive of the
/// eyes' layers.
#[test]
fn no_mounted_eye_ink_is_in_the_face_texture() {
    let mut checked = 0;
    for (case, model) in cases().iter().zip(models()) {
        let ext = knitted_toys::extension(model);
        if ext.eyes.is_empty() {
            continue;
        }
        checked += 1;
        let layout = case.layout();
        let face_set = knitted_toys::face_set(&case.genome, case.version, Mood::Neutral, 64, 256);
        let face = &face_set
            .iter()
            .find(|(i, _)| *i == 0)
            .expect("the neutral face")
            .1;
        // Drawn again with the eyes' own canvases blanked out of the face
        // canvas, the face texture is the same: no eye ink in it lies
        // outside the head's and the snout's own drawings.
        let canvas = ext.canvases.face;
        let mut head_snout = layout
            .owner_layer(FaceOwner::Head, Mood::Neutral, 256, 0, false)
            .expect("a head");
        if let Some(s) = layout.owner_layer(FaceOwner::Snout, Mood::Neutral, 256, 0, false) {
            head_snout.primitives.extend(s.primitives);
        }
        let owners = rasterize_tree(&canvas.place(&head_snout), 64, &ImageOptions::default())
            .expect("rasterizes");
        let face_alpha: usize = face.chunks(4).filter(|p| p[3] > 0).count();
        let owner_alpha: usize = owners.pixels.chunks(4).filter(|p| p[3] > 0).count();
        assert_eq!(face_alpha, owner_alpha, "{}", case.label);
    }
    assert!(checked > 0);
}
