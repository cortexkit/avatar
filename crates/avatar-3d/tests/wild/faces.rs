//! The face lies on surface turned toward the viewer, and only there.

use avatar_3d::model::{facing, BuildOptions, Facing, TEXTURE_PX};

use crate::support::{self, cases, floor_of, layout, model};

/// The cases with a face drawing whose ink lies less than [`INK`] on
/// surface turned toward the viewer, each with the least share it measured,
/// over its moods, openings and blink states, as its floor.
/// They await a visual check of these creatures on the Wild review sheets
/// (`review_sheets --wild` in `avatar-3d-wgpu`).
const INK_EXCEPTIONS: &[(&str, f64)] = &[
    ("corpus/wild-port-0009", 0.8393),
    ("corpus/wild-port-0002", 0.8820),
    ("probe/31", 0.8826),
    ("probe/32", 0.8752),
    ("probe/55", 0.8823),
    ("probe/59", 0.8750),
    ("probe/62", 0.8535),
];

/// The least share of a face drawing's ink on surface whose rest normal z
/// is at least [`TURNED`].
const INK: f64 = 0.9;

/// The least rest normal z of the surface under a drawn feature's centre:
/// the shader shows a face texture in full from there.
const TURNED: f64 = 0.42;

/// For every case with a face, every mood, talking opening and blink state,
/// by the face sampling rule: each drawn eye's centre, and the mouth's when
/// it is drawn, has rest normal z of at least [`TURNED`], and at least
/// [`INK`] of the ink pixels do, but for the listed exceptions, which may
/// not fall below their floors. Each case's least share prints.
#[test]
fn the_face_lies_on_surface_turned_to_the_viewer() {
    let mut failures = Vec::new();
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let Some(canvas) = layout.face_canvas() else {
            continue;
        };
        let model = model(&genome, BuildOptions::untextured());
        let mesh = &model.parts[0].mesh;
        let (eyes, mouth) = support::feature_centres(&layout);
        for p in eyes.iter().chain(mouth.iter()) {
            let nz = support::front_normal_z(mesh, *p);
            if !nz.is_some_and(|z| z >= TURNED) {
                failures.push(format!("{label}: the feature at {p:?} has normal z {nz:?}"));
            }
        }
        let grid = support::face_grid(mesh, canvas, TEXTURE_PX);
        let mask = support::face_raster(canvas, &layout.body_mask(), TEXTURE_PX);
        let mut least: (f64, String) = (1.0, String::new());
        for mood in support::moods() {
            for opening in 0..=layout.talking_steps() {
                for blinking in [false, true] {
                    let tree = layout
                        .face_layer(mood, opening, blinking)
                        .expect("an opening it has");
                    let pixels = support::face_raster(canvas, &tree, TEXTURE_PX);
                    let (ink, ok) = support::ink_on_surface(&pixels, &mask, &grid, TURNED);
                    let share = ok as f64 / ink.max(1) as f64;
                    if share < least.0 {
                        least = (
                            share,
                            format!("{mood:?} opening {opening} blinking {blinking}"),
                        );
                    }
                }
            }
        }
        println!("{label}\tleast ink share {:.4}\t{}", least.0, least.1);
        let floor = floor_of(INK_EXCEPTIONS, &label).unwrap_or(INK);
        if least.0 < floor {
            failures.push(format!(
                "{label}: {:.4} below {floor:.4} ({})",
                least.0, least.1
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Whether a triangle meets the closed box `[left, top, right, bottom]`:
/// the triangle clipped to the box keeps at least one point.
fn meets(t: [[f64; 2]; 3], b: [f64; 4]) -> bool {
    let mut poly: Vec<[f64; 2]> = t.to_vec();
    // Clip by each side: keep x ≥ left, x ≤ right, y ≥ top, y ≤ bottom.
    let sides: [(usize, f64, f64); 4] = [
        (0, b[0], 1.0),
        (0, b[2], -1.0),
        (1, b[1], 1.0),
        (1, b[3], -1.0),
    ];
    for (axis, at, sign) in sides {
        let inside = |p: &[f64; 2]| sign * (p[axis] - at) >= 0.0;
        let mut next = Vec::new();
        for k in 0..poly.len() {
            let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
            if inside(&p) {
                next.push(p);
            }
            if inside(&p) != inside(&q) {
                let s = (at - p[axis]) / (q[axis] - p[axis]);
                next.push([p[0] + s * (q[0] - p[0]), p[1] + s * (q[1] - p[1])]);
            }
        }
        poly = next;
        if poly.is_empty() {
            return false;
        }
    }
    true
}

/// Only body triangles facing the front whose projection meets the face
/// canvas are tagged textured front, and some are on every creature with a
/// face; no tube is tagged.
#[test]
fn only_triangles_over_the_face_canvas_are_textured_front() {
    for (label, genome) in cases() {
        let layout = layout(&genome);
        let model = model(&genome, BuildOptions::untextured());
        let mesh = &model.parts[0].mesh;
        let tagged = mesh.textured_front.iter().filter(|t| **t).count();
        let Some(canvas) = layout.face_canvas() else {
            assert_eq!(tagged, 0, "{label}");
            continue;
        };
        assert!(tagged > 0, "{label}");
        let b = canvas.bounds();
        for (t, corners) in mesh.triangles.iter().enumerate() {
            if mesh.textured_front[t] {
                assert_eq!(facing(mesh, t), Facing::Front, "{label} triangle {t}");
                let proj = corners.map(|i| mesh.projection[i as usize]);
                assert!(
                    meets(proj, [b.left, b.top, b.right, b.bottom]),
                    "{label} triangle {t}"
                );
            }
        }
        for part in &model.parts[1..] {
            assert!(
                part.mesh.textured_front.iter().all(|t| !t),
                "{label} {}",
                part.name
            );
        }
    }
}
