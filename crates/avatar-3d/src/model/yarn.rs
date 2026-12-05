//! The knit finish's yarn: the tones a knitted part's stitches show, which
//! yarn each row is knitted in, and how many stitches each round keeps.
//!
//! A knitted part's mesh carries each vertex's place in the knitting
//! ([`crate::mesh::KnitCoord`]) and its material a [`Yarn`]. A renderer
//! draws the stitches from these and from the creature's knit detail size,
//! the size in pixels the 2D would be drawn at for the same apparent toy:
//! plain yarn under [`GROOVES_FROM`], the rows as grooves from there, and
//! the stitches too from [`STITCHES_FROM`], as the 2D's detail tiers do.
//! Where the rows are too small on screen for either, the part shows its
//! rows' plain yarn colours, shaded as any other material.

use avatar_small_robots::Rgb;

/// The 3D's row height over the 2D's yarn weight: rows are 0.78 of the
/// 2D's, as the Knitted toys 3D prototype found the 2D's size too large and
/// strong against the faces at full size.
pub const ROW_SCALE: f64 = 0.78;

/// The knit detail size, in pixels, from which the rows show as grooves:
/// below it a knitted part is plain yarn, as the 2D draws its small icons.
pub const GROOVES_FROM: f64 = 56.0;

/// The knit detail size, in pixels, from which the stitches show as well
/// as the grooves, as the 2D draws full stitches.
pub const STITCHES_FROM: f64 = 100.0;

/// One yarn's tones, as the 2D draws a knitted surface in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YarnTones {
    /// The plain yarn colour, which a surface too small for stitches shows.
    pub base: Rgb,
    /// The stitch's shaded leg, its right.
    pub mid: Rgb,
    /// The stitch's lit leg, its left.
    pub lit: Rgb,
    /// The dark gaps between stitches.
    pub gap: Rgb,
    /// The deep tone of rims, seams and the shadow side.
    pub deep: Rgb,
}

impl YarnTones {
    /// The five tones in the order [`Yarn::canonical_bytes`] writes them:
    /// base, mid, lit, gap and deep.
    pub fn all(&self) -> [Rgb; 5] {
        [self.base, self.mid, self.lit, self.gap, self.deep]
    }
}

/// How many stitches each round of a knitted part keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Columns {
    /// Rounds worked round a piece or a tube. A full round has twice the
    /// 2D's `front` columns, so seen from the front the columns run as the
    /// 2D's do; a row's [`Decrease`] divides that. Each round turns the
    /// columns `drift` columns further on, divided by the row's decrease,
    /// as the 2D's rows spiral.
    Rounds {
        /// The columns the 2D shows across the part's front at its widest.
        front: u32,
        /// How many columns each round turns the columns by.
        drift: f64,
    },
    /// A flat circle worked from its middle out in six wedges: row k,
    /// counted from 0 at the middle, has 6 (k + 1) stitches.
    Wedges,
}

/// How a round's columns are decreased, near a crown or a tip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decrease {
    /// Every column.
    None,
    /// Half the columns.
    Halved,
    /// A quarter of the columns.
    Quartered,
}

impl Decrease {
    /// The 2D's decrease for a round of `radius` on a part whose widest
    /// round has radius `widest`: halved under half the widest radius,
    /// quartered under a quarter.
    pub fn at(radius: f64, widest: f64) -> Self {
        if radius >= 0.5 * widest {
            Self::None
        } else if radius >= 0.25 * widest {
            Self::Halved
        } else {
            Self::Quartered
        }
    }

    /// What the full round's column count is divided by: 1, 2 or 4.
    pub fn divisor(self) -> u32 {
        match self {
            Self::None => 1,
            Self::Halved => 2,
            Self::Quartered => 4,
        }
    }
}

/// One row of a knitted part: which of its yarns the row is knitted in
/// and how its columns are decreased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnitRow {
    /// The row's yarn, an index into [`Yarn::yarns`].
    pub yarn: usize,
    /// The row's decrease.
    pub decrease: Decrease,
}

/// A knitted part's yarn: the yarns it is knitted in, the row table that
/// gives each row its yarn (stripes and colour changes happen at whole
/// rows) and its decrease, and the column rule.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Yarn {
    /// The yarns: the part's own first, whose plain colour is its
    /// material's base colour, then those its stripes and colour changes
    /// are knitted in.
    pub yarns: Vec<YarnTones>,
    /// Each row from row 0, where the knitting starts. Rows past the end
    /// of the table are knitted as its last row.
    pub rows: Vec<KnitRow>,
    /// How many stitches each round keeps.
    pub columns: Columns,
}

impl Yarn {
    /// A part knitted in `yarns` with the row table `rows` and the column
    /// rule `columns`.
    ///
    /// # Panics
    ///
    /// When `yarns` or `rows` is empty, a row names a yarn past the end of
    /// `yarns`, or the rounds have no front columns or a drift that is not
    /// finite.
    pub fn new(yarns: Vec<YarnTones>, rows: Vec<KnitRow>, columns: Columns) -> Self {
        assert!(!yarns.is_empty(), "a yarn has at least its part's own");
        assert!(!rows.is_empty(), "a row table has at least one row");
        if let Some(row) = rows.iter().find(|r| r.yarn >= yarns.len()) {
            panic!("a row names yarn {} of {}", row.yarn, yarns.len());
        }
        if let Columns::Rounds { front, drift } = columns {
            assert!(front > 0, "rounds have front columns");
            assert!(drift.is_finite(), "the drift is finite");
        }
        Self {
            yarns,
            rows,
            columns,
        }
    }

