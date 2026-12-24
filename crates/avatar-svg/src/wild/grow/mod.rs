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
    belly, belly_patch, belly_top_for, creature_colors, face_placement, merge::Poly, mood::Brows,
    ring_r_at, shape as wild, Creature, FacePlacement, Generation, Scene, Scheme, GENOME_LEN,
};
use face::{BrowFit, FaceForm};
use hide::Patch;
use limbs::{LimbForm, LimbShape};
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
    /// How brows of each kind fit on the body, in the order focused, raised,
    /// knit and worried, or `None` for a kind of which a body too narrow
    /// above the eyes would show no more than specks.
    pub brows: [Option<BrowFit>; 4],
    pub form: FaceForm,
}

impl Face {
    /// How brows of `kind` fit, or `None` when they are not drawn.
    pub(crate) fn brow_fit(&self, kind: Brows) -> Option<BrowFit> {
        let at = place::BROWS.iter().position(|&k| k == kind)?;
        self.brows[at]
    }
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
    /// Each limb that is a shape of its own behind the body, and its mirror
    /// image, pair by pair: none when the limbs are part of `outline`.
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
    /// The creature before its bend, which is its own mirror image, for
    /// whoever builds it in depth and bends it there.
    pub even: Even,
}

/// Decodes a genome as version 6 draws it, in the colours it picks.
pub fn decode(bytes: &[u8; GENOME_LEN]) -> Creature {
    let mut c = super::decode_genome_in(bytes, Scheme::of_genome(bytes));
    c.grown = Some(grow(bytes, &c));
    c
}

/// The creature before it is bent, in canvas units about the canvas's middle.
#[derive(Clone, Debug)]
pub struct Even {
    pub trunk: Vec<Pt>,
    /// The right copy of each limb, with the limb pair it belongs to. A limb
    /// that is part of the body has no outline of its own.
    pub limbs: Vec<(usize, LimbShape)>,
    pub outline: Vec<Pt>,
    pub face: Option<FacePlacement>,
    /// The belly patch, when the creature has one.
    pub belly: Option<Vec<Pt>>,
    /// The hide pattern's blotches.
    pub hide: Vec<Patch>,
}

/// What every try at growing a body starts from: the version 5 creature,
/// about the middle of the canvas, and version 6's genes.
struct Start<'a> {
    c: &'a Creature,
    old: Scene,
    old_face: Option<FacePlacement>,
    old_belly: Option<Vec<Pt>>,
    /// The right half of version 5's spoke ring.
    ring: Vec<Pt>,
    /// The right half of its welded silhouette with the limbs grown, on the
    /// ring's scale, for a creature whose limbs are part of its body.
    silhouette: Option<Vec<Pt>>,
    /// The limb pairs version 5 shows.
    pairs: Vec<usize>,
    genes: TrunkGenes,
    forms: Vec<LimbForm>,
    face_form: FaceForm,
    busy: f64,
}

