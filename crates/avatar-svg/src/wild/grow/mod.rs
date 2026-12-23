//! Version 6: version 5's creature, grown from more of its genome.
//!
//! Version 5 grows a body from its spokes, but everything else repeats: the
//! limbs are plain tapered capsules, and the belly, the blush and the
//! blotches are the same on every creature. Version 6 keeps every choice
//! version 5 makes, every colour and every mood, and reads bytes 2,048 to
//! 3,071 ([`genes`] says where each part's are) to give each part a shape
//! of its own. The spokes still make the big shape, so that a creature is
//! the same blob at both versions; the new genes work on its details.
//!
//! What version 5 decides by room (whether a face, a mouth or a belly fits,
//! and which limbs weld onto the body) is taken from the version 5 creature
//! of the same genome, which is built first. So growing never adds or loses
//! a part.
//!
//! [`decode`] works out every shape and keeps it in [`Grown`], in canvas
//! units about the middle of the canvas. Drawing ([`draw`]) decides
//! nothing.

pub mod draw;
pub mod face;
mod genes;
pub mod hide;
pub mod limbs;
pub mod lopsided;
pub mod marks;
mod place;
#[cfg(test)]
mod tests;
pub mod trunk;
mod weld;

use super::{
    belly, belly_patch, belly_top_for, face_placement, merge::Poly, ring_r_at, shape as wild,
    Creature, FacePlacement, Generation, Scene, Scheme, GENOME_LEN,
};
use face::FaceForm;
use hide::Patch;
use limbs::LimbForm;
use lopsided::Lopsided;
use marks::Blush;
use trunk::{close, Guard, Terms, TrunkGenes};

/// A point: x to the right and y down.
type Pt = (f64, f64);

/// The box a creature is scaled to fit, limbs included, in canvas units, as
/// in the earlier versions.
const FIT: (f64, f64) = (172.0, 198.0);

/// How much smaller than version 5's a grown face may come out before the
/// body is grown again with room kept for it.
const FACE_SLACK: f64 = 0.97;

/// One grown limb.
#[derive(Clone, Debug)]
pub struct Limb {
    /// The limb pair it belongs to: its index in the creature's `exts`.
    pub pair: usize,
    pub form: LimbForm,
    /// Its closed outline.
    pub outline: Vec<Pt>,
}

/// A grown face.
#[derive(Clone, Copy, Debug)]
pub struct Face {
    pub placement: FacePlacement,
    /// How far to the right of the middle between the eyes the mouth sits:
    /// 0 on an even creature.
    pub mouth_dx: f64,
    /// The same for the brows.
    pub brows_dx: f64,
    /// Whether the left and the right brow are drawn: a body too narrow
    /// above the eyes would show no more than a sliver of one.
    pub brows_show: [bool; 2],
    pub form: FaceForm,
}

/// Every shape version 6 grows, in canvas units about the middle of the
/// canvas.
#[derive(Clone, Debug)]
pub struct Grown {
    /// The body as drawn: the trunk, with the limbs welded on where they
    /// are part of it. On an even creature the second half of the points is
    /// the exact mirror image of the first.
    pub outline: Vec<Pt>,
    /// The trunk alone.
    pub trunk: Vec<Pt>,
    /// Each limb and its mirror image, pair by pair.
    pub limbs: Vec<Limb>,
    /// Whether the limbs are part of `outline` rather than shapes of their
    /// own behind it.
    pub welded: bool,
    pub lopsided: Option<Lopsided>,
    pub face: Option<Face>,
    /// The belly patch, when the creature has one.
    pub belly: Option<Vec<Pt>>,
    /// The two blush spots, left then right, when the creature has a face.
    pub blush: Option<[Blush; 2]>,
    /// The hide pattern's blotches.
    pub hide: Vec<Patch>,
    /// How busy the outline is, from 0 (calm) to 1.
    pub busy: f64,
}