    /// A part knitted in one yarn throughout, every round keeping all its
    /// columns.
    pub fn plain(tones: YarnTones, columns: Columns) -> Self {
        Self::new(
            vec![tones],
            vec![KnitRow {
                yarn: 0,
                decrease: Decrease::None,
            }],
            columns,
        )
    }

    /// The part's own yarn, which its plain rows are knitted in.
    pub fn own(&self) -> &YarnTones {
        &self.yarns[0]
    }

    /// Row `k` of the knitting: the row table's entry, the first for a row
    /// before it and the last for a row past its end.
    pub fn row(&self, k: i64) -> KnitRow {
        let last = self.rows.len() - 1;
        self.rows[usize::try_from(k).map_or(0, |k| k.min(last))]
    }

    /// The yarn as bytes for a material digest: the number of yarns and
    /// each yarn's five tones ([`YarnTones::all`]) as red, green and blue
    /// bytes; the number of rows and each row's yarn and decrease divisor
    /// ([`Decrease::divisor`]); then the column rule, 0 with the front
    /// columns and the drift for rounds and 1 for wedges. Counts, indices
    /// and the rule's numbers are u32 little-endian, the drift f64
    /// little-endian with −0.0 written as +0.0.
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let word = |out: &mut Vec<u8>, v: usize| {
            let v = u32::try_from(v).expect("a count or index fits in u32");
            out.extend_from_slice(&v.to_le_bytes());
        };
        word(&mut out, self.yarns.len());
        for tones in &self.yarns {
            for c in tones.all() {
                out.extend_from_slice(&[c.r, c.g, c.b]);
            }
        }
        word(&mut out, self.rows.len());
        for row in &self.rows {
            word(&mut out, row.yarn);
            word(&mut out, row.decrease.divisor() as usize);
        }
        match self.columns {
            Columns::Rounds { front, drift } => {
                word(&mut out, 0);
                word(&mut out, front as usize);
                let drift = if drift == 0.0 { 0.0 } else { drift };
                out.extend_from_slice(&drift.to_le_bytes());
            }
            Columns::Wedges => word(&mut out, 1),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(v: u8) -> Rgb {
        Rgb { r: v, g: v, b: v }
    }

    fn tones(v: u8) -> YarnTones {
        YarnTones {
            base: grey(v),
            mid: grey(v + 1),
            lit: grey(v + 2),
            gap: grey(v + 3),
            deep: grey(v + 4),
        }
    }

    /// The decrease follows the 2D's rule: every column from half the
    /// widest radius up, half from a quarter, a quarter below that.
    #[test]
    fn rounds_decrease_under_half_and_a_quarter_of_the_widest() {
        let at = |r| Decrease::at(r, 8.0);
        assert_eq!(at(8.0), Decrease::None);
        assert_eq!(at(4.0), Decrease::None);
        assert_eq!(at(3.999), Decrease::Halved);
        assert_eq!(at(2.0), Decrease::Halved);
        assert_eq!(at(1.999), Decrease::Quartered);
        assert_eq!(at(0.0), Decrease::Quartered);
        assert_eq!(
            [Decrease::None, Decrease::Halved, Decrease::Quartered].map(Decrease::divisor),
            [1, 2, 4]
        );
    }

    /// A row before the table reads as its first row and one past its end
    /// as its last.
    #[test]
    fn rows_outside_the_table_read_as_its_ends() {
        let row = |yarn, decrease| KnitRow { yarn, decrease };
        let yarn = Yarn::new(
            vec![tones(10), tones(100)],
            vec![
                row(0, Decrease::Quartered),
                row(1, Decrease::Halved),
                row(0, Decrease::None),
            ],
            Columns::Wedges,
        );
        assert_eq!(yarn.row(-3), row(0, Decrease::Quartered));
        assert_eq!(yarn.row(1), row(1, Decrease::Halved));
        assert_eq!(yarn.row(2), row(0, Decrease::None));
        assert_eq!(yarn.row(40), row(0, Decrease::None));
        assert_eq!(yarn.own(), &tones(10));
    }

    #[test]
    #[should_panic(expected = "a row names yarn 1 of 1")]
    fn a_row_naming_a_missing_yarn_is_refused() {
        Yarn::new(
            vec![tones(10)],
            vec![KnitRow {
                yarn: 1,
                decrease: Decrease::None,
            }],
            Columns::Wedges,
        );
    }

    /// The digest's bytes hold every tone, every row and the column rule,
    /// in the documented order, so a change to any of them changes them.
    #[test]
    fn the_canonical_bytes_hold_the_tones_the_rows_and_the_column_rule() {
        let yarn = Yarn::new(
            vec![tones(10), tones(100)],
            vec![
                KnitRow {
                    yarn: 1,
                    decrease: Decrease::Halved,
                },
                KnitRow {
                    yarn: 0,
                    decrease: Decrease::None,
                },
            ],
            Columns::Rounds {
                front: 7,
                drift: -0.0,
            },
        );
        let mut want = 2_u32.to_le_bytes().to_vec();
        for v in [10_u8, 11, 12, 13, 14, 100, 101, 102, 103, 104] {
            want.extend_from_slice(&[v, v, v]);
        }
        for w in [2_u32, 1, 2, 0, 1, 0, 7] {
            want.extend_from_slice(&w.to_le_bytes());
        }
        want.extend_from_slice(&0.0_f64.to_le_bytes());
        assert_eq!(yarn.canonical_bytes(), want);

        let wedges = Yarn::plain(tones(10), Columns::Wedges).canonical_bytes();
        assert_eq!(wedges[wedges.len() - 4..], 1_u32.to_le_bytes());
        let mut striped = yarn.clone();
        striped.rows[1].yarn = 1;
        assert_ne!(striped.canonical_bytes(), yarn.canonical_bytes());
    }
}
