//! Materials: a 2D colour with a 3D finish (how the surface shines),
//! whether it gives light of its own, its flat colours under the pixel
//! finish, and a knitted part's yarn.

use avatar_small_robots::Rgb;

use super::{DirectionColours, Yarn};

/// How a surface shines under the shading model the renderer implements:
/// a wrapped key light, a fill, darkening at grazing angles and a
/// highlight. A builder takes one of the named presets ([`Finish::new`]),
/// whose `gloss` moves the shine within the preset's range, or sets every
/// value itself ([`Finish::from_values`]); a renderer reads only the
/// numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Finish {
    /// The finish's name: one of [`FINISHES`] for a preset, or the label a
    /// builder gave its own values.
    pub name: &'static str,
    /// Strength of the highlight.
    pub specular: f64,
    /// Sharpness of the highlight (a Phong exponent).
    pub shininess: f64,
    /// How much grazing angles darken toward the dark tone.
    pub edge: f64,
    /// How much the highlight takes the base colour (0 white, 1 tinted).
    pub metal: f64,
    /// How far the shadow side moves toward the colour's own dark tone.
    pub dark: f64,
}

/// The preset finishes' names: enamel paint, soft vinyl, metal, rubber,
/// ink, glass and glowing lamps.
pub const FINISHES: [&str; 7] = ["paint", "vinyl", "metal", "rubber", "ink", "glass", "glow"];

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

impl Finish {
    /// The preset finish named `name` at `gloss`, or `None` for an unknown
    /// name. These are the small robots' finishes.
    pub fn new(name: &str, gloss: f64) -> Option<Self> {
        let f = Self::from_values;
        Some(match name {
            "paint" => f(
                "paint",
                lerp(0.25, 0.42, gloss),
                lerp(48.0, 76.0, gloss),
                0.3,
                0.0,
                0.5,
            ),
            "vinyl" => f(
                "vinyl",
                lerp(0.12, 0.2, gloss),
                lerp(28.0, 40.0, gloss),
                0.3,
                0.0,
                0.45,
            ),
            "metal" => f(
                "metal",
                lerp(0.35, 0.55, gloss),
                lerp(44.0, 70.0, gloss),
                0.42,
                0.55,
                0.6,
            ),
            "rubber" => f("rubber", 0.05, 14.0, 0.35, 0.0, 0.5),
            "ink" => f("ink", 0.08, 20.0, 0.1, 0.0, 0.3),
            "glass" => f("glass", 0.7, 90.0, 0.15, 0.0, 0.3),
            "glow" => f("glow", 0.35, 60.0, 0.05, 0.0, 0.0),
            _ => return None,
        })
    }

    /// A finish with exactly these values, labelled `name`: highlight
    /// strength `specular` and sharpness `shininess`, grazing darkening
    /// `edge`, highlight tint `metal` and shadow depth `dark`, as the
    /// fields of the same names document them.
    pub const fn from_values(
        name: &'static str,
        specular: f64,
        shininess: f64,
        edge: f64,
        metal: f64,
        dark: f64,
    ) -> Self {
        Self {
            name,
            specular,
            shininess,
            edge,
            metal,
            dark,
        }
    }

    /// Felt, for the patches, felt eyes and lids sewn on a knitted toy:
    /// matte and flat, with no highlight, little darkening at grazing
    /// angles and a shallow shadow side.
    pub const FELT: Self = Self::from_values("felt", 0.0, 1.0, 0.12, 0.0, 0.35);

    /// Embroidery thread, for the stitched faces and seams of a knitted
    /// toy: a faint, soft highlight (the Knitted toys 3D prototype's thread
    /// highlight, 0.05 at exponent 24), otherwise shaded as soft vinyl.
    pub const THREAD: Self = Self::from_values("thread", 0.05, 24.0, 0.3, 0.0, 0.45);

    /// Yarn, for a knitted part: no highlight, as the Knitted toys 3D
    /// prototype's knit has none, otherwise shaded as soft vinyl. The stitches come from the
    /// part's yarn ([`Material::yarn`]), not the finish.
    pub const YARN: Self = Self::from_values("yarn", 0.0, 1.0, 0.3, 0.0, 0.45);
}

