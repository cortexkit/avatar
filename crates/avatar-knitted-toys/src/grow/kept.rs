//! What a grown toy takes from version 3's drawing of the same genome.
//!
//! Version 3 drops a part where there is no room for it: a nose on a short
//! face, a belly patch on a low body, a frill over the eyes. A grown toy has
//! other proportions, so it would drop other parts, and an agent's creature
//! would gain or lose a nose when it moves to version 4. So version 3's toy
//! is built first and these decisions are copied from it. Its face is also
//! the size a grown toy's face must keep.

use crate::build::Toy;
use crate::geom::max;

/// Version 3's decisions and the size of its face.
#[derive(Clone, Debug)]
pub struct Kept {
    /// Half the face piece's width at the eye line, and the eyes' radius,
    /// both as shares of [`measure`].
    pub fw: f64,
    pub r: f64,
    pub nose: bool,
    pub cheeks: bool,
    /// The names of the sewn-on parts version 3 found room for.
    pub parts: Vec<String>,
    pub buttons: bool,
}

/// How large the stuffed pieces and the legs of a toy are: the size that
/// decides how large the toy is drawn in its frame, whose room is 182 units
/// wide and 176 high.
pub fn measure(g: &Toy) -> f64 {
    let w = g.head.as_ref().map_or(g.body.w, |h| max(h.w, g.body.w));
    max(2.0 * w / 182.0, (g.ground_y - g.face_piece().y_top) / 176.0)
}

impl Kept {
    pub fn of(three: &Toy) -> Self {
        let f = three.face();
        let m = measure(three);
        Self {
            fw: f.fw / m,
            r: f.r / m,
            nose: f.nose.is_some(),
            cheeks: f.cheeks.is_some(),
            parts: three.parts.iter().map(|p| p.id.clone()).collect(),
            buttons: !three.joint_buttons.is_empty(),
        }
    }

    /// Whether version 3 drew the part called `id`.
    pub fn part(&self, id: &str) -> bool {
        self.parts.iter().any(|p| p == id)
    }
}
