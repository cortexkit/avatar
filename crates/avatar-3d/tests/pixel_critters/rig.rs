//! Bones, parts, anchors and the face texture's layout.

use avatar_3d::model::{BuildOptions, Skin, TextureContent, TextureSurface, FACE, NO_FACE};
use avatar_3d::pixel_critters::{self, extension, HandKind, PixelPart, Version, VOXEL};
use avatar_pixel_critters::{PartKind, Side};
use avatar_small_robots::MOODS;
use avatar_svg::wild::probe_genome;
use avatar_svg::Mood;

use crate::support::{cases, each, lopsided, models, shapes, Case};

/// The bone a rigid part rides.
fn bone(skin: &Skin) -> usize {
    match skin {
        Skin::Rigid { bone } => *bone,
        other => panic!("a Pixel critter's parts are rigid, not {other:?}"),
    }
}

/// Over every case: `root`, `body` and `head` come first; every moving
/// part has a bone of its own named for its kind, its number on its side
/// and its side, legs included; eye mounts and the face ride `head`, or on
/// one lobe `body`, where `head` lies at `body`'s joint and binds nothing;
/// each anatomical part is one model part per pair of slots, named
/// `<part>#<k>`, on its bone; every part has the pixel finish.
#[test]
fn bones_and_parts_follow_the_anatomy() {
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        let ext = extension(model);
        let label = &case.label;
        let names: Vec<&str> = model.bones.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names[..3], ["root", "body", "head"], "{label}");
        assert_eq!(model.bones[1].parent, Some(0));
        assert_eq!(model.bones[2].parent, Some(1));
        let (body, head) = (1, 2);
        let face_bone = if ext.one_lobe { body } else { head };
        if ext.one_lobe {
            assert_eq!(model.bones[head].joint, model.bones[body].joint, "{label}");
            assert!(
                model.parts.iter().all(|p| bone(&p.skin) != head),
                "{label}: head binds nothing"
            );
        }
        let mut seen: Vec<(String, Side, usize)> = Vec::new();
        for (i, part) in ext.anatomy.iter().enumerate() {
            let grid_part = &shape.grid.parts()[i];
            assert_eq!(
                (part.kind, part.side),
                (grid_part.kind, grid_part.side),
                "{label}"
            );
            if part.moving {
                let kind = grid_part.name.trim_end_matches("-r").trim_end_matches("-l");
                let n = seen
                    .iter()
                    .filter(|(k, s, _)| k == kind && *s == part.side)
                    .count();
                seen.push((kind.to_owned(), part.side, i));
                let want = match part.side {
                    Side::Left => format!("{kind}.{n}.L"),
                    Side::Right => format!("{kind}.{n}.R"),
                    Side::Single => format!("{kind}.{n}"),
                };
                assert_eq!(model.bones[part.bone].name, want, "{label}");
            } else {
                assert!(
                    part.bone < 3 || ext.anatomy.iter().any(|p| p.moving && p.bone == part.bone),
                    "{label}"
                );
            }
            if matches!(
                part.kind,
                PartKind::Foot | PartKind::Leg | PartKind::ForeLeg | PartKind::HindLeg
            ) {
                assert!(
                    part.moving && part.bone > 2,
                    "{label}: legs have bones of their own"
                );
            }
            if part.kind == PartKind::EyeMount {
                assert_eq!(part.bone, face_bone, "{label}: eye mounts follow the head");
            }
            if part.kind == PartKind::Head {
                assert_eq!(part.bone, head, "{label}");
            }
            let mut pairs = Vec::new();
            for (k, &p) in part.parts.iter().enumerate() {
                let model_part = &model.parts[p];
                assert_eq!(
                    model_part.name,
                    format!("{}#{k}", grid_part.name),
                    "{label}"
                );
                assert_eq!(bone(&model_part.skin), part.bone, "{label}");
                assert_eq!(model_part.face_slot, NO_FACE, "{label}");
                assert!(
                    !pairs.contains(&model_part.material),
                    "{label}: one part per pair of slots"
                );
                pairs.push(model_part.material);
            }
        }
        for (p, part) in model.parts.iter().enumerate() {
            assert!(
                part.mesh.pixel_finish.is_some(),
                "{label}: {} has the pixel finish",
                part.name
            );
            assert!(
                model.materials[part.material].directions.is_some(),
                "{label}"
            );
            if Some(p) == ext.face {
                assert_eq!(part.name, "face", "{label}");
                assert_eq!(part.face_slot, FACE, "{label}");
                assert_eq!(bone(&part.skin), face_bone, "{label}");
                assert!(part.mesh.textured_front.iter().all(|t| *t), "{label}");
            } else {
                assert!(part.mesh.textured_front.iter().all(|t| !*t), "{label}");
            }
        }
        let counted: usize = ext.anatomy.iter().map(|a| a.parts.len()).sum();
        assert_eq!(
            counted + usize::from(ext.face.is_some()),
            model.parts.len(),
            "{label}"
        );
    }
}

