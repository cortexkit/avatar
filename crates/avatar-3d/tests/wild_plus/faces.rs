//! The face, stalk-eye, front-surface and hide textures: where they are
//! bound, what they show and which triangles may show them.

use avatar_3d::model::{BuildOptions, TextureContent, TextureSurface, FACE, TALK_OPENINGS};
use avatar_3d::wild_plus::{self, Depth};
use avatar_raster::{rasterize_tree, ImageOptions};
use avatar_small_robots::MOODS;
use avatar_svg::Mood;

use crate::support::{case, cases, models};

/// Every textured-front triangle of a body lies, all three corners of its
/// projection, inside the flattening band; only the body, in slot FACE,
/// and the balls the stalk eyes lie on, in slots 2 (left) and 3 (right),
/// have textured-front triangles.
#[test]
fn textured_front_triangles_lie_in_the_flattening_band() {
    let mut faces = 0;
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let shape =
            wild_plus::shape(&layout, &Depth::new(&case.genome)).expect("every case builds");
        let body = &model.parts[0];
        match shape.body.band {
            Some(band) => {
                faces += 1;
                assert_eq!(body.face_slot, FACE, "{}", case.label);
                let mesh = &body.mesh;
                let tagged = mesh.textured_front.iter().filter(|t| **t).count();
                assert!(tagged > 0, "{}", case.label);
                for (t, tri) in mesh.triangles.iter().enumerate() {
                    if !mesh.textured_front[t] {
                        continue;
                    }
                    for &v in tri {
                        let [x, y] = mesh.projection[v as usize];
                        assert!(
                            (band.left..=band.right).contains(&x)
                                && (band.top..=band.bottom).contains(&y),
                            "{}: triangle {t} reaches ({x}, {y}) outside {band:?}",
                            case.label
                        );
                    }
                }
            }
            None => assert!(body.mesh.textured_front.iter().all(|t| !t)),
        }
        let axis = wild_plus::extension(model).axis;
        for part in &model.parts[1..] {
            let tagged = part.mesh.textured_front.iter().any(|t| *t);
            if part.face_slot == 0 {
                assert!(!tagged, "{} {}", case.label, part.name);
                continue;
            }
            assert!(part.name.ends_with(".eye"), "{} {}", case.label, part.name);
            assert!(tagged, "{} {}", case.label, part.name);
            let x = part.mesh.projection.iter().map(|p| p[0]).sum::<f64>()
                / part.mesh.projection.len() as f64;
            assert_eq!(
                part.face_slot,
                if x < axis { 2 } else { 3 },
                "{}",
                case.label
            );
        }
    }
    assert!(faces > 0);
}

/// The textures come in binding order: every mood's face pair on the body,
/// then each stalk eye's pairs, left eye first, on its ball, then every
/// mood's front surface, bound facing front, then the hide pattern, bound
/// facing back.
#[test]
fn the_textures_come_in_binding_order() {
    for (case, model) in cases().iter().zip(models()) {
        let layout = case.layout();
        let mut want = Vec::new();
        if let Some(canvas) = layout.face_canvas() {
            for mood in MOODS {
                for blinking in [false, true] {
                    want.push((
                        Some(0),
                        TextureContent::Face { mood, blinking },
                        TextureSurface::TexturedFront,
                        Some((
                            [f64::from(canvas.origin.0), f64::from(canvas.origin.1)],
                            canvas.extent,
                        )),
                    ));
                }
            }
        }
        let eyes: Vec<usize> = (0..model.parts.len())
            .filter(|&i| model.parts[i].face_slot >= 2)
            .collect();
        let mut by_slot = eyes.clone();
        by_slot.sort_by_key(|&i| model.parts[i].face_slot);
        for (eye, &part) in by_slot.iter().enumerate() {
            for mood in MOODS {
                for blinking in [false, true] {
                    want.push((
                        Some(part),
                        TextureContent::StalkEye {
                            eye,
                            mood,
                            blinking,
                        },
                        TextureSurface::TexturedFront,
                        None,
                    ));
                }
            }
        }
        let surfaces = model
            .textures
            .iter()
            .any(|t| matches!(t.binding.content, TextureContent::Surface { .. }));
        if surfaces {
            for mood in MOODS {
                want.push((
                    Some(0),
                    TextureContent::Surface { mood },
                    TextureSurface::FacingFront,
                    Some(([0.0, 0.0], 240)),
                ));
            }
        }
        if !layout.hide_pattern().primitives.is_empty() {
            want.push((
                Some(0),
                TextureContent::Marks,
                TextureSurface::FacingBack,
                Some(([0.0, 0.0], 240)),
            ));
        }
        assert_eq!(model.textures.len(), want.len(), "{}", case.label);
        for (t, (part, content, surface, canvas)) in model.textures.iter().zip(want) {
            let b = t.binding;
            assert_eq!(Some(b.part), part, "{}", case.label);
            assert_eq!((b.content, b.surface), (content, surface), "{}", case.label);
            if let Some((origin, extent)) = canvas {
                assert_eq!((b.origin, b.extent), (origin, extent), "{}", case.label);
            }
        }
    }
}

