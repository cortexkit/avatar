//! Images read back over a transparent background, in straight and in
//! premultiplied alpha, against the coverage and colour two opaque renders
//! of the same frame give, and the ground shadow laid over a page against
//! the opaque render on that page.

use avatar_3d_stage::{Alpha, Background, Image, StageView};
use avatar_3d_wgpu::colour::{linear_to_srgb, srgb_to_linear};
use avatar_small_robots::Rgb;

use crate::{drawn, inline_stage, pixel, renderer, robot_spec, until_ready, TICK};

const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
const WHITE: Rgb = Rgb {
    r: 255,
    g: 255,
    b: 255,
};

/// An sRGB level as linear light.
fn decode(level: u8) -> f64 {
    srgb_to_linear(f64::from(level) / 255.0)
}

/// Linear light as an sRGB level, unrounded.
fn encode(linear: f64) -> f64 {
    255.0 * linear_to_srgb(linear)
}

/// The same frame of one robot, read back four ways.
struct Frames {
    black: Image,
    white: Image,
    straight: Image,
    premultiplied: Image,
}

/// Renders the frame, with or without its ground shadow, at the same time
/// in four stages that differ only in background and alpha, or `None`
/// without an adapter.
fn frames(shadow: bool) -> Option<Frames> {
    let render = |background, alpha| -> Option<Image> {
        let renderer = renderer(background, alpha)?;
        let renderer = if shadow {
            renderer
        } else {
            renderer.without_shadows()
        };
        let stage = inline_stage(renderer, 192, 192);
        stage.set_creatures(&[robot_spec("a", 7)]);
        stage.set_view(StageView::Stage {
            key: "a".to_owned(),
        });
        let mut t = 10.0;
        until_ready(&stage, &["a"], &mut t, TICK);
        // A fixed time well after the robot appeared, the same in each.
        Some(drawn(stage.render_to_image(12.0)))
    };
    Some(Frames {
        black: render(Background::Opaque(BLACK), Alpha::Straight)?,
        white: render(Background::Opaque(WHITE), Alpha::Straight)?,
        straight: render(Background::Transparent, Alpha::Straight)?,
        premultiplied: render(Background::Transparent, Alpha::Premultiplied)?,
    })
}

/// The robot's own pixels blend in linear light, so two opaque frames give
/// their coverage. The shadow's don't: see the test below.
#[test]
#[ignore = "needs a GPU adapter"]
fn straight_and_premultiplied_images_match_the_coverage_and_colour_of_opaque_frames() {
    let Some(f) = frames(false) else {
        return;
    };
    let (w, h) = (f.black.width, f.black.height);
    for image in [&f.white, &f.straight, &f.premultiplied] {
        assert_eq!((image.width, image.height), (w, h));
    }
    for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        assert_eq!(pixel(&f.straight, x, y), [0; 4], "straight corner {x},{y}");
        assert_eq!(
            pixel(&f.premultiplied, x, y),
            [0; 4],
            "premultiplied corner {x},{y}"
        );
    }

    let (mut body, mut edges, mut checked) = (0, 0, 0);
    for y in 0..h {
        for x in 0..w {
            let (b, wh) = (pixel(&f.black, x, y), pixel(&f.white, x, y));
            let (s, p) = (pixel(&f.straight, x, y), pixel(&f.premultiplied, x, y));
            if b == wh {
                // The same over black and over white: fully covered.
                assert_eq!(s[3], 255, "straight alpha on the body at {x},{y}");
                assert_eq!(p[3], 255, "premultiplied alpha on the body at {x},{y}");
                body += 1;
                continue;
            }
            // Over black a pixel is c·a; over white c·a + 1 − a.
            let lb: Vec<f64> = (0..3).map(|i| decode(b[i])).collect();
            let lw: Vec<f64> = (0..3).map(|i| decode(wh[i])).collect();
            let a = 1.0 - (0..3).map(|i| lw[i] - lb[i]).sum::<f64>() / 3.0;
            if a > 0.0 {
                edges += 1;
            }
            if a < 0.1 {
                continue;
            }
            checked += 1;
            let alpha = 255.0 * a;
            let rgb_slack = (2.0 / a).ceil();
            assert!(
                (f64::from(s[3]) - alpha).abs() <= 2.0,
                "straight alpha {} for coverage {alpha:.1} at {x},{y}",
                s[3]
            );
            assert!(
                (f64::from(p[3]) - alpha).abs() <= 2.0,
                "premultiplied alpha {} for coverage {alpha:.1} at {x},{y}",
                p[3]
            );
            for i in 0..3 {
                let colour = encode(lb[i] / a);
                assert!(
                    (f64::from(s[i]) - colour).abs() <= rgb_slack,
                    "straight channel {i} {} for {colour:.1} at {x},{y}, coverage {a:.3}",
                    s[i]
                );
                assert!(
                    (f64::from(p[i]) - colour * a).abs() <= 2.0,
                    "premultiplied channel {i} {} for {:.1} at {x},{y}, coverage {a:.3}",
                    p[i],
                    colour * a
                );
            }
        }
    }
    eprintln!("alpha: {body} body pixels, {edges} edge pixels, {checked} checked");
    assert!(body > 1000, "the robot covers the frame's middle");
    assert!(checked > 100, "the silhouette has edges");
}

/// A 2D drawing mixes its shadow with the page in sRGB. A host that lays a
/// transparent frame over its page that way sees, wherever only the shadow
/// lies, what the frame drawn on that page itself shows.
#[test]
#[ignore = "needs a GPU adapter"]
fn the_shadow_over_a_page_is_the_shadow_drawn_on_it() {
    let (Some(f), Some(bare)) = (frames(true), frames(false)) else {
        return;
    };
    let mut shadowed = 0;
    for y in 0..f.black.height {
        for x in 0..f.black.width {
            let (s, p) = (pixel(&f.straight, x, y), pixel(&f.premultiplied, x, y));
            if s[3] == 0 || pixel(&bare.straight, x, y)[3] != 0 {
                continue;
            }
            shadowed += 1;
            let a = f64::from(s[3]) / 255.0;
            for (page, image) in [(0.0, &f.black), (255.0, &f.white)] {
                let on_it = pixel(image, x, y);
                for i in 0..3 {
                    let straight = f64::from(s[i]) * a + page * (1.0 - a);
                    let premultiplied = f64::from(p[i]) + page * (1.0 - a);
                    for over in [straight, premultiplied] {
                        assert!(
                            (over - f64::from(on_it[i])).abs() <= 2.0,
                            "channel {i} at {x},{y} on {page}: {over:.1} laid over it, {} drawn",
                            on_it[i]
                        );
                    }
                }
            }
        }
    }
    eprintln!("alpha: {shadowed} pixels of shadow alone");
    assert!(shadowed > 100, "the shadow shows beside the robot");
}