/// Decodes a genome as version 6 draws it, in the colours it picks.
pub fn decode(bytes: &[u8; GENOME_LEN]) -> Creature {
    let mut c = super::decode_genome_in(bytes, Scheme::of_genome(bytes));
    c.grown = Some(grow(bytes, &c));
    c
}

/// The body before it is bent, in canvas units about the canvas's middle.
struct Even {
    trunk: Vec<Pt>,
    /// The right copy of each limb.
    limbs: Vec<(usize, Vec<Pt>)>,
    outline: Vec<Pt>,
    face: Option<FacePlacement>,
    /// The belly patch before it takes its own outline.
    belly: Option<Vec<Pt>>,
}

fn grow(bytes: &[u8; GENOME_LEN], c: &Creature) -> Grown {
    // The version 5 creature, about the middle of the canvas.
    let old = Scene::new(c, 0.0, 0.0, Generation::V5);
    let style = &c.face_style;
    let old_face = face_placement(
        &old.outline,
        style.mouth_w,
        style.mouth_d,
        0.0,
        Generation::V5,
    );
    let ring = trunk::right_half(&old.raw.pts);
    let busy = busyness(&ring, &old);
    let genes = TrunkGenes::read(bytes);
    let face_form = FaceForm::read(bytes);
    let forms: Vec<LimbForm> = c
        .exts
        .iter()
        .enumerate()
        .map(|(pair, e)| LimbForm::read(bytes, pair, e))
        .collect();

    // Grow it freely first. If the face then comes out smaller than version
    // 5's, grow it again with the face's stretch of the body kept from
    // narrowing, and then without the knots as well.
    let at = |y: f64| (y - old.cy) / old.scale + old.my;
    let guard = old_face.map(|f| Guard {
        top: at(f.eye_y - 2.4 * f.r),
        bottom: at(f.eye_y + 3.6 * f.r),
    });
    let brows = old_face.map(|f| at(f.eye_y - 1.9 * f.r));
    let mut best: Option<(f64, Even)> = None;
    for (guard, knots) in [(None, true), (guard, true), (guard, false)] {
        let terms = Terms {
            calm: 1.0 - 0.5 * busy,
            knots,
            guard,
            brows,
        };
        let next = build(c, &old, old_face, &ring, &genes, &forms, &face_form, terms);
        let fit = old_face.map_or(1.0, |f| face_fit(&next, &old.outline, f));
        if best.as_ref().is_none_or(|(b, _)| fit > *b) {
            best = Some((fit, next));
        }
        if fit >= FACE_SLACK {
            break;
        }
    }
    let (_, even) = best.expect("a body is grown at least once");

    let (left, top, right, bottom) = wild::bbox(&even.outline);
    let lopsided = Lopsided::read(bytes, &even.trunk).map(|l| {
        let loose = even.limbs.iter().filter(|_| !old.merged_mode);
        let points = loose.flat_map(|(_, limb)| limb.iter());
        l.within_canvas(points.chain(&even.outline))
    });
    let bend = |p: &Pt| lopsided.as_ref().map_or(*p, |l| l.bend(*p));
    let bend_all = |pts: &[Pt]| -> Vec<Pt> { pts.iter().map(bend).collect() };

    let outline = bend_all(&even.outline);
    let face = even.face.map(|placement| match &lopsided {
        None => Face {
            placement,
            mouth_dx: 0.0,
            brows_dx: 0.0,
            brows_show: place::brows_show(&outline, placement, 0.0),
            form: face_form,
        },
        Some(l) => {
            let (placement, [brows_dx, mouth_dx]) = place::on_bent_body(&outline, placement, l);
            Face {
                placement,
                mouth_dx,
                brows_dx,
                brows_show: place::brows_show(&outline, placement, brows_dx),
                form: face_form,
            }
        }
    });
    let belly = even
        .belly
        .as_ref()
        .map(|patch| bend_all(&marks::belly(bytes, patch, &even.outline)));
    let blush = face.map(|f| marks::blush(bytes, f.placement));
    let hide = if c.voronoi {
        hide::grow(bytes, &c.sites, (left, top, right, bottom))
    } else {
        Vec::new()
    };
    let hide = hide
        .into_iter()
        .map(|patch| Patch {
            outline: bend_all(&patch.outline),
            ..patch
        })
        .collect();
    let limbs = even
        .limbs
        .iter()
        .flat_map(|(pair, right)| {
            let left: Vec<Pt> = right.iter().map(|p| (-p.0, p.1)).collect();
            [right.clone(), left].map(|l| Limb {
                pair: *pair,
                form: forms[*pair],
                outline: bend_all(&l),
            })
        })
        .collect();
    Grown {
        trunk: bend_all(&even.trunk),
        outline,
        limbs,
        welded: old.merged_mode,
        lopsided,
        face,
        belly,
        blush,
        hide,
        busy,
    }
}

