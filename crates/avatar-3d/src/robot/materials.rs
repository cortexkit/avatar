//! The robots' materials: the 2D colours with the preset finishes, and the
//! status colour table.

use avatar_small_robots::layout::{Material as Paint, MoodLayout, PaletteLayout, Status};
use avatar_small_robots::Rgb;

use crate::model::{Emission, Finish, Material};

/// Which 2D rule a status light's colour follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LightKind {
    /// Ball and arrow tips, the dish lamp and the chest light: the status
    /// colour.
    Lamp,
    /// The bulb: the status colour when `lit`, else a pale tint of it.
    Bulb,
    /// The beacon dome: the status colour when `rays`, else glass tinted by
    /// it.
    Beacon,
    /// A chest LED, coloured by one of the pose's four LED statuses.
    Led {
        /// Which of the four LED outputs it shows.
        slot: usize,
    },
}

/// One status-painted material and every colour it can show.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct StatusLight {
    /// Index into [`crate::model::Model::materials`].
    pub material: usize,
    /// The 2D rule it follows.
    pub kind: LightKind,
    /// The sRGB colour for each status (in [`Status::ALL`] order), `lit`
    /// flag and `rays` flag: `colours[status][lit][rays]`. An LED reads its
    /// own slot's status.
    pub colours: [[[Rgb; 2]; 2]; 7],
}

/// The status colours, resolved once so a renderer only looks them up.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct StatusTable {
    /// Each status-painted material.
    pub lights: Vec<StatusLight>,
    /// The LED colour for each status, in [`Status::ALL`] order.
    pub leds: [Rgb; 7],
}

impl StatusTable {
    /// The colour of light `light` for a status and the two flags.
    pub fn colour(&self, light: usize, status: Status, lit: bool, rays: bool) -> Rgb {
        self.lights[light].colours[status_index(status)][usize::from(lit)][usize::from(rays)]
    }
}

/// A status's index in its declaration order, which [`Status::ALL`] follows.
pub(super) fn status_index(status: Status) -> usize {
    Status::ALL
        .iter()
        .position(|s| *s == status)
        .expect("every status is in Status::ALL")
}

/// Collects a robot's materials, one per name.
pub(super) struct Materials<'a> {
    palette: &'a PaletteLayout,
    neutral: &'a MoodLayout,
    gloss: f64,
    pub list: Vec<Material>,
    pub lights: Vec<StatusLight>,
}

impl<'a> Materials<'a> {
    pub fn new(palette: &'a PaletteLayout, neutral: &'a MoodLayout, gloss: f64) -> Self {
        Self {
            palette,
            neutral,
            gloss,
            list: Vec::new(),
            lights: Vec::new(),
        }
    }

    fn add(
        &mut self,
        name: &'static str,
        base: Rgb,
        finish: &str,
        emission: Emission,
        ink: Option<Rgb>,
    ) -> usize {
        if let Some(i) = self.list.iter().position(|m| m.name == name) {
            return i;
        }
        let finish = Finish::new(finish, self.gloss).expect("finish names come from FINISHES");
        let mut material = Material::new(name, base, finish, emission);
        material.ink = ink;
        self.list.push(material);
        self.list.len() - 1
    }

    /// Adds a material that gives no light, in the colour of the palette's
    /// `paint`, with the line the 2D strokes round a piece of it.
    fn plain(&mut self, name: &'static str, paint: Paint, finish: &str) -> usize {
        self.add(name, paint.base, finish, Emission::None, Some(paint.line))
    }

    /// The body paint.
    pub fn paint(&mut self) -> usize {
        self.plain("paint", self.palette.paint, "paint")
    }

    /// The limb and fitting metal, with the finish its kind selects.
    pub fn metal(&mut self) -> usize {
        let finish = metal_finish(self.palette.metal_kind);
        self.plain("metal", self.palette.metal, finish)
    }

    /// The metal's dark tone, which the 2D fills a track belt with.
    pub fn metal_dark(&mut self) -> usize {
        let finish = metal_finish(self.palette.metal_kind);
        let metal = self.palette.metal;
        self.add(
            "metal-dark",
            metal.dark,
            finish,
            Emission::None,
            Some(metal.line),
        )
    }