/// What makes a material give light of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Emission {
    /// Lit only by the scene.
    None,
    /// A small robot's status light: its colour comes from entry `light`
    /// of the robot's status table
    /// ([`crate::robot::StatusTable`], in [`crate::model::Model::robot`]),
    /// and the pose's glow scales its strength.
    Status {
        /// Index into [`crate::robot::StatusTable::lights`].
        light: usize,
    },
    /// A jet's flame: the pose's thrust scales its strength.
    Thrust,
}

/// A material: a 2D colour with a finish.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Material {
    /// Which palette colour or light it is, such as `paint`, `metal` or
    /// `bulb`.
    pub name: &'static str,
    /// The sRGB base colour, exactly the 2D colour. A status light's base
    /// is its colour in the neutral mood; its table entry gives the rest.
    pub base: Rgb,
    /// How it shines.
    pub finish: Finish,
    /// Whether and how it glows.
    pub emission: Emission,
    /// Its flat colours under the pixel finish, one for each direction a
    /// face faced at rest; `None` for a material only ever shaded. The
    /// front colour is the material's 2D colour, which [`Self::base`] holds
    /// too. A renderer draws a part with the pixel finish when its mesh
    /// carries the per-vertex data ([`crate::mesh::Mesh::pixel_finish`]),
    /// and that part's material then has these colours.
    pub directions: Option<DirectionColours>,
    /// The yarn a knitted part is drawn with; `None` for a material that
    /// is not knitted. A renderer draws a part knitted when its mesh
    /// carries knit coordinates ([`crate::mesh::Mesh::knit`]), and that
    /// part's material then has a yarn, whose own plain colour is
    /// [`Self::base`].
    pub yarn: Option<Yarn>,
    /// The sRGB colour of the border round its parts: the colour the 2D
    /// drawing strokes round them, which no pose, glow or light changes.
    /// `None` for what the drawing gives no stroke of its own, such as a
    /// flame, and for a material drawn with the pixel finish, as the
    /// drawing's own dark outline pixels are voxels of the creature already.
    pub ink: Option<Rgb>,
}

impl Material {
    /// A material of colour `base` with `finish`, named `name`, giving
    /// `emission`, without per-direction colours.
    pub fn new(name: &'static str, base: Rgb, finish: Finish, emission: Emission) -> Self {
        Self {
            name,
            base,
            finish,
            emission,
            directions: None,
            yarn: None,
            ink: None,
        }
    }

    /// This material with a border in `ink` round its parts.
    pub fn with_ink(self, ink: Rgb) -> Self {
        Self {
            ink: Some(ink),
            ..self
        }
    }

    /// This material with `directions` as its colours under the pixel
    /// finish.
    pub fn with_directions(self, directions: DirectionColours) -> Self {
        Self {
            directions: Some(directions),
            ..self
        }
    }

