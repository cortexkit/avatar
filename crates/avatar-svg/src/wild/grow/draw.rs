//! Draws a grown creature: the same layers as the earlier versions, in the
//! same order, from the shapes [`super::decode`] worked out.

use super::hide::Patch;
use super::{Grown, Pt};
use crate::wild::{
    append_mask, belly_and_blush_of, body_mask, creature_colors, face_fade_mask, face_features,
    ground_shadow_ellipse, hide_primitives, limb_fill, mood, palette, render, shape as wild,
    Creature, FaceInputs, FacePlacement, Generation, BLUSH_OPACITY, GROUND_SHADOW, OUTLINE_WIDTH,
};
use crate::{Mood, Primitive, Role, StrokeCap, StrokeJoin};

/// The thin line round the body and the limbs.
fn line(colors: &palette::Colors, join: StrokeJoin) -> crate::Stroke {
    render::stroke(&colors.outline, OUTLINE_WIDTH, StrokeCap::Butt, join)
}

/// The grown shapes of one creature on a canvas, and what it wears on its
/// skin there. The drawing and [`crate::wild::Layout`] both start from it.
pub(crate) struct Skin<'a> {
    c: &'a Creature,
    g: &'a Grown,
    /// The middle of the canvas.
    middle: Pt,
    pub(crate) outline: Vec<Pt>,
    /// The body as a mask for what is drawn on it.
    pub(crate) mask: Vec<Primitive>,
    pub(crate) placement: Option<FacePlacement>,
}

impl<'a> Skin<'a> {
    /// The creature `c`, whose grown shapes are `g`, the middle of its canvas
    /// at `middle`.
    pub(crate) fn new(c: &'a Creature, g: &'a Grown, middle: Pt) -> Self {
        let outline: Vec<Pt> = place(&g.outline, middle);
        Self {
            c,
            g,
            middle,
            mask: body_mask(render::polygon(&outline)),
            outline,
            placement: g.face.map(|f| FacePlacement {
                fx: f.placement.fx + middle.0,
                eye_y: f.placement.eye_y + middle.1,
                ..f.placement
            }),
        }
    }

    /// The hide pattern of blotches `patches`: its shapes and their colours.
    pub(crate) fn cells(&self, patches: &[Patch]) -> Vec<(Vec<Pt>, String)> {
        let (light, dark) = palette::mottle(self.c.recipe, self.c.hue);
        patches
            .iter()
            .map(|patch| {
                let fill = if patch.dark { &dark } else { &light };
                (place(&patch.outline, self.middle), fill.clone())
            })
            .collect()
    }

    /// The hide pattern as drawn, faded out round `face` when there is one.
    pub(crate) fn hide(&self, face: Option<FacePlacement>) -> Vec<Primitive> {
        let bbox = wild::bbox(&self.outline);
        let fade = face.map(|p| face_fade_mask(p, bbox));
        hide_primitives(&self.cells(&self.g.hide), &self.mask, fade.as_deref())
    }

    /// The belly patch's colour.
    pub(crate) fn belly_fill(&self) -> String {
        palette::belly_fill(self.c.recipe, self.c.hue, self.c.belly_variant)
    }

    /// The belly patch and the blush of a creature with a face.
    pub(crate) fn belly_and_blush(&self, colors: &palette::Colors) -> Vec<Primitive> {
        let belly = self.g.belly.as_deref();
        let belly = belly.map(|b| (place(b, self.middle), self.belly_fill()));
        let mut primitives = belly_and_blush_of(belly, None, colors, &self.mask);
        for spot in self.g.blush.iter().flatten() {
            let (x, y) = (spot.centre.0 + self.middle.0, spot.centre.1 + self.middle.1);
            let mut blush = render::filled(
                render::ellipse(x, y, spot.radii.0, spot.radii.1),
                &colors.blush,
                BLUSH_OPACITY,
                None,
                "wild-blush",
            );
            blush.transform = Some(render::transform(vec![render::rotate(spot.tilt, x, y)]));
            append_mask(std::slice::from_mut(&mut blush), &self.mask);
            primitives.push(blush);
        }
        primitives
    }
}

/// `pts`, given about the canvas's middle, on the canvas.
fn place(pts: &[Pt], middle: Pt) -> Vec<Pt> {
    pts.iter()
        .map(|p| (p.0 + middle.0, p.1 + middle.1))
        .collect()
}

/// Draws `c`, whose grown shapes are `g`, in mood `m`, the middle of its
/// canvas at (`cx`, `cy`).
pub(crate) fn draw(c: &Creature, g: &Grown, m: Mood, cx: f64, cy: f64) -> Vec<Primitive> {
    let generation = Generation::V6;
    let colors = creature_colors(c);
    let spec = mood::spec_at(m, generation);
    let skin = Skin::new(c, g, (cx, cy));
    let bbox = wild::bbox(&skin.outline);
    let (min_x, min_y, max_x, max_y) = bbox;
    let [sx, sy, rx, ry] = ground_shadow_ellipse((min_x + max_x) / 2.0, bbox);

    let mut shadow = render::filled(
        render::ellipse(sx, sy, rx, ry),
        GROUND_SHADOW,
        1.0,
        None,
        "wild-shadow",
    );
    shadow.role = Some(Role::GroundShadow);
    let mut primitives = vec![shadow];

    for limb in &g.limbs {
        primitives.push(render::filled(
            render::polygon(&place(&limb.outline, (cx, cy))),
            &limb_fill(c, &colors, limb.pair),
            1.0,
            Some(line(&colors, StrokeJoin::Round)),
            "wild-extremity",
        ));
    }
    primitives.push(render::filled(
        render::polygon(&skin.outline),
        &colors.body,
        1.0,
        Some(line(&colors, StrokeJoin::Round)),
        "wild-body",
    ));
    primitives.extend(skin.hide(skin.placement));

    let (Some(face), Some(placement)) = (&g.face, skin.placement) else {
        return primitives;
    };
    primitives.extend(skin.belly_and_blush(&colors));
    let inputs = FaceInputs {
        eyes: c.eyes,
        mouth: c.mouth,
        style: c.face_style,
        colors: &colors,
        placement,
        generation,
        body_mask: &skin.mask,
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