    /// Dark glass, unlit. The 2D sets it in metal, whose line runs round
    /// both.
    pub fn glass(&mut self) -> usize {
        let line = self.palette.metal.line;
        self.add(
            "glass",
            self.palette.glass,
            "glass",
            Emission::None,
            Some(line),
        )
    }

    /// The secondary paint.
    pub fn accent(&mut self) -> usize {
        self.plain("accent", self.palette.accent, "vinyl")
    }

    /// Rubber.
    pub fn rubber(&mut self) -> usize {
        self.plain("rubber", self.palette.rubber, "rubber")
    }

    /// The magnet hand's red.
    pub fn magnet(&mut self) -> usize {
        self.plain("magnet", self.palette.magnet, "paint")
    }

    /// The magnet hand's pole tips.
    pub fn magnet_tip(&mut self) -> usize {
        self.plain("magnet-tip", self.palette.magnet_tip, "metal")
    }

    /// White grille and dial paint. The 2D strokes a dial with the metal's
    /// line.
    pub fn white(&mut self) -> usize {
        let line = self.palette.metal.line;
        self.add(
            "white",
            self.palette.white,
            "paint",
            Emission::None,
            Some(line),
        )
    }

    /// The hazard plate's yellow and its line, the colours the 2D chest
    /// draws.
    pub fn hazard(&mut self) -> usize {
        let rgb = |r, g, b| Rgb { r, g, b };
        self.add(
            "hazard",
            rgb(0xf6, 0xc5, 0x31),
            "paint",
            Emission::None,
            Some(rgb(0x2a, 0x26, 0x2d)),
        )
    }

    /// A material of another fitting's 2D colour: the arms' or the hose
    /// legs', with the line the 2D strokes round it, or a gauge's needle,
    /// which the 2D draws with no line round it. Its finish follows the
    /// palette material it matches.
    pub fn named(&mut self, name: &'static str, base: Rgb, line: Option<Rgb>) -> usize {
        let p = self.palette;
        let finish = if base == p.metal.base {
            metal_finish(p.metal_kind)
        } else if base == p.rubber.base {
            "rubber"
        } else if base == p.accent.base {
            "vinyl"
        } else {
            "paint"
        };
        self.add(name, base, finish, Emission::None, line)
    }

    /// The jet flame, in the glow colour. The 2D draws no line round it.
    pub fn flame(&mut self) -> usize {
        self.add("flame", self.palette.glow, "glow", Emission::Thrust, None)
    }

    /// A status-painted material of the given kind. The 2D strokes every
    /// light with the metal's line, whatever the light shows.
    pub fn light(&mut self, name: &'static str, kind: LightKind) -> usize {
        if let Some(i) = self.list.iter().position(|m| m.name == name) {
            return i;
        }
        let p = self.palette;
        let colours: [[[Rgb; 2]; 2]; 7] = Status::ALL.map(|status| {
            let c = p.status(status);
            [false, true].map(|lit| {
                [false, true].map(|rays| match kind {
                    LightKind::Lamp | LightKind::Led { .. } => c.status,
                    LightKind::Bulb => c.bulb[usize::from(lit)],
                    LightKind::Beacon => c.beacon[usize::from(rays)],
                })
            })
        });
        let light = self.lights.len();
        let n = self.neutral;
        let status = match kind {
            LightKind::Led { slot } => n.leds[slot],
            _ => n.status,
        };
        let base = colours[status_index(status)][usize::from(n.lit)][usize::from(n.rays)];
        let line = Some(p.metal.line);
        let material = self.add(name, base, "glow", Emission::Status { light }, line);
        self.lights.push(StatusLight {
            material,
            kind,
            colours,
        });
        material
    }

    pub fn table(&self) -> StatusTable {
        StatusTable {
            lights: self.lights.clone(),
            leds: Status::ALL.map(|s| self.palette.status(s).status),
        }
    }
}

/// The finish a metal kind selects; the mapping table's finish entries.
pub(super) fn metal_finish(kind: &str) -> &'static str {
    match kind {
        "enamel" => "paint",
        _ => "metal",
    }
}