/// A mood's face set, drawn from the genome alone, is every texture of
/// that mood (face pair, stalk-eye pairs and front surface) with the
/// pixels the built model draws, and each is the 2D drawing of its layer.
/// Each mood's front surface is the shaded layer of the body's front in
/// that mood's face set, and the hide pattern is the back's.
#[test]
fn a_moods_face_set_is_its_face_its_stalk_eyes_and_its_surface() {
    let px = 64;
    for label in ["corpus/wild-port-0022/V1", "corpus/wild-port-0005/V1"] {
        let (case, _) = case(label);
        let model = wild_plus::build_with(
            &case.genome,
            case.version,
            BuildOptions::default().with_texture_px(px),
        )
        .expect("the corpus builds");
        let layout = case.layout();
        let raster = |tree: &avatar_svg::RenderTree| {
            rasterize_tree(tree, px, &ImageOptions::default())
                .expect("a layer rasterizes")
                .pixels
        };
        for mood in MOODS {
            let set = wild_plus::face_set(&case.genome, case.version, mood, px).expect("builds");
            let want: Vec<usize> = (0..model.textures.len())
                .filter(|&i| model.textures[i].binding.content.mood() == Some(mood))
                .collect();
            assert_eq!(
                set.iter().map(|s| s.0).collect::<Vec<_>>(),
                want,
                "{label} {mood:?}"
            );
            for (index, pixels) in &set {
                let t = &model.textures[*index];
                assert_eq!(t.pixels.as_ref(), Some(pixels), "{label} {index}");
                let drawn = match t.binding.content {
                    TextureContent::Face { mood, blinking } => {
                        let canvas = layout.face_canvas().expect("a face");
                        raster(&canvas.place(&layout.face_layer(mood, 0, blinking).expect("drawn")))
                    }
                    TextureContent::Surface { mood } => raster(&layout.front_surface(mood)),
                    TextureContent::StalkEye { .. } => continue,
                    other => panic!("{other:?} is in no face set"),
                };
                assert_eq!(&drawn, pixels, "{label} {index}");
            }
            // A body triangle facing the front shows this mood's surface.
            let body = &model.parts[0].mesh;
            let front = (0..body.triangles.len())
                .find(|&t| avatar_3d::model::facing(body, t) == avatar_3d::model::Facing::Front)
                .expect("a body faces the front");
            let shown = model
                .shaded_layer_in(0, front, mood)
                .expect("a front layer");
            assert_eq!(
                model.textures[shown].binding.content,
                TextureContent::Surface { mood },
                "{label}"
            );
            if mood == Mood::Neutral {
                assert_eq!(model.shaded_layer(0, front), Some(shown));
            }
            let back = (0..body.triangles.len())
                .find(|&t| avatar_3d::model::facing(body, t) == avatar_3d::model::Facing::Back)
                .expect("a body faces the back");
            if let Some(hide) = model.shaded_layer_in(0, back, mood) {
                assert_eq!(
                    model.textures[hide].binding.surface,
                    TextureSurface::FacingBack
                );
                assert_eq!(model.textures[hide].binding.content, TextureContent::Marks);
            }
        }
    }
}

/// Each stalk eye's texture is its 2D drawing placed on its canvas, on the
/// ball at its stalk's tip, which shows slot 2 for the left eye and 3 for
/// the right; talking faces exist for the body's face only.
#[test]
fn the_stalk_eyes_show_their_own_drawings() {
    let px = 64;
    let (case, _) = case("corpus/wild-port-0022/V1");
    let model = wild_plus::build_with(
        &case.genome,
        case.version,
        BuildOptions::default().with_texture_px(px),
    )
    .expect("the corpus builds");
    let layout = case.layout();
    assert_eq!(layout.stalk_eyes().len(), 2);
    let mut seen = [false; 2];
    for t in &model.textures {
        let TextureContent::StalkEye {
            eye,
            mood,
            blinking,
        } = t.binding.content
        else {
            continue;
        };
        seen[eye] = true;
        let part = &model.parts[t.binding.part];
        assert_eq!(part.face_slot, 2 + eye as u32);
        // The eye's own canvas, round the eye the layout gives on that side.
        let stalk = layout
            .stalk_eyes()
            .iter()
            .enumerate()
            .min_by(|a, b| {
                let key = |e: &avatar_wild_plus::layout::StalkEye| {
                    if eye == 0 {
                        e.centre.0
                    } else {
                        -e.centre.0
                    }
                };
                key(a.1).total_cmp(&key(b.1))
            })
            .map(|(i, e)| (i, *e))
            .expect("two eyes");
        let canvas = wild_plus::eye_canvas(stalk.1.centre, stalk.1.radius);
        assert_eq!(
            (t.binding.origin, t.binding.extent),
            (
                [f64::from(canvas.origin.0), f64::from(canvas.origin.1)],
                canvas.extent
            )
        );
        let drawn = rasterize_tree(
            &canvas.place(
                &layout
                    .stalk_eye_layer(stalk.0, mood, blinking)
                    .expect("an eye"),
            ),
            px,
            &ImageOptions::default(),
        )
        .expect("rasterizes")
        .pixels;
        assert_eq!(t.pixels.as_ref(), Some(&drawn));
    }
    assert_eq!(seen, [true, true]);
    let talking =
        wild_plus::talking_faces(&case.genome, case.version, Mood::Happy, px).expect("builds");
    assert_eq!(talking.len(), 2 * (TALK_OPENINGS.len() - 1));
    let indices: Vec<usize> = talking.iter().map(|t| t.0).collect();
    assert_eq!(indices, [0, 1, 2, 3]);
}
