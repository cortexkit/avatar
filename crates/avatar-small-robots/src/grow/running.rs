//! Grown running gear: version 4's legs, feet, wheels, tracks and nozzles.
//!
//! The gear keeps the kind version 3 picks and its size, so that the robot
//! stands as high and as wide as it did, level on the ground, and takes
//! proportions of its own: legs that taper through their own widths with a
//! knee of their own, feet with their own profile, tyres, hubs and spokes,
//! track belts and wheels, nozzles and skirts.

use crate::grow::genes::Genes;
use crate::grow::limbs::Joint;

/// The grown proportions of the running gear. Every number is a multiple
/// of version 3's, unless it says otherwise.
#[derive(Clone, Debug)]
pub(crate) struct GearShape {
    /// A leg's width at the hip, the knee and the ankle.
    pub(crate) leg: [f64; 3],
    pub(crate) knee: Joint,
    /// A foot's width and height, and how round its corners are (0 to 1).
    pub(crate) foot: [f64; 3],
    /// A tyre's width, a hub's share of the wheel (0 to 1), how many more
    /// or fewer spokes or holes (-1 to 1) and their size.
    pub(crate) tyre: f64,
    pub(crate) hub: f64,
    pub(crate) spokes: f64,
    pub(crate) spoke: f64,
    /// The spacing of the tread on tyres and tracks.
    pub(crate) tread: f64,
    /// A track belt's corner, and the size of the wheels inside it.
    pub(crate) belt: [f64; 2],
    /// A nozzle's outlet width and length, and how far its skirt flares (0
    /// to 1).
    pub(crate) nozzle: [f64; 3],
    /// A spring's amplitude, and how many more or fewer turns (-1 to 1).
    pub(crate) coil: [f64; 2],
    /// A hose leg's width at the body and how many more or fewer ribs.
    pub(crate) hose: [f64; 2],
    /// A splayed leg's thigh and shin widths and the width of its pad.
    pub(crate) splay: [f64; 3],
    /// How much of a piston leg its cylinder covers (0 to 1) and how thick
    /// its rod is (a share of the cylinder).
    pub(crate) piston: [f64; 2],
    /// A wheel fork's thickness, and the width of a ball's band.
    pub(crate) fork: f64,
    pub(crate) band: f64,
    /// Each wheel's radius in a track, as a multiple of the others'.
    pub(crate) wheels: [f64; 4],
    /// A jet's flame: how wide and how long, as multiples.
    pub(crate) flame: [f64; 2],
}

impl GearShape {
    /// Reads the gear region: 0 to 2 the leg's widths, 3 to 5 the knee, 6
    /// to 8 the foot, 9 to 12 the tyre, hub, spoke count and spoke size, 13
    /// the tread, 14 and 15 the belt, 16 to 18 the nozzle, 19 and 20 the
    /// coil, 21 and 22 the hoses, 23 to 25 the splayed legs, 26 and 27 the
    /// piston, 28 the fork, 29 the band, 30 to 33 the track's wheels and 34
    /// and 35 the flame.
    pub(crate) fn read(g: Genes) -> Self {
        Self {
            leg: [
                g.lin(0, 0.8, 1.35),
                g.lin(1, 0.72, 1.2),
                g.lin(2, 0.68, 1.3),
            ],
            knee: Joint {
                size: g.lin(3, 0.75, 1.35),
                corner: g.lin(4, 0.5, 1.0),
                hub: g.lin(5, 0.2, 0.62),
            },
            foot: [g.lin(6, 0.8, 1.3), g.lin(7, 0.75, 1.3), g.unit(8)],
            tyre: g.lin(9, 0.78, 1.3),
            hub: g.lin(10, 0.36, 0.72),
            spokes: g.centred(11),
            spoke: g.lin(12, 0.7, 1.5),
            tread: g.lin(13, 0.75, 1.45),
            belt: [g.lin(14, 0.45, 1.0), g.lin(15, 0.8, 1.12)],
            nozzle: [g.lin(16, 0.75, 1.3), g.lin(17, 0.75, 1.4), g.unit(18)],
            coil: [g.lin(19, 0.75, 1.3), g.centred(20)],
            hose: [g.lin(21, 0.8, 1.35), g.centred(22)],
            splay: [
                g.lin(23, 0.8, 1.3),
                g.lin(24, 0.72, 1.2),
                g.lin(25, 0.75, 1.4),
            ],
            piston: [g.lin(26, 0.35, 0.72), g.lin(27, 0.32, 0.62)],
            fork: g.lin(28, 0.75, 1.4),
            band: g.lin(29, 0.6, 1.5),
            wheels: [30, 31, 32, 33].map(|i| g.lin(i, 0.82, 1.1)),
            flame: [g.lin(34, 0.7, 1.25), g.lin(35, 0.75, 1.3)],
        }
    }
}
