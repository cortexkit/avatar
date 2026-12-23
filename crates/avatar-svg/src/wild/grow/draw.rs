//! Draws a grown creature: the same layers as the earlier versions, in the
//! same order, from the shapes [`super::decode`] worked out.

use super::{Grown, Pt};
use crate::wild::{
    append_mask, belly_and_blush_of, body_mask, creature_colors, face_fade_mask, face_features,
    hide_primitives, limb_fill, mood, palette, render, shape as wild, Creature, FaceInputs,
    FacePlacement, Generation, BLUSH_OPACITY,
};
use crate::{Mood, Primitive, Role, StrokeCap, StrokeJoin};

/// The thin line round the body and the limbs.
fn line(colors: &palette::Colors, join: StrokeJoin) -> crate::Stroke {
    render::stroke(&colors.outline, 1.5, StrokeCap::Butt, join)
}

/// Draws `c`, whose grown shapes are `g`, in mood `m`, the middle of its
/// canvas at (`cx`, `cy`).
pub(crate) fn draw(c: &Creature, g: &Grown, m: Mood, cx: f64, cy: f64) -> Vec<Primitive> {
    let generation = Generation::V6;
    let colors = creature_colors(c);
    let spec = mood::spec_at(m, generation);
    let place = |pts: &[Pt]| -> Vec<Pt> { pts.iter().map(|p| (p.0 + cx, p.1 + cy)).collect() };
    let outline = place(&g.outline);
    let bbox = wild::bbox(&outline);
    let (min_x, min_y, max_x, max_y) = bbox;

    let mut shadow = render::filled(
        render::ellipse(
            (min_x + max_x) / 2.0,
            max_y + 4.0,
            (max_x - min_x) * 0.42,
            6.0,
        ),
        "rgba(40,30,50,0.14)",
        1.0,
        None,
        "wild-shadow",
    );
    shadow.role = Some(Role::GroundShadow);
    let mut primitives = vec![shadow];

    if !g.welded {
        for limb in &g.limbs {
            primitives.push(render::filled(
                render::polygon(&place(&limb.outline)),
                &limb_fill(c, &colors, limb.pair),
                1.0,
                Some(line(&colors, StrokeJoin::Round)),
                "wild-extremity",
            ));
        }
    }
    let body = render::polygon(&outline);
    primitives.push(render::filled(
        body.clone(),
        &colors.body,
        1.0,
        Some(line(&colors, StrokeJoin::Round)),
        "wild-body",
    ));

    let mask = body_mask(body);
    let placement = g.face.map(|f| FacePlacement {
        fx: f.placement.fx + cx,
        eye_y: f.placement.eye_y + cy,
        ..f.placement
    });
    let fade = placement.map(|p| face_fade_mask(p, bbox));
    let (light, dark) = palette::mottle(c.recipe, c.hue);
    let cells: Vec<(Vec<Pt>, String)> = g
        .hide
        .iter()
        .map(|patch| {
            let fill = if patch.dark { &dark } else { &light };
            (place(&patch.outline), fill.clone())
        })
        .collect();
    primitives.extend(hide_primitives(&cells, &mask, fade.as_deref()));

    let (Some(face), Some(p)) = (&g.face, placement) else {
        return primitives;
    };
    let belly = g.belly.as_ref().map(|b| {
        (
            place(b),
            palette::belly_fill(c.recipe, c.hue, c.belly_variant),
        )
    });
    primitives.extend(belly_and_blush_of(belly, None, &colors, &mask));
    for spot in g.blush.iter().flatten() {
        let (x, y) = (spot.centre.0 + cx, spot.centre.1 + cy);
        let mut blush = render::filled(
            render::ellipse(x, y, spot.radii.0, spot.radii.1),
            &colors.blush,
            BLUSH_OPACITY,
            None,
            "wild-blush",
        );
        blush.transform = Some(render::transform(vec![render::rotate(spot.tilt, x, y)]));
        append_mask(std::slice::from_mut(&mut blush), &mask);
        primitives.push(blush);
    }
    let inputs = FaceInputs {
        eyes: c.eyes,
        mouth: c.mouth,
        style: c.face_style,
        colors: &colors,
        placement: p,
        generation,
        body_mask: &mask,
        grown: Some(face),
    };
    primitives.extend(face_features(&inputs, m, 0, false));
    // The sleepy Zz and the working sweat bead float beside the crown, which
    // a lopsided creature carries to one side.
    let crown = g
        .lopsided
        .as_ref()
        .map_or(0.0, |l| l.bend((0.0, min_y - cy)).0);
    primitives.extend(mood::adjunct(
        spec.adjunct,
        cx + crown,
        min_y,
        (max_y - min_y) / 200.0,
        &colors.ink,
    ));
    primitives
}
