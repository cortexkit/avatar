//! The ground shadow never covers the robot: at the stage camera's lowest
//! and highest pitch and its nearest and farthest zoom, every pixel the
//! robot alone covers fully is the same with the shadow drawn.

use avatar_3d::model::camera::AZIMUTH;
use avatar_3d_stage::{Alpha, Background, Stage, StageView, WgpuRenderer, MAX_PITCH, MIN_PITCH};

use crate::{drawn, inline_stage, pixel, renderer, robot_spec, until_ready, TICK};

/// A stage over a transparent background showing one robot of the plaza's
/// seed alone, with or without ground shadows: a robot whose shadow, as wide
/// as its drawing's, is not all hidden under it from high above.
fn stage(shadows: bool) -> Option<Stage<WgpuRenderer>> {
    let renderer = renderer(Background::Transparent, Alpha::Premultiplied)?;
    let renderer = if shadows {
        renderer
    } else {
        renderer.without_shadows()
    };
    let stage = inline_stage(renderer, 240, 240);
    stage.set_creatures(&[robot_spec("a", 7)]);
    stage.set_view(StageView::Stage {
        key: "a".to_owned(),
    });
    Some(stage)
}

#[test]
#[ignore = "needs a GPU adapter"]
fn pixels_the_robot_covers_are_unchanged_by_its_shadow() {
    let (Some(alone), Some(shadowed)) = (stage(false), stage(true)) else {
        return;
    };
    let mut t = 10.0;
    until_ready(&alone, &["a"], &mut t, TICK);
    let mut t2 = 10.0;
    until_ready(&shadowed, &["a"], &mut t2, TICK);
    assert_eq!(t, t2, "both stages drew the robot after the same frames");

    for pitch in [MIN_PITCH, MAX_PITCH] {
        for zoom in [1.0, 4.0] {
            t += 0.5;
            let mut images = Vec::new();
            for stage in [&alone, &shadowed] {
                stage.orbit(AZIMUTH, pitch).unwrap();
                stage.zoom(zoom).unwrap();
                // The camera moves on the first frame after the commands;
                // the second is drawn from it, the same in both.
                drawn(stage.render_to_image(t));
                images.push(drawn(stage.render_to_image(t + TICK)));
            }
            t += TICK;
            let (alone, shadowed) = (&images[0], &images[1]);
            let (mut covered, mut shadow) = (0, 0);
            for y in 0..alone.height {
                for x in 0..alone.width {
                    let (a, s) = (pixel(alone, x, y), pixel(shadowed, x, y));
                    if a[3] == 255 {
                        covered += 1;
                        assert_eq!(
                            s, a,
                            "pixel {x},{y} the robot covers, at pitch {pitch} and zoom {zoom}"
                        );
                    } else if a != s {
                        shadow += 1;
                    }
                }
            }
            eprintln!("pitch {pitch}, zoom {zoom}: {covered} covered, {shadow} shadowed");
            assert!(
                covered > 100,
                "the robot shows at pitch {pitch} and zoom {zoom}"
            );
            // From the floor's own height the shadow is seen edge on.
            if pitch == MAX_PITCH {
                assert!(
                    shadow > 0,
                    "the shadow shows at pitch {pitch} and zoom {zoom}"
                );
            }
        }
    }
}
