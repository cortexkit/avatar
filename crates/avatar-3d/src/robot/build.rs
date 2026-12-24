//! The builder: one pass over the layout that makes every part, bone and
//! texture.

use avatar_small_robots::layout::{Frame, Layout};
use avatar_small_robots::{Creature, Mood, GENOME_LEN};

use super::depth::Depth;
use super::grown::shapes::{set_roundness, ROUNDNESS};
use super::materials::Materials;
use super::solids::{from_drawing, Affine, V3};
use super::{fittings, gear, grown, hulls, limbs, rigging, skeleton, textures};
use super::{GearInfo, RobotExtension, RobotPart, UNIT};
use crate::mesh::Mesh;
use crate::model::{
    BuildOptions, GroundShadow, Model, Part, Skin, TextureContent, BORDER_SHARE, FACE,
};

/// How a new part follows the skeleton.
pub(super) enum SkinSpec {
    Rigid(usize),
    /// Joint indices and weights for each vertex, in vertex order.
    Skinned(Vec<[u32; 4]>, Vec<[f64; 4]>),
}

/// A part before its mesh is scaled to model units.
pub(super) struct NewPart {
    pub name: String,
    pub entry: (&'static str, &'static str),
    pub role: &'static str,
    pub class: &'static str,
    pub frame: Frame,
    pub placement: [f64; 2],
    pub material: usize,
    /// In robot space: robot units, +y up, the floor at 0.
    pub mesh: Mesh,
    pub skin: SkinSpec,
}

pub(super) struct Builder<'a> {
    pub creature: &'a Creature,
    pub layout: &'a Layout,
    pub depth: Depth,
    pub mats: Materials<'a>,
    pub parts: Vec<Part>,
    /// The robot-only fields of each part, in the order of `parts`.
    pub robot_parts: Vec<RobotPart>,
    /// Name, parent and joint in robot space.
    pub bones: Vec<(String, Option<usize>, V3)>,
    /// Half the depth of each hull's solid, for placing fittings on it.
    pub head_half_depth: f64,
    /// Whether the chest fitting is drawn straight onto its hull, among the
    /// hull's marks, and is no part of its own. Only from version 4 on.
    pub chest_painted: bool,
    /// The depth of each arm's shoulder and how much the arm leans forward
    /// for a unit it hangs down, left then right, where the builder chose
    /// them; an arm without them hangs as the genome's [`Depth`] says.
    pub arm_places: [Option<[f64; 2]>; 2],
    pub chassis_half_depth: Option<f64>,
}

impl<'a> Builder<'a> {
    /// The ground offset of a 2D frame at rest: the frame's y plus this is
    /// the ground y.
    pub fn oy(&self, frame: Frame) -> f64 {
        let rise = self.layout.rise;
        match frame {
            Frame::Ground => 0.0,
            Frame::UpperBody => -rise,
            _ => self.layout.head.origin[1] - rise,
        }
    }

    /// How far a 2D frame's x = 0 is to the side of the robot's middle: 0,
    /// but for the head's over a lopsided chassis.
    pub fn ox(&self, frame: Frame) -> f64 {
        match frame {
            Frame::Head => self.layout.head.origin[0],
            _ => 0.0,
        }
    }

    /// A point of a 2D frame, at depth `z`, in robot space.
    pub fn at(&self, frame: Frame, [x, y]: [f64; 2], z: f64) -> V3 {
        [x + self.ox(frame), -(y + self.oy(frame)), z].map(|v| v + 0.0)
    }

    /// The map from a 2D frame, read as (x, y down, z), to robot space.
    pub fn drawing(&self, frame: Frame) -> Affine {
        let mut map = from_drawing(self.oy(frame));
        map.t[0] = self.ox(frame);
        map
    }

    /// Adds a bone and returns its index.
    pub fn bone(&mut self, name: impl Into<String>, parent: Option<usize>, joint: V3) -> usize {
        self.bones.push((name.into(), parent, joint));
        self.bones.len() - 1
    }

    /// The index of a bone added earlier.
    pub fn find(&self, name: &str) -> usize {
        self.bones
            .iter()
            .position(|b| b.0 == name)
            .unwrap_or_else(|| panic!("bone {name} is added before its parts"))
    }

    /// The half depth of the hull a fitting in `frame` sits on.
    pub fn body_half_depth(&self) -> f64 {
        self.chassis_half_depth.unwrap_or(self.head_half_depth)
    }

    /// Scales a part to model units and adds it; returns its index.
    pub fn add(&mut self, p: NewPart) -> usize {
        let mut mesh = p.mesh;
        for v in &mut mesh.positions {
            *v = v.map(|c| c * UNIT + 0.0);
        }
        let skin = match p.skin {
            SkinSpec::Rigid(bone) => Skin::Rigid { bone },
            SkinSpec::Skinned(joints, weights) => Skin::Skinned { joints, weights },
        };
        self.parts.push(Part::new(p.name, p.material, mesh, skin));
        self.robot_parts.push(RobotPart {
            entry: p.entry,
            role: p.role,
            class: p.class,
            frame: p.frame,
            placement: p.placement,
        });
        self.parts.len() - 1
    }