/// A head on a torso turns about a joint over the middle of the lobe the
/// critter stands on, and at version 4, whose critters may carry their heads
/// to one side, about the middle of the head's own lowest row. The most
/// lopsided critters hold heads whose two middles differ.
#[test]
fn a_head_turns_about_the_middle_of_its_own_lowest_row() {
    let probes: Vec<Case> = [
        (Version::V3, false),
        (Version::V4, false),
        (Version::V4, true),
    ]
    .into_iter()
    .flat_map(|(version, crooked)| {
        (0..200).map(move |seed| {
            let genome = Box::new(probe_genome(seed));
            Case {
                label: format!("probe/{seed}/{version:?}/lopsided {crooked}"),
                genome: if crooked { lopsided(&genome) } else { genome },
                version,
            }
        })
    })
    .collect();
    let heads = each(&probes, |case| {
        let options = BuildOptions::untextured();
        let model = pixel_critters::build_with(&case.genome, case.version, options);
        let grid = pixel_critters::creature(&case.genome, case.version).grid();
        let head = grid.parts().iter().find(|p| p.kind == PartKind::Head);
        (model, head.map(|p| p.mask.clone()))
    });
    let mut aside = 0;
    for (case, (model, mask)) in probes.iter().zip(&heads) {
        let Some(mask) = mask else { continue };
        let row = (0..24)
            .rev()
            .find(|y| mask[y * 24..(y + 1) * 24].contains(&true))
            .expect("a head has cells");
        let xs: Vec<usize> = (0..24).filter(|x| mask[row * 24 + x]).collect();
        let middle = (xs[0] + xs[xs.len() - 1] + 1) as f64 / 2.0;
        let want = if case.version.grown() {
            VOXEL * (middle - extension(model).axis)
        } else {
            0.0
        };
        let joint = model.bones[model.bone("head").expect("a head bone")].joint;
        assert!((joint[0] - want).abs() < 1e-12, "{}: {joint:?}", case.label);
        aside += usize::from(want != 0.0);
    }
    println!("heads off their critters' axes: {aside}");
    assert!(aside > 0);
}

/// The hand on one side: an arm there, else a wing, else an ear, horn,
/// antler or antenna, a part with no mirror partner serving either side.
fn hand(anatomy: &[PixelPart], side: Side) -> Option<&PixelPart> {
    [HandKind::Arm, HandKind::Wing, HandKind::Top]
        .iter()
        .find_map(|kind| {
            anatomy
                .iter()
                .find(|p| p.hand == Some(*kind) && (p.side == side || p.side == Side::Single))
        })
}

