//! The layout of a creature version 6 grew: the even creature it grew first,
//! and how the drawing bends it.

use super::{
    winding, Belly, Blush, Colours, Fill, HideCell, Layout, Limb, Prong, Side, Topology, AXIS_X,
    CENTRE_Y, WELDED_DRAWN_POINTS,
};
use crate::wild::grow::draw::Skin;
use crate::wild::grow::limbs::Spine;
use crate::wild::grow::lopsided::Lopsided;
use crate::wild::grow::Grown;
use crate::wild::{
    creature_colors, limb_fill, palette, shape as wild, Creature, FacePlacement, Generation,
    BLUSH_OPACITY,
};

type Pt = (f64, f64);

/// How the drawing bends an even creature: one smooth map of the whole
/// canvas ([`crate::wild::grow::lopsided`]). The ground stays where it is.
#[derive(Clone, Debug)]
pub struct Bend {
    form: Lopsided,
}

impl Bend {
    /// Where the drawing has the point `p` of the even creature.
    pub fn at(&self, p: Pt) -> Pt {
        let q = self.form.bend((p.0 - AXIS_X, p.1 - CENTRE_Y));
        (q.0 + AXIS_X, q.1 + CENTRE_Y)
    }

    /// How much smaller the bent creature is drawn as a whole, so that it
    /// stays on the canvas: 1 for most. [`Self::at`] has it in it already;
    /// whoever adds depth scales the depth by it.
    pub fn scale(&self) -> f64 {
        self.form.scale
    }
}

/// A point given about the canvas's middle, on the canvas.
fn on_canvas(p: Pt) -> Pt {
    (p.0 + AXIS_X, p.1 + CENTRE_Y)
}

fn all_on_canvas(pts: &[Pt]) -> Vec<Pt> {
    pts.iter().copied().map(on_canvas).collect()
}

/// The layout of the creature `c`, whose shapes are `g`.
pub(super) fn layout(c: &Creature, g: &Grown, with_face: bool) -> Layout {
    let colors = creature_colors(c);
    let skin = Skin::new(c, g, (AXIS_X, CENTRE_Y));
    let placement = skin.placement.filter(|_| with_face);
    let outline = all_on_canvas(&g.even.outline);

    let mut front_marks = skin.hide(placement);
    if placement.is_some() {
        front_marks.extend(skin.belly_and_blush(&colors));
    }
    let belly = g.even.belly.as_ref().filter(|_| with_face);
    let blush = g.blush.iter().flatten().filter(|_| with_face);
    let hide = skin.cells(&g.even.hide);
    let topology = if g.even.limbs.is_empty() {
        Topology::Bare
    } else if g.welded {
        Topology::Welded
    } else if c.topology == 2 {
        Topology::LayeredAccent
    } else {
        Topology::Layered
    };
    Layout {
        generation: Generation::V6,
        trunk: all_on_canvas(&g.even.trunk),
        topology,
        limbs: limbs(c, g, &outline, &colors),
        eyes: c.eyes,
        mouth: c.mouth,
        style: c.face_style,
        placement,
        grown_face: g.face.filter(|_| with_face),
        bend: g.lopsided.clone().map(|form| Bend { form }),
        even_placement: g.lopsided.as_ref().and(g.even.face).map(|p| {
            let (fx, eye_y) = on_canvas((p.fx, p.eye_y));
            FacePlacement { fx, eye_y, ..p }
        }),
        face_box: None,
        face_canvas: None,
        belly: belly.map(|patch| Belly {
            outline: all_on_canvas(patch),
            fill: Fill::css(&skin.belly_fill(), 1.0),
        }),
        blush: blush
            .map(|spot| Blush {
                centre: on_canvas(spot.centre),
                radii: spot.radii,
                tilt: spot.tilt,
                fill: Fill::css(&colors.blush, BLUSH_OPACITY),
            })
            .collect(),
        hide: hide
            .into_iter()
            .map(|(cell, fill)| HideCell {
                cell,
                fill: Fill::css(&fill, 1.0),
            })
            .collect(),
        colours: Colours::of(&colors),
        palette: colors,
        recipe: c.recipe,
        hue: c.hue,
        ground_y: wild::bbox(&outline).3,
        back_hide: skin.hide(None),
        front_marks,
        body_mask: skin.mask,
        outline,
    }
    .measured()
}

/// Both copies of every limb of the even creature `g`, whose body outline is
/// `outline`.
fn limbs(c: &Creature, g: &Grown, outline: &[Pt], colors: &palette::Colors) -> Vec<Limb> {
    let mut limbs = Vec::new();
    for (pair, shape) in &g.even.limbs {
        let fill = if g.welded {
            Fill::css(&colors.body, 1.0)
        } else {
            Fill::css(&limb_fill(c, colors, *pair), 1.0)
        };
        let ends_right = shape.spine.points.last().is_none_or(|p| p.0 >= 0.0);
        // The limb as grown, then its mirror image.
        for mirrored in [false, true] {
            let place = |p: &Pt| on_canvas(if mirrored { (-p.0, p.1) } else { *p });
            let line = |s: &Spine| -> Vec<Pt> { s.points.iter().map(place).collect() };
            let spine = line(&shape.spine);
            let spine_inside = if g.welded {
                spine
                    .iter()
                    .take_while(|&&p| winding(outline, p) != 0)
                    .count()
            } else {
                spine.len()
            };
            if spine_inside == 0 {
                continue;
            }
            limbs.push(Limb {
                pair: *pair,
                side: if ends_right != mirrored {
                    Side::Right
                } else {
                    Side::Left
                },
                spine,
                half_widths: shape.spine.half_widths.clone(),
                root: shape.root.map(|(p, w)| (place(&p), w)),
                prongs: shape
                    .prongs
                    .iter()
                    .map(|prong| Prong {
                        spine: line(prong),
                        half_widths: prong.half_widths.clone(),
                    })
                    .collect(),
                outline: shape.outline.iter().map(place).collect(),
                fill,
                welded: g.welded,
                drawn: !g.welded || spine_inside >= WELDED_DRAWN_POINTS,
                spine_inside,
            });
        }
    }
    limbs
}
