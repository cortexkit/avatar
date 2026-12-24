//! The face, front-marks and skin textures: where they are bound and which
//! triangles may show them; and the body's front under the face is flat
//! enough to carry it, a taproot's and a pod's included.

use avatar_3d::model::{facing, BuildOptions, Facing, TextureContent, TextureSurface, FACE};
use avatar_3d::sprouts::{self, SCALE};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::MOODS;
use avatar_sprouts::layout::Version;
use avatar_svg::wild::probe_genome;

use crate::support::{cases, corpus_cases, models};

/// A probe genome with a taproot body and a face, and one with a pod body.
pub const TAPROOT_SEED: u64 = 3;
pub const POD_SEED: u64 = 12;

/// Only body triangles facing the front and overlapping the face canvas
/// are tagged textured front; no other part has any, nor a face slot.
#[test]
fn only_the_body_front_under_the_face_shows_it() {
    let mut faces = 0;
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let body = &model.parts[0];
        match sprouts::face_canvas(&layout) {
            Some(canvas) => {
                faces += 1;
                assert_eq!(body.face_slot, FACE, "{}", case.label);
                let b = canvas.bounds();
                for (t, tri) in body.mesh.triangles.iter().enumerate() {
                    if !body.mesh.textured_front[t] {
                        continue;
                    }
                    assert_eq!(facing(&body.mesh, t), Facing::Front, "{}", case.label);
                    let inside = tri.iter().any(|&v| {
                        let [x, y] = body.mesh.projection[v as usize];
                        x >= b.left - 1e-9
                            && x <= b.right + 1e-9
                            && y >= b.top - 1e-9
                            && y <= b.bottom + 1e-9
                    });
                    let crossing = {
                        let ps = tri.map(|v| body.mesh.projection[v as usize]);
                        let lo = [
                            ps.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
                            ps.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
                        ];
                        let hi = [
                            ps.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
                            ps.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
                        ];
                        lo[0] <= b.right && hi[0] >= b.left && lo[1] <= b.bottom && hi[1] >= b.top
                    };
                    assert!(inside || crossing, "{} triangle {t}", case.label);
                }
            }
            None => assert!(body.mesh.textured_front.iter().all(|t| !t)),
        }
        for part in &model.parts[1..] {
            assert_eq!(part.face_slot, 0, "{} {}", case.label, part.name);
            assert!(part.mesh.textured_front.iter().all(|t| !t));
        }
    }
    assert!(faces > 0);
}

/// The textures come in binding order: each mood's face pair, then each
/// mood's front surface (the skin's marks and the front-only marks) facing
/// front, then the skin's pattern facing back, which a grown berry goes
/// without; and no back-facing body triangle ever shows a mood's front
/// surface, while the skin's pattern covers the back.
#[test]
fn front_marks_never_reach_the_back() {
    let options = BuildOptions::default().with_texture_px(64);
    let mut backs = 0;
    for (case, _) in corpus_cases() {
        let model = sprouts::build_with(&case.genome, case.version, options).expect("builds");
        let layout = case.layout();
        let mut k = 0;
        if sprouts::face_canvas(&layout).is_some() {
            for mood in MOODS {
                for blinking in [false, true] {
                    assert_eq!(
                        model.textures[k].binding.content,
                        TextureContent::Face { mood, blinking }
                    );
                    k += 1;
                }
            }
        }
        let painted = !layout.skin_marks().primitives.is_empty()
            || MOODS
                .iter()
                .any(|&m| !layout.front_marks(m).primitives.is_empty());
        if painted {
            for mood in MOODS {
                let t = &model.textures[k];
                assert_eq!(t.binding.content, TextureContent::Surface { mood });
                assert_eq!(t.binding.surface, TextureSurface::FacingFront);
                assert_eq!(t.binding.part, 0);
                k += 1;
            }
        }
        // A grown berry has solid drupelets on its back in place of the ones
        // the drawing paints.
        let solid = case.version == Version::V4 && layout.body().kind == "berry";
        if !solid && !layout.skin_pattern().primitives.is_empty() {
            let t = &model.textures[k];
            assert_eq!(
                t.binding.surface,
                TextureSurface::FacingBack,
                "{}",
                case.label
            );
            assert_eq!(t.binding.content, TextureContent::Marks);
            backs += 1;
            k += 1;
        }
        assert_eq!(k, model.textures.len(), "{}", case.label);
        let body = &model.parts[0].mesh;
        for t in 0..body.triangles.len() {
            if facing(body, t) != Facing::Back {
                continue;
            }
            for mood in MOODS {
                if let Some(i) = model.shaded_layer_in(0, t, mood) {
                    assert_eq!(
                        model.textures[i].binding.surface,
                        TextureSurface::FacingBack,
                        "{}: back triangle {t} shows texture {i}",
                        case.label
                    );
                }
            }
        }
    }
    println!("corpus bodies with skin marks on the back: {backs}");
}