/// How well the grown body holds the face: 1 where the eyes are as large as
/// version 5's and the body is as wide at the brows as the brows need, or as
/// wide as version 5's was if that was less.
fn face_fit(even: &Even, old: &[Pt], old_face: FacePlacement) -> f64 {
    let half = |outline: &[Pt], f: FacePlacement| {
        wild::extents_at(outline, f.eye_y - 1.9 * f.r)
            .into_iter()
            .find(|&(l, r)| l <= 0.0 && 0.0 <= r)
            .map_or(0.0, |(_, r)| r)
    };
    even.face.map_or(0.0, |f| {
        let brows = (f.ipd + f.r).min(half(old, old_face)).max(1e-6);
        (f.r / old_face.r)
            .min(half(&even.outline, f) / brows)
            .min(1.0)
    })
}

/// How busy a version 5 outline is, from 0 for a plain round body to 1 for
/// one full of spikes and limbs: how long the line round it is for its
/// size. A circle's line is 6.3 times its radius.
fn busyness(ring: &[Pt], old: &Scene) -> f64 {
    let limbs: f64 = old
        .ext_outlines
        .iter()
        .map(|(_, l)| 0.8 * trunk::length(l))
        .sum();
    let line = (2.0 * trunk::length(ring) + limbs) / trunk::size(ring).max(1e-9);
    ((line - 7.5) / 12.0).clamp(0.0, 1.0)
}

/// Whether version 5's welded silhouette shows the limb pair `pair`: the
/// trace leaves out a limb that comes loose from the body. Of the points
/// down the limb's middle that lie outside the trunk, a good part must be
/// inside the silhouette.
fn shown(c: &Creature, old: &Scene, pair: usize) -> bool {
    let e = &c.exts[pair];
    let line = wild::extremity_spine(e, ring_r_at(&old.raw, old.mean_r, e), old.mean_r, false);
    let trunk = Poly::new(&old.raw.pts, 2);
    let body = Poly::new(&old.outline, 1);
    let outside: Vec<Pt> = line
        .spine
        .into_iter()
        .filter(|p| trunk.sdf(p.0, p.1) > 0.0)
        .map(|p| old.to_canvas(p))
        .collect();
    let covered = outside.iter().filter(|p| body.sdf(p.0, p.1) < 1.0).count();
    outside.is_empty() || 5 * covered >= 2 * outside.len()
}