/// The anchors are `ground`, `headTop`, `face` and the hands the priority
/// picks, on their parts' bones at their tips; with no hand on a side the
/// critter gestures with its body and has no hand anchor there.
#[test]
fn anchors_follow_the_hand_priority() {
    for (case, model) in cases().iter().zip(models()) {
        let ext = extension(model);
        let names: Vec<&str> = model.anchors.iter().map(|a| a.name).collect();
        assert_eq!(names[..3], ["ground", "headTop", "face"], "{}", case.label);
        for (side, name) in [(Side::Left, "hand.L"), (Side::Right, "hand.R")] {
            let anchor = model.anchor(name);
            match hand(&ext.anatomy, side) {
                Some(part) => {
                    let anchor = anchor.unwrap_or_else(|| panic!("{}: {name}", case.label));
                    assert_eq!(anchor.bone, Some(part.bone), "{}: {name}", case.label);
                    let joint = model.bones[part.bone].joint;
                    let at = [0, 1, 2].map(|k| joint[k] + anchor.offset[k]);
                    for k in 0..3 {
                        assert!(
                            (at[k] - part.tip[k]).abs() < 1e-12,
                            "{}: {name}",
                            case.label
                        );
                    }
                }
                None => assert!(anchor.is_none(), "{}: {name}", case.label),
            }
        }
    }
}

/// The face texture lies in the top-left of a 32-cell canvas, a whole
/// number of pixels per cell at every allowed edge: its bindings' origin
/// and extent are the same at every edge, the face's projection
/// coordinates lie on cell boundaries, and each cell's pixels are the
/// mood's face over the face-free colours. The face sets and talking faces
/// drawn from the genome alone are the model's.
#[test]
fn the_face_texture_lies_on_cell_boundaries() {
    let case = &cases()[0];
    let grid = pixel_critters::creature(&case.genome, case.version).grid();
    for px in [64, 128, 256, 512] {
        let model = pixel_critters::build_with(
            &case.genome,
            case.version,
            BuildOptions::default().with_texture_px(px),
        );
        let ext = extension(&model);
        let face = ext.face.expect("the corpus critter has a face");
        for q in &model.parts[face].mesh.projection {
            assert!(
                q.iter()
                    .all(|v| *v == v.round() && (0.0..=24.0).contains(v)),
                "{q:?}"
            );
        }
        assert_eq!(model.textures.len(), 2 * MOODS.len());
        let k = px as usize / 32;
        for (i, texture) in model.textures.iter().enumerate() {
            let b = texture.binding;
            assert_eq!(
                (b.part, b.origin, b.extent, b.surface),
                (face, [0.0, 0.0], 32, TextureSurface::TexturedFront)
            );
            let TextureContent::Face { mood, blinking } = b.content else {
                panic!("a face")
            };
            assert_eq!((mood, blinking), (MOODS[i / 2], i % 2 == 1));
            let pixels = texture.pixels.as_ref().expect("drawn");
            let colours =
                grid.composite(&grid.face_layer(mood, blinking, 0).expect("a face layer"));
            for (c, colour) in colours.iter().enumerate() {
                let (x, y) = (c % 24, c / 24);
                for (dy, dx) in [(0, 0), (k - 1, k - 1), (0, k - 1)] {
                    let at = 4 * ((y * k + dy) * px as usize + x * k + dx);
                    let want = colour.map_or([0; 4], |r| [r.r, r.g, r.b, 255]);
                    assert_eq!(pixels[at..at + 4], want, "{mood:?} cell ({x}, {y})");
                }
            }
        }
        for mood in [Mood::Neutral, Mood::Happy] {
            for (index, pixels) in pixel_critters::face_set(&case.genome, case.version, mood, px) {
                assert_eq!(model.textures[index].pixels.as_ref(), Some(&pixels));
            }
            let talking = pixel_critters::talking_faces(&case.genome, case.version, mood, px);
            assert_eq!(talking.len(), 4);
            let drawn = model.textures.iter().find(|t| {
                t.binding.content
                    == TextureContent::Face {
                        mood,
                        blinking: false,
                    }
            });
            for (_, pixels) in talking.iter().filter(|(i, _)| i % 2 == 0) {
                assert_ne!(
                    Some(pixels),
                    drawn.and_then(|t| t.pixels.as_ref()),
                    "a talking face differs from the drawn one"
                );
            }
        }
    }
}