/// The least share of its normal along +z a body triangle under the
/// face's ink keeps: none is turned more than about 66 degrees from the
/// viewer, where the band's flattening eases the body's depth toward its
/// rim.
const FLAT: f64 = 0.4;

/// The edge, in pixels, the face's ink is rastered at to find it.
const INK_PX: usize = 480;

/// A taproot's and a pod's front under the face is flat: every body
/// triangle facing the front whose middle lies on the face's ink faces the
/// viewer within about 66 degrees, and the curl at its tip is a tube joined to
/// the body.
#[test]
fn a_taproots_and_a_pods_face_band_is_flat() {
    for (seed, kind) in [(TAPROOT_SEED, "taproot"), (POD_SEED, "pod")] {
        let genome = probe_genome(seed);
        let model =
            sprouts::build_with(&genome, Version::V1, BuildOptions::untextured()).expect("builds");
        let ext = sprouts::extension(&model);
        assert_eq!(ext.kind, kind, "seed {seed}");
        let layout = avatar_sprouts::layout::Layout::from_genome(&genome, Version::V1);
        let ink = layout
            .face_layer(avatar_svg::Mood::Neutral, 0, false)
            .expect("a face");
        let image = rasterize_tree(&ink, INK_PX as u32, &ImageOptions::default())
            .expect("the face rasterizes");
        let on_ink = |p: [f64; 2]| {
            let k = INK_PX as f64 / 240.0;
            let (x, y) = ((p[0] * k).floor(), (p[1] * k).floor());
            if x < 0.0 || y < 0.0 || x >= INK_PX as f64 || y >= INK_PX as f64 {
                return false;
            }
            image.pixels[4 * (y as usize * INK_PX + x as usize) + 3] > 0
        };
        assert!(
            ext.curls.iter().all(Option::is_some),
            "seed {seed}: every curl built"
        );
        assert!(!ext.curls.is_empty(), "seed {seed}: a {kind} has a curl");
        let body = &model.parts[0].mesh;
        let mut under = 0;
        let mut least = 1.0_f64;
        for tri in &body.triangles {
            let ps = tri.map(|v| body.positions[v as usize]);
            let mid = [
                (ps[0][0] + ps[1][0] + ps[2][0]) / 3.0,
                (ps[0][1] + ps[1][1] + ps[2][1]) / 3.0,
            ];
            let canvas = [mid[0] / SCALE + ext.axis, ext.ground - mid[1] / SCALE];
            if !on_ink(canvas) {
                continue;
            }
            let (u, v) = (
                [
                    ps[1][0] - ps[0][0],
                    ps[1][1] - ps[0][1],
                    ps[1][2] - ps[0][2],
                ],
                [
                    ps[2][0] - ps[0][0],
                    ps[2][1] - ps[0][1],
                    ps[2][2] - ps[0][2],
                ],
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if n[2] < 0.0 {
                continue;
            }
            under += 1;
            least = least.min(n[2] / l);
            assert!(
                n[2] / l >= FLAT,
                "seed {seed} ({kind}): a triangle under the face is turned away: {}",
                n[2] / l
            );
        }
        assert!(under > 0, "seed {seed}");
        println!("seed {seed} ({kind}): {under} triangles under the face ink, least share along +z {least:.4}");
    }
}