fn build(
    c: &Creature,
    old: &Scene,
    old_face: Option<FacePlacement>,
    ring: &[Pt],
    genes: &TrunkGenes,
    forms: &[LimbForm],
    face_form: &FaceForm,
    terms: Terms,
) -> Even {
    let right = trunk::grow(ring, genes, terms);
    let trunk = close(&right);
    let (_, ring_top, _, ring_bottom) = wild::bbox(ring);
    let old_trunk = close(ring);
    let limbs: Vec<(usize, Vec<Pt>)> = if old.merge_failed {
        Vec::new()
    } else {
        c.exts
            .iter()
            .enumerate()
            .filter(|&(i, _)| !old.merged_mode || shown(c, old, i))
            .map(|(i, e)| {
                // The limb starts where version 5's does, moved in or out as
                // the skin there moved.
                let root = ring_r_at(&old.raw, old.mean_r, e);
                let skin = |body: &[Pt]| trunk::radius_at(body, e.theta);
                let moved = match (skin(&trunk), skin(&old_trunk)) {
                    (Some(new), Some(old)) => (new / old).clamp(0.8, 1.25),
                    _ => 1.0,
                };
                (
                    i,
                    limbs::outline(e, &forms[i], root * moved, old.mean_r, &trunk),
                )
            })
            .collect()
    };
    let body = if old.merged_mode && !old.merge_failed {
        // The right half of version 5's silhouette, back on the ring.
        let half = &old.outline[..=old.outline.len() / 2];
        let silhouette: Vec<Pt> = half
            .iter()
            .map(|p| {
                let y = (p.1 - old.cy) / old.scale + old.my;
                ((p.0 - old.cx) / old.scale, y)
            })
            .collect();
        let bones: Vec<weld::Bone> = limbs
            .iter()
            .map(|&(i, _)| weld::Bone {
                limb: &c.exts[i],
                form: &forms[i],
                root: ring_r_at(&old.raw, old.mean_r, &c.exts[i]),
            })
            .collect();
        let silhouette = weld::grow_limbs(&silhouette, ring, &bones, old.mean_r);
        trunk::grow(&silhouette, genes, terms)
    } else {
        right.clone()
    };

    // Fit the whole creature into its box, the axis in the middle.
    let mut wide = 0.0_f64;
    let (mut top, mut bottom) = (f64::MAX, f64::MIN);
    let loose = limbs.iter().filter(|_| !old.merged_mode);
    for p in loose.flat_map(|(_, l)| l.iter()).chain(&body) {
        wide = wide.max(p.0.abs());
        top = top.min(p.1);
        bottom = bottom.max(p.1);
    }
    let scale = (FIT.0 / (2.0 * wide).max(1e-6)).min(FIT.1 / (bottom - top).max(1e-6));
    let my = (top + bottom) / 2.0;
    let place = |pts: &[Pt]| -> Vec<Pt> {
        pts.iter()
            .map(|p| (p.0 * scale, (p.1 - my) * scale))
            .collect()
    };
    let outline = close(&place(&body));
    let face = old_face.and_then(|f| {
        let resize = scale / old.scale;
        let y = (f.eye_y - old.cy) / old.scale + old.my;
        let wanted = place::Wanted {
            face: FacePlacement {
                eye_y: (genes.height(y, ring_top, ring_bottom) - my
                    + face_form.lower * (bottom - top))
                    * scale,
                half_w: f.half_w * resize,
                ipd: f.ipd * resize * face_form.apart,
                r: f.r * resize.clamp(0.97, 1.03),
                ..f
            },
            height: (bottom - top) * scale,
            mouth: (c.face_style.mouth_w, c.face_style.mouth_d),
        };
        place::on_even_body(&outline, &wanted)
    });
    // A belly where version 5 has one: the grown body's own patch below the
    // face, or, where that comes out too small to draw, version 5's.
    let old_belly = old_face.and_then(|f| belly(c, f, &old.outline, 0.0));
    let belly = face.zip(old_belly).map(|(f, (old_patch, _))| {
        let patch = belly_patch(&outline, 0.0, belly_top_for(f.eye_y, f.r), 0.72);
        if patch.len() >= 3 {
            return patch;
        }
        let resize = scale / old.scale;
        old_patch
            .iter()
            .map(|&(x, y)| {
                let y = (y - old.cy) / old.scale + old.my;
                let y = (genes.height(y, ring_top, ring_bottom) - my) * scale;
                (x * resize, y)
            })
            .collect()
    });
    Even {
        trunk: close(&place(&right)),
        limbs: limbs.iter().map(|(i, l)| (*i, place(l))).collect(),
        outline,
        face,
        belly,
    }
}
