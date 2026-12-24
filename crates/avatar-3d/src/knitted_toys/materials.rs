//! The materials: each part's 2D colour with its finish, and a knitted
//! part's yarn.
//!
//! A knitted part is shaded in the yarn finish ([`Finish::YARN`]) with its
//! own [`Yarn`]: its yarns' five tones, a row for each of its 3D rows
//! giving the 2D row at the same share of the part's length its yarn (so
//! stripes and colour changes fall on whole rows, as many as the 2D draws),
//! the 2D's decrease for the round's half-width, and the 2D's column rule.
//! Felt takes the felt finish ([`Finish::FELT`]), yarn shown as itself
//! (a pompom, a stalk, a tuft) the yarn finish without stitches, and a
//! button soft vinyl. Every border is in the colour the 2D strokes round
//! the part: the yarn's deep tone, and felt's or a button's own edge.

use avatar_knitted_toys::layout::{Construction, Knit, Material as ToyMaterial, Yarn as ToyYarn};
use avatar_svg::Rgb;

use super::parts::KnitRows;
use crate::model::{Columns, Decrease, Emission, Finish, KnitRow, Material, Yarn, YarnTones};

/// The gloss of a button's vinyl.
pub const BUTTON_GLOSS: f64 = 0.6;

fn tones(y: &ToyYarn) -> YarnTones {
    YarnTones {
        base: y.base,
        mid: y.mid,
        lit: y.lit,
        gap: y.gap,
        deep: y.deep,
    }
}

/// The yarn of a part knitted as `knit` whose 3D rows, from where its
/// knitting starts, lie on rounds of half-widths `radii`, with the knit's
/// `drift`.
pub fn yarn(knit: &Knit, radii: &[f64], drift: f64) -> Yarn {
    yarn_along(knit, radii, None, drift)
}

/// As [`yarn`], with the share of the part's length on the canvas at which
/// each row lies, where that isn't the row's own share of the rows: a limb
/// that climbs over its toy's flank has more rows than the 2D sees of it
/// there, and its stripes must not slip along it for that.
fn yarn_along(knit: &Knit, radii: &[f64], shares: Option<&[f64]>, drift: f64) -> Yarn {
    let mut yarns = vec![tones(&knit.yarn)];
    let widest = radii.iter().copied().fold(0.0, f64::max);
    let n2 = knit.rows.len().max(1);
    let n3 = radii.len().max(1);
    let table: Vec<KnitRow> = (0..n3)
        .map(|r| {
            let k = match shares.and_then(|s| s.get(r)) {
                Some(share) => (share * n2 as f64) as usize,
                None => ((r as f64 + 0.5) * n2 as f64 / n3 as f64) as usize,
            };
            let k = k.min(n2 - 1);
            let t = knit
                .rows
                .get(k)
                .map_or(tones(&knit.yarn), |row| tones(&row.yarn));
            let index = match yarns.iter().position(|y| *y == t) {
                Some(i) => i,
                None => {
                    yarns.push(t);
                    yarns.len() - 1
                }
            };
            let decrease = if knit.construction == Construction::FromMiddle {
                Decrease::None
            } else {
                Decrease::at(radii.get(r).copied().unwrap_or(widest), widest)
            };
            KnitRow {
                yarn: index,
                decrease,
            }
        })
        .collect();
    let columns = match (knit.construction, knit.front_columns) {
        (Construction::FromMiddle, _) | (_, None) => Columns::Wedges,
        (_, Some(front)) => Columns::Rounds {
            front: front.max(1),
            drift,
        },
    };
    Yarn::new(yarns, table, columns)
}

/// The materials of a toy, as parts add them.
#[derive(Default)]
pub(super) struct Materials {
    pub list: Vec<Material>,
}

impl Materials {
    fn shared(&mut self, m: Material) -> usize {
        match self.list.iter().position(|x| *x == m) {
            Some(i) => i,
            None => {
                self.list.push(m);
                self.list.len() - 1
            }
        }
    }

    /// The material of a part made of `material`, knitted as `knit` on
    /// rows `rows` when it is knitted.
    pub fn add(
        &mut self,
        material: &ToyMaterial,
        knit: Option<(&Knit, &KnitRows)>,
        drift: f64,
    ) -> usize {
        match (material, knit) {
            (ToyMaterial::Knit(y), Some((k, rows))) => {
                let m = Material::new("yarn", y.base, Finish::YARN, Emission::None)
                    .with_yarn(yarn_along(k, &rows.radii, rows.shares.as_deref(), drift))
                    .with_ink(y.deep);
                self.list.push(m);
                self.list.len() - 1
            }
            (ToyMaterial::Knit(y) | ToyMaterial::Strands(y), _) => self.shared(
                Material::new("strands", y.base, Finish::YARN, Emission::None).with_ink(y.deep),
            ),
            (ToyMaterial::Felt { fill, edge, .. }, _) => self
                .shared(Material::new("felt", *fill, Finish::FELT, Emission::None).with_ink(*edge)),
            (ToyMaterial::Button { fill, edge }, _) => {
                let vinyl = Finish::new("vinyl", BUTTON_GLOSS).expect("vinyl is a finish");
                self.shared(Material::new("button", *fill, vinyl, Emission::None).with_ink(*edge))
            }
            _ => self.shared(Material::new(
                "felt",
                Rgb { r: 0, g: 0, b: 0 },
                Finish::FELT,
                Emission::None,
            )),
        }
    }
}

/// The 2D colour a part of `material` is filled with.
pub fn fill(material: &ToyMaterial) -> Rgb {
    match material {
        ToyMaterial::Knit(y) | ToyMaterial::Strands(y) => y.base,
        ToyMaterial::Felt { fill, .. } | ToyMaterial::Button { fill, .. } => *fill,
        _ => Rgb { r: 0, g: 0, b: 0 },
    }
}
