//! The tones a plane can have.

/// Which scale a tone lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    /// The body colour: 0 is the lit side, 1 is the body colour and 4 is
    /// the deepest shade. For the few bodies that are too dark or too light
    /// for the scale, the scale moves just enough.
    Fur,
    /// The marking: 0 lit to 4 dark.
    Mark,
    /// The pale parts, such as a belly or a muzzle: 0 to 2.
    Pale,
    /// Beaks, combs and the feet of birds: 0 to 3.
    Beak,
    /// Nearly black: 0 for eyes, noses and hooves, 1 for the inside of an
    /// ear and the lit half of the laptop.
    Ink,
    /// The light in an eye.
    Light,
    /// A blush on a cheek at 0, deeper tones for combs and wattles at 1 and 2.
    Blush,
}

/// A place on a scale. The step is a fraction, because the light of each
/// plane comes from the genome.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub scale: Scale,
    pub step: f64,
}