    /// Adds a rigid part.
    #[allow(clippy::too_many_arguments)]
    pub fn rigid(
        &mut self,
        name: impl Into<String>,
        entry: (&'static str, &'static str),
        role: &'static str,
        class: &'static str,
        frame: Frame,
        placement: [f64; 2],
        material: usize,
        bone: usize,
        mesh: Mesh,
    ) -> usize {
        self.add(NewPart {
            name: name.into(),
            entry,
            role,
            class,
            frame,
            placement,
            material,
            mesh,
            skin: SkinSpec::Rigid(bone),
        })
    }
}

/// The most triangles a grown robot may have before its round parts are
/// made less round ([`ROUNDNESS`]).
const MOST_TRIANGLES: usize = 12_000;

/// Every part and bone of a robot, and which of the parts touch the floor.
fn parts<'a>(
    creature: &'a Creature,
    layout: &'a Layout,
    depth: Depth,
) -> (Builder<'a>, Vec<usize>) {
    super::solids::take_stand_ins();
    let mut b = Builder {
        creature,
        layout,
        depth,
        mats: Materials::new(&layout.palette, layout.mood(Mood::Neutral), depth.gloss),
        parts: Vec::new(),
        robot_parts: Vec::new(),
        bones: Vec::new(),
        head_half_depth: 0.0,
        chest_painted: false,
        arm_places: [None; 2],
        chassis_half_depth: None,
    };
    skeleton::trunk(&mut b);
    hulls::build(&mut b);
    let grounded = if let Some(g) = &layout.grown {
        grown::fittings::waist(&mut b);
        grown::fittings::neck(&mut b, g);
        fittings::stalks(&mut b);
        grown::fittings::masts(&mut b, g);
        grown::fittings::sides(&mut b, g);
        grown::limbs::arms(&mut b, g);
        grown::fittings::chest(&mut b);
        grown::fittings::back(&mut b, g);
        grown::gear::build(&mut b, g)
    } else {
        fittings::joints(&mut b);
        fittings::stalks(&mut b);
        fittings::masts(&mut b);
        fittings::sides(&mut b);
        limbs::arms(&mut b);
        fittings::chest(&mut b);
        fittings::back(&mut b);
        gear::build(&mut b)
    };
    (b, grounded)
}

/// Builds a robot from `creature`, the 2D robot `genome` describes at the
/// version asked for; see [`super::build_at`]. `blocked_waits` is whether
/// that version draws Blocked as worried waiting rather than anger, which
/// changes the blocked reaction and loop.
pub(super) fn robot(
    creature: &Creature,
    genome: &[u8; GENOME_LEN],
    blocked_waits: bool,
    options: BuildOptions,
) -> Model {
    let layout = Layout::new(creature);
    let depth = Depth::new(genome);
    let (b, grounded) = if layout.grown.is_some() {
        // As round as the robot's triangles allow.
        ROUNDNESS
            .into_iter()
            .find_map(|stray| {
                set_roundness(stray);
                let made = parts(creature, &layout, depth);
                let triangles = made.0.parts.iter().map(|p| p.mesh.triangles.len());
                let last = stray == ROUNDNESS[ROUNDNESS.len() - 1];
                (last || triangles.sum::<usize>() <= MOST_TRIANGLES).then_some(made)
            })
            .expect("the last roundness is taken whatever comes of it")
    } else {
        parts(creature, &layout, depth)
    };
    let anchors = skeleton::anchors(&b);
    let textures = textures::build(&b, options);
    let bones = skeleton::finish(&b.bones);
    let motion = rigging::motion(&b, genome, blocked_waits, &bones);
    let status = b.mats.table();
    let stand_ins = super::solids::take_stand_ins();
    let mut parts = b.parts;
    // A face texture's part shows it in the slot its content names: the
    // head's face in the face slot, each stalk eye in its own.
    for t in &textures {
        let slot = match t.binding.content {
            TextureContent::Face { .. } => FACE,
            TextureContent::StalkEye { eye, .. } => FACE + 1 + eye as u32,
            _ => continue,
        };
        parts[t.binding.part].face_slot = slot;
    }
    let mut model = Model::new(
        parts,
        b.mats.list,
        bones,
        anchors,
        grounded,
        textures,
        motion,
    );
    model.border = Some(BORDER_SHARE * UNIT * layout.line_width);
    model.ground_shadow = Some(GroundShadow::new(layout.ground_shadow, UNIT, [0.0; 2]));
    model.robot = Some(RobotExtension {
        depth,
        parts: b.robot_parts,
        status,
        gear: GearInfo {
            kind: layout.gear.kind,
            hover: layout.gear.hover,
        },
        stand_ins,
    });
    model
}