fn grow(bytes: &[u8; GENOME_LEN], c: &Creature) -> Grown {
    let start = Start::of(bytes, c);
    // Grow it freely first. If the face then comes out smaller than version
    // 5's, grow it again with the face's stretch of the body kept from
    // narrowing, and then without the knots as well.
    let guard = start.old_face.map(|f| Guard {
        top: start.on_ring(f.eye_y - 2.4 * f.r),
        bottom: start.on_ring(f.eye_y + 3.6 * f.r),
    });
    let brows = start.old_face.map(|f| start.on_ring(f.eye_y - 1.9 * f.r));
    let mut best: Option<(f64, Even)> = None;
    for (guard, knots) in [(None, true), (guard, true), (guard, false)] {
        let next = start.build(Terms {
            calm: 1.0 - 0.5 * start.busy,
            knots,
            guard,
            brows,
        });
        let fit = start.face_fit(&next);
        if best.as_ref().is_none_or(|(b, _)| fit > *b) {
            best = Some((fit, next));
        }
        if fit >= FACE_SLACK {
            break;
        }
    }
    let (_, mut even) = best.expect("a body is grown at least once");
    let welded = start.old.merged_mode;
    let (forms, face_form) = (&start.forms, start.face_form);

    let (left, top, right, bottom) = wild::bbox(&even.outline);
    let lopsided = Lopsided::read(bytes, &even.trunk).map(|l| {
        let points = even.limbs.iter().flat_map(|(_, limb)| &limb.outline);
        l.within_canvas(points.chain(&even.outline))
    });
    let bend = |p: &Pt| lopsided.as_ref().map_or(*p, |l| l.bend(*p));
    let bend_all = |pts: &[Pt]| -> Vec<Pt> { pts.iter().map(bend).collect() };

    let outline = bend_all(&even.outline);
    let backed = creature_colors(c).sclera.is_some();
    let eye_top = face::eye_top(c.eyes, backed);
    let face = even.face.map(|placement| {
        let (placement, [brows_dx, mouth_dx]) = match &lopsided {
            None => (placement, [0.0, 0.0]),
            Some(l) => place::on_bent_body(&outline, placement, l),
        };
        let form = &face_form.brows;
        let body = Poly::new(&outline, 2);
        Face {
            placement,
            mouth_dx,
            brows_dx,
            brows: place::BROWS
                .map(|kind| place::fit_brows(&body, placement, brows_dx, form, kind, eye_top)),
            form: face_form,
        }
    });
    // The belly takes an outline of its own from the patch.
    even.belly = even
        .belly
        .map(|patch| marks::belly(bytes, &patch, &even.outline));
    let belly = even.belly.as_deref().map(bend_all);
    let blush = face.map(|f| marks::blush(bytes, f.placement));
    if c.voronoi {
        even.hide = hide::grow(bytes, &c.sites, (left, top, right, bottom));
    }
    let hide = even
        .hide
        .iter()
        .map(|patch| Patch {
            outline: bend_all(&patch.outline),
            ..*patch
        })
        .collect();
    let limbs = even
        .limbs
        .iter()
        .filter(|_| !welded)
        .flat_map(|(pair, limb)| {
            let right = &limb.outline;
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
        welded,
        lopsided,
        face,
        belly,
        blush,
        hide,
        busy: start.busy,
        even,
    }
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

impl<'a> Start<'a> {
    fn of(bytes: &[u8; GENOME_LEN], c: &'a Creature) -> Self {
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
        let forms: Vec<LimbForm> = c
            .exts
            .iter()
            .enumerate()
            .map(|(pair, e)| LimbForm::read(bytes, pair, e))
            .collect();
        let welded = old.merged_mode && !old.merge_failed;
        let pairs = (0..c.exts.len())
            .filter(|&i| !old.merge_failed && (!welded || shown(c, &old, i)))
            .collect();
        let mut start = Start {
            c,
            old_face,
            old_belly: old_face
                .and_then(|f| belly(c, f, &old.outline, 0.0))
                .map(|(patch, _)| patch),
            silhouette: None,
            pairs,
            genes: TrunkGenes::read(bytes),
            forms,
            face_form: FaceForm::read(bytes),
            busy: busyness(&ring, &old),
            ring,
            old,
        };
        if welded {
            start.silhouette = Some(start.weld());
        }
        start
    }

    /// The height on the ring of height `y` on version 5's canvas.
    fn on_ring(&self, y: f64) -> f64 {
        y / self.old.scale + self.old.my
    }

    /// How far from the ring's middle version 5 starts limb pair `pair`.
    fn root(&self, pair: usize) -> f64 {
        ring_r_at(&self.old.raw, self.old.mean_r, &self.c.exts[pair])
    }

    /// Each welded limb pair, as [`weld`] takes it.
    fn bones(&self) -> impl Iterator<Item = (usize, weld::Bone<'_>)> {
        self.pairs.iter().map(|&i| {
            let bone = weld::Bone {
                limb: &self.c.exts[i],
                form: &self.forms[i],
                root: self.root(i),
            };
            (i, bone)
        })
    }

    /// The right half of version 5's welded silhouette with its limbs grown.
    fn weld(&self) -> Vec<Pt> {
        let outline = &self.old.outline;
        let half: Vec<Pt> = outline[..=outline.len() / 2]
            .iter()
            .map(|p| (p.0 / self.old.scale, self.on_ring(p.1)))
            .collect();
        let bones: Vec<weld::Bone> = self.bones().map(|(_, bone)| bone).collect();
        weld::grow_limbs(&half, &self.ring, &bones, self.old.mean_r)
    }

    /// How well the grown body holds the face: 1 where the eyes are as large
    /// as version 5's and the body is as wide at the brows as the brows need,
    /// or as wide as version 5's was if that was less.
    fn face_fit(&self, even: &Even) -> f64 {
        let Some(old_face) = self.old_face else {
            return 1.0;
        };
        let half = |outline: &[Pt], f: FacePlacement| {
            trunk::half_width_at(outline, f.eye_y - 1.9 * f.r).unwrap_or(0.0)
        };
        even.face.map_or(0.0, |f| {
            let brows = (f.ipd + f.r)
                .min(half(&self.old.outline, old_face))
                .max(1e-6);
            (f.r / old_face.r)
                .min(half(&even.outline, f) / brows)
                .min(1.0)
        })
    }

    /// The limb pairs of a creature whose limbs are shapes of their own, on
    /// the trunk whose right half is `right`, each as its right copy.
    fn loose_limbs(&self, right: &[Pt]) -> Vec<(usize, LimbShape)> {
        let (new, old) = (close(right), close(&self.ring));
        self.pairs
            .iter()
            .map(|&i| {
                let e = &self.c.exts[i];
                // The limb starts where version 5's does, moved in or out as
                // the skin there moved.
                let skin = |body: &[Pt]| trunk::radius_at(body, e.theta);
                let moved = match (skin(&new), skin(&old)) {
                    (Some(new), Some(old)) => (new / old).clamp(0.8, 1.25),
                    _ => 1.0,
                };
                let root = self.root(i) * moved;
                (
                    i,
                    limbs::grow(e, &self.forms[i], root, self.old.mean_r, &new),
                )
            })
            .collect()
    }

    /// Grows the body on the `terms` given.
    fn build(&self, terms: Terms) -> Even {
        let right = trunk::grow(&self.ring, &self.genes, terms);
        // The outline version 5 draws, and the same grown.
        let source = self.silhouette.as_ref().unwrap_or(&self.ring);
        let body = match &self.silhouette {
            Some(silhouette) => trunk::grow(silhouette, &self.genes, terms),
            None => right.clone(),
        };
        let limbs: Vec<(usize, LimbShape)> = match &self.silhouette {
            Some(silhouette) => {
                let broad = trunk::Broad::of(silhouette, &self.genes, terms);
                let spine = |bone| weld::spine(&bone, self.old.mean_r, |p| broad.moved(p));
                let limb = |bone| LimbShape {
                    spine: spine(bone),
                    ..LimbShape::default()
                };
                self.bones().map(|(i, bone)| (i, limb(bone))).collect()
            }
            None => self.loose_limbs(&right),
        };

        // Fit the whole creature into its box, the axis in the middle.
        let mut wide = 0.0_f64;
        let (mut top, mut bottom) = (f64::MAX, f64::MIN);
        for p in limbs.iter().flat_map(|(_, l)| &l.outline).chain(&body) {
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
        // Where height `y` on version 5's canvas comes to lie.
        let (_, source_top, _, source_bottom) = wild::bbox(source);
        let height = |y: f64| {
            let y = self.on_ring(y);
            (self.genes.height(y, source_top, source_bottom) - my) * scale
        };
        let resize = scale / self.old.scale;

        let outline = close(&place(&body));
        let tall = (bottom - top) * scale;
        let face = self.old_face.and_then(|f| {
            let wanted = place::Wanted {
                face: FacePlacement {
                    eye_y: height(f.eye_y) + self.face_form.lower * tall,
                    half_w: f.half_w * resize,
                    ipd: f.ipd * resize * self.face_form.apart,
                    r: f.r * resize.clamp(0.97, 1.03),
                    ..f
                },
                height: tall,
                mouth: (self.c.face_style.mouth_w, self.c.face_style.mouth_d),
            };
            place::on_even_body(&outline, &wanted)
        });
        // A belly where version 5 has one: the grown body's own patch below
        // the face, or, where that comes out too small to draw, version 5's.
        let belly = face.zip(self.old_belly.as_ref()).map(|(f, old)| {
            let patch = belly_patch(&outline, 0.0, belly_top_for(f.eye_y, f.r), 0.72);
            if patch.len() >= 3 {
                return patch;
            }
            old.iter().map(|&(x, y)| (x * resize, height(y))).collect()
        });
        Even {
            trunk: close(&place(&right)),
            limbs: limbs
                .iter()
                .map(|(i, l)| (*i, l.placed(&place, scale)))
                .collect(),
            outline,
            face,
            belly,
            hide: Vec::new(),
        }
    }
}