    /// This material knitted in `yarn`.
    ///
    /// # Panics
    ///
    /// When the yarn's own plain colour ([`Yarn::own`]) is not the
    /// material's base colour: a part knitted in its own yarn and shown
    /// too small for stitches is exactly the material's colour.
    pub fn with_yarn(self, yarn: Yarn) -> Self {
        assert_eq!(
            yarn.own().base,
            self.base,
            "material {}: the yarn's own plain colour is the material's base colour",
            self.name
        );
        Self {
            yarn: Some(yarn),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The presets keep the values the small robots were drawn with: at
    /// gloss 0 each takes its low end, at gloss 1 its high end.
    #[test]
    fn the_presets_keep_the_robots_values() {
        let values = |f: Finish| [f.specular, f.shininess, f.edge, f.metal, f.dark];
        let want: [(&str, [f64; 5], [f64; 5]); 7] = [
            (
                "paint",
                [0.25, 48.0, 0.3, 0.0, 0.5],
                [0.42, 76.0, 0.3, 0.0, 0.5],
            ),
            (
                "vinyl",
                [0.12, 28.0, 0.3, 0.0, 0.45],
                [0.2, 40.0, 0.3, 0.0, 0.45],
            ),
            (
                "metal",
                [0.35, 44.0, 0.42, 0.55, 0.6],
                [0.55, 70.0, 0.42, 0.55, 0.6],
            ),
            (
                "rubber",
                [0.05, 14.0, 0.35, 0.0, 0.5],
                [0.05, 14.0, 0.35, 0.0, 0.5],
            ),
            (
                "ink",
                [0.08, 20.0, 0.1, 0.0, 0.3],
                [0.08, 20.0, 0.1, 0.0, 0.3],
            ),
            (
                "glass",
                [0.7, 90.0, 0.15, 0.0, 0.3],
                [0.7, 90.0, 0.15, 0.0, 0.3],
            ),
            (
                "glow",
                [0.35, 60.0, 0.05, 0.0, 0.0],
                [0.35, 60.0, 0.05, 0.0, 0.0],
            ),
        ];
        for (name, low, high) in want {
            assert!(FINISHES.contains(&name));
            let at_low = Finish::new(name, 0.0).expect("a preset");
            assert_eq!(at_low.name, name);
            assert_eq!(values(at_low), low, "{name} at gloss 0");
            let at_high = values(Finish::new(name, 1.0).expect("a preset"));
            for (got, want) in at_high.iter().zip(high) {
                assert!((got - want).abs() < 1e-12, "{name} at gloss 1: {at_high:?}");
            }
        }
        assert_eq!(Finish::new("chrome", 0.5), None);
    }

    #[test]
    fn a_finish_from_values_holds_exactly_those_values() {
        let f = Finish::from_values("soft", 0.137, 31.25, 0.21, 0.05, 0.4);
        assert_eq!(
            (f.name, [f.specular, f.shininess, f.edge, f.metal, f.dark]),
            ("soft", [0.137, 31.25, 0.21, 0.05, 0.4])
        );
    }

    /// Felt has no highlight and darkens less at grazing angles than yarn
    /// and thread; thread has a faint highlight and yarn none. None is a
    /// preset name.
    #[test]
    fn felt_is_matte_and_thread_has_a_faint_highlight() {
        let (felt, thread, yarn) = (Finish::FELT, Finish::THREAD, Finish::YARN);
        assert_eq!(
            [felt.name, thread.name, yarn.name],
            ["felt", "thread", "yarn"]
        );
        assert_eq!((felt.specular, yarn.specular), (0.0, 0.0));
        assert_eq!((thread.specular, thread.shininess), (0.05, 24.0));
        assert!(felt.edge < yarn.edge && felt.edge < thread.edge);
        assert!(felt.dark < yarn.dark);
        for f in [felt, thread, yarn] {
            assert_eq!(f.metal, 0.0);
            assert!(!FINISHES.contains(&f.name));
        }
    }

    fn yarn_of(base: Rgb) -> Yarn {
        let tones = crate::model::YarnTones {
            base,
            mid: base,
            lit: base,
            gap: base,
            deep: base,
        };
        Yarn::plain(tones, crate::model::Columns::Wedges)
    }

    /// A material takes a yarn whose own plain colour is its base colour.
    #[test]
    fn a_material_is_knitted_in_a_yarn_of_its_own_colour() {
        let base = Rgb {
            r: 200,
            g: 90,
            b: 40,
        };
        let plain = Material::new("body", base, Finish::YARN, Emission::None);
        assert_eq!(plain.yarn, None);
        let knitted = plain.with_yarn(yarn_of(base));
        assert_eq!(knitted.yarn, Some(yarn_of(base)));
        assert_eq!(knitted.base, base);
    }

    #[test]
    #[should_panic(expected = "the yarn's own plain colour is the material's base colour")]
    fn a_yarn_of_another_colour_is_refused() {
        let base = Rgb {
            r: 200,
            g: 90,
            b: 40,
        };
        Material::new("body", base, Finish::YARN, Emission::None).with_yarn(yarn_of(Rgb {
            r: 0,
            g: 0,
            b: 0,
        }));
    }
}
