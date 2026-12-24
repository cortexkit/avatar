//! The pinned rest models, and geometry that no texture changes.

use avatar_3d::model::{mesh_bytes, BuildOptions};
use avatar_3d::wild::{self, Depth};

use crate::drawn;
use crate::meshes::corpus;
use crate::models::{committed_file, committed_models, drawn_models, model_lines, DRAWN_PINS};
use crate::support::{cases, layout, model};

#[test]
fn the_rest_models_match_the_pins() {
    assert_eq!(model_lines(), committed_models());
}

/// Every pinned model has the border, the inks and the ground shadow
/// committed, and the shadow its 2D tree draws.
#[test]
fn the_borders_and_shadows_match_the_pins_and_the_drawings() {
    let models = drawn_models();
    let built = || models.iter().map(|(label, m)| (label.as_str(), m));
    assert_eq!(drawn::lines(built()), committed_file(DRAWN_PINS));
    for (label, model) in built() {
        drawn::assert_shadow_is_the_trees(label, model);
    }
}

/// The mesh bytes are the same with textures off and drawn at two edges.
#[test]
fn geometry_is_texture_free() {
    for (id, genome) in corpus() {
        let off = mesh_bytes(&model(&genome, BuildOptions::untextured())).expect("finite");
        for px in [64, 256] {
            let drawn = model(&genome, BuildOptions::default().with_texture_px(px));
            assert_eq!(mesh_bytes(&drawn).expect("finite"), off, "{id} at {px} px");
        }
    }
}

/// The depth scale is exactly 1 over the trunk away from the face box, so
/// only welded limbs and the face's rim are flattened.
#[test]
fn the_depth_scale_leaves_the_trunk_alone() {
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let shape = wild::shape(&layout, &Depth::new(&genome)).expect("it builds");
        let trunk =
            avatar_3d::mesh::Region::new(&[layout.trunk().iter().map(|&(x, y)| [x, y]).collect()])
                .expect("a ring");
        let near_face = |p: [f64; 2]| {
            layout.face_box().is_some_and(|b| {
                let m = wild::scale::FACE_MARGIN + 4.0 * wild::scale::STEP;
                p[0] > b.left - m && p[0] < b.right + m && p[1] > b.top - m && p[1] < b.bottom + m
            })
        };
        for j in 0..120 {
            for i in 0..120 {
                let p = [f64::from(i) * 2.0 + 0.5, f64::from(j) * 2.0 + 0.5];
                // Four grid steps inside the trunk and away from the face
                // box: past the reach of the scale's smoothing, which
                // spans two steps either way along each axis.
                if trunk.contains(p)
                    && trunk.distance_to_outline(p) > 4.0 * wild::scale::STEP
                    && !near_face(p)
                {
                    assert_eq!(shape.scale_at(p), 1.0, "{label} at {p:?}");
                }
            }
        }
    }
}
