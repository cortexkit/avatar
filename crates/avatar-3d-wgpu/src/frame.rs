//! What one frame draws of a posed model, worked out on the CPU: the skin
//! matrices, each material's colour, emission and finish, which face
//! textures show, where the anchors are and the ground shadow.
//!
//! The renderer uploads these as they are, so every choice a frame makes
//! can be checked here without a GPU.

use avatar_3d::model::{
    talk_opening, talk_slot, Columns, Emission, Material, Model, TextureContent, STEP_LINE,
};
use avatar_3d::motion::math::{m_apply, m_mul, M4};
use avatar_3d::motion::Pose;
use avatar_3d::robot::LightKind;
use avatar_small_robots::Rgb;

use crate::colour::{dark_ratio, linear};

/// The blink amount from which the blinking face and stalk-eye textures
/// show instead of the open ones.
pub const BLINK_SHOWS: f64 = 0.5;

/// How much a status light shows its own colour, unlit, when the pose's
/// glow is 0. Glow raises it to 1, so the light never changes colour, only
/// how strongly it shines.
pub const LAMP_REST_EMISSION: f64 = 0.85;

/// The textures a frame shows in the face slots, as indices into
/// [`Model::textures`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Faces {
    /// The creature's face, in face slot 1 ([`avatar_3d::model::FACE`]):
    /// the face set's mood, blinking or not. On a robot, the head's face.
    pub head: Option<usize>,
    /// The left (−x) and right stalk eyes, in face slots 2 and 3, on a
    /// stalk robot.
    pub stalks: [Option<usize>; 2],
}

/// The face textures a pose shows: the pose's face set, and the blinking
/// pair when its blink is at least [`BLINK_SHOWS`], on the face and the
/// stalk eyes together.
pub fn faces(robot: &Model, pose: &Pose) -> Faces {
    let blinking = pose.blink >= BLINK_SHOWS;
    let find = |want: TextureContent| {
        robot
            .textures
            .iter()
            .position(|t| t.binding.content == want)
    };
    Faces {
        head: find(TextureContent::Face {
            mood: pose.face,
            blinking,
        }),
        stalks: [0, 1].map(|eye| {
            find(TextureContent::StalkEye {
                eye,
                mood: pose.face,
                blinking,
            })
        }),
    }
}

/// The talking face a pose asks for in place of its face: the one at the
/// opening nearest its speech level ([`avatar_3d::model::talk_opening`]),
/// blinking as [`faces`] blinks, as a texture slot
/// ([`avatar_3d::model::texture_slots`]); `None` at the mood's own mouth,
/// or on a model without a face. The talking faces in the slots are
/// those of whichever mood the host made resident, so a renderer shows
/// one only where it holds the pose's face set's.
pub fn talking_face(robot: &Model, pose: &Pose) -> Option<usize> {
    talk_slot(robot, talk_opening(pose.speech), pose.blink >= BLINK_SHOWS)
}
/// Each bone's skin matrix for a pose, `M_j · R_j⁻¹`: it carries a vertex
/// from its rest position to its posed position in model space.
pub fn skin_matrices(robot: &Model, pose: &Pose) -> Vec<M4> {
    robot
        .bones
        .iter()
        .zip(&pose.bones)
        .map(|(bone, m)| m_mul(m, &inverse(&bone.rest)))
        .collect()
}

/// The matrix that carries normals the way `m` carries points: the inverse
/// transpose of its upper 3 × 3, with no translation.
pub fn normal_matrix(m: &M4) -> M4 {
    let inv = inverse(m);
    let mut out = [0.0; 16];
    for c in 0..3 {
        for r in 0..3 {
            out[c * 4 + r] = inv[r * 4 + c];
        }
    }
    out[15] = 1.0;
    out
}

/// The inverse of an affine column-major matrix.
pub fn inverse(m: &M4) -> M4 {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let cof =
        |r0: usize, r1: usize, c0: usize, c1: usize| a(r0, c0) * a(r1, c1) - a(r0, c1) * a(r1, c0);
    // The adjugate of the upper 3 × 3, row by row.
    let adj = [
        [cof(1, 2, 1, 2), -cof(0, 2, 1, 2), cof(0, 1, 1, 2)],
        [-cof(1, 2, 0, 2), cof(0, 2, 0, 2), -cof(0, 1, 0, 2)],
        [cof(1, 2, 0, 1), -cof(0, 2, 0, 1), cof(0, 1, 0, 1)],
    ];
    let det = a(0, 0) * adj[0][0] + a(0, 1) * adj[1][0] + a(0, 2) * adj[2][0];
    let mut out = [0.0; 16];
    for r in 0..3 {
        for c in 0..3 {
            out[c * 4 + r] = adj[r][c] / det;
        }
    }
    for r in 0..3 {
        out[12 + r] = -(0..3).map(|k| out[k * 4 + r] * m[12 + k]).sum::<f64>();
    }
    out[15] = 1.0;
    out
}

/// A material's sRGB colour in a pose: a robot's status light's comes from
/// its status colour table, read with the pose's status (an LED with its
/// own slot's), `lit` and `rays`; every other material keeps its base
/// colour.
pub fn colour(robot: &Model, material: usize, pose: &Pose) -> Rgb {
    let m = &robot.materials[material];
    match (m.emission, &robot.robot) {
        (Emission::Status { light }, Some(ext)) => {
            let status = match ext.status.lights[light].kind {
                LightKind::Led { slot } => pose.leds[slot],
                _ => pose.status,
            };
            ext.status.colour(light, status, pose.lit, pose.rays)
        }
        _ => m.base,
    }
}

/// How much a material shows its own colour unlit in a pose: a status
/// light [`LAMP_REST_EMISSION`] raised toward 1 by the glow, then scaled by
/// the pose's lamp (dimmed in the asleep pose), a jet's flame the thrust,
/// anything else nothing.
pub fn emission(robot: &Model, material: usize, pose: &Pose) -> f64 {
    match robot.materials[material].emission {
        Emission::Status { .. } => {
            (LAMP_REST_EMISSION + (1.0 - LAMP_REST_EMISSION) * pose.glow.clamp(0.0, 1.0))
                * pose.lamp.clamp(0.0, 1.0)
        }
        Emission::Thrust => pose.thrust.clamp(0.0, 1.0),
        _ => 0.0,
    }
}

/// A material's values in a pose as the renderer uploads them, in the
/// order the shader reads them: its linear base colour and its emission
/// ([`colour`], [`emission`]), the ratio of its dark tone to that colour
/// and a 0, then its finish's specular, shininess, edge and metal, exactly
/// as the finish holds them.
pub fn material_lanes(robot: &Model, material: usize, pose: &Pose) -> [f64; 12] {
    let m = &robot.materials[material];
    let c = colour(robot, material, pose);
    let base = linear(c);
    let dark = dark_ratio(c, m.finish.dark);
    let f = m.finish;
    [
        base[0],
        base[1],
        base[2],
        emission(robot, material, pose),
        dark[0],
        dark[1],
        dark[2],
        0.0,
        f.specular,
        f.shininess,
        f.edge,
        f.metal,
    ]
}

/// The number of values [`pixel_lanes`] gives for one material.
pub const PIXEL_LANES: usize = 28;

/// A material's colours under the pixel finish as the renderer uploads
/// them, in the order the shader reads them: each direction's linear
/// colour and a 0, in the order of [`avatar_3d::mesh::Direction::ALL`],
/// then the outline's linear colour and the step lines' width in voxels,
/// [`STEP_LINE`]. All zeros for a material without per-direction colours.
/// They do not change with the pose: the pixel finish has no lighting or
/// glow.
pub fn pixel_lanes(material: &Material) -> [f64; PIXEL_LANES] {
    let mut out = [0.0; PIXEL_LANES];
    if let Some(set) = &material.directions {
        for (k, colour) in set.colours.iter().chain([&set.outline]).enumerate() {
            out[4 * k..4 * k + 3].copy_from_slice(&linear(*colour));
        }
        out[PIXEL_LANES - 1] = STEP_LINE;
    }
    out
}

/// The entries of four 32-bit words that [`yarn_words`] gives each
/// material ahead of the yarns' tones and row tables.
pub const YARN_HEADER: usize = 2;

/// The entries one yarn's tones take in [`yarn_words`]: its linear base,
/// mid, lit and gap colours and the ratio of its base's dark tone to it.
pub const YARN_TONES: usize = 5;

/// Every material's yarn as the shader's `yarns` buffer reads it, in
/// entries of four 32-bit words. First [`YARN_HEADER`] entries per
/// material, in material order: where its yarns' tones start, where its
/// row table starts, its row count and its full rounds' column count,
/// twice the front columns (0 for a flat circle's wedges); then its drift
/// as f32 bits and three zeros. A material without a yarn has zeros
/// there. Then each knitted material's yarns, [`YARN_TONES`] entries
/// each: its base, mid, lit and gap tones as linear colour, and the ratio
/// of the base's dark tone to it under the material's finish
/// ([`dark_ratio`]), each as f32 bits with a zero; then its row table,
/// four rows an entry, each row its yarn's index in the low 16 bits and
/// its decrease's divisor above. A model without a knitted material gets
/// a single entry of zeros, which no vertex reads, as the binding needs
/// one. The yarns do not change with the pose.
///
/// # Panics
///
/// When a material has more than 65,536 yarns, or more rows or columns
/// than u32 counts.
pub fn yarn_words(robot: &Model) -> Vec<[u32; 4]> {
    if robot.materials.iter().all(|m| m.yarn.is_none()) {
        return vec![[0; 4]];
    }
    let count = |n: usize| u32::try_from(n).expect("a yarn's sizes fit in u32");
    let mut out = vec![[0; 4]; YARN_HEADER * robot.materials.len()];
    for (i, material) in robot.materials.iter().enumerate() {
        let Some(yarn) = &material.yarn else {
            continue;
        };
        assert!(yarn.yarns.len() <= 1 << 16, "at most 65,536 yarns");
        let tones_at = count(out.len());
        for tones in &yarn.yarns {
            let dark = dark_ratio(tones.base, material.finish.dark);
            for colour in [tones.base, tones.mid, tones.lit, tones.gap]
                .map(linear)
                .into_iter()
                .chain([dark])
            {
                let [r, g, b] = colour.map(|v| (v as f32).to_bits());
                out.push([r, g, b, 0]);
            }
        }
        let rows_at = count(out.len());
        for four in yarn.rows.chunks(4) {
            let mut entry = [0; 4];
            for (word, row) in entry.iter_mut().zip(four) {
                *word = count(row.yarn) | row.decrease.divisor() << 16;
            }
            out.push(entry);
        }
        let (columns, drift) = match yarn.columns {
            Columns::Rounds { front, drift } => {
                (front.checked_mul(2).expect("the columns fit in u32"), drift)
            }
            Columns::Wedges => (0, 0.0),
        };
        out[YARN_HEADER * i] = [tones_at, rows_at, count(yarn.rows.len()), columns];
        out[YARN_HEADER * i + 1] = [(drift as f32).to_bits(), 0, 0, 0];
    }
    out
}

/// An anchor's position in a pose, in model space: a bone's anchor follows
/// its bone, `M_b · R_b⁻¹ · (joint + offset)`, and `ground` stays at its
/// offset whatever the root does.
pub fn anchor(robot: &Model, pose: &Pose, name: &str) -> Option<[f64; 3]> {
    let a = robot.anchor(name)?;
    let Some(b) = a.bone else {
        return Some(a.offset);
    };
    let bone = &robot.bones[b];
    let rest = [0, 1, 2].map(|k| bone.joint[k] + a.offset[k]);
    let skin = m_mul(&pose.bones[b], &inverse(&bone.rest));
    Some(m_apply(&skin, rest))
}

/// The ground shadow: a soft disc on the floor under a robot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// The disc's centre, on the floor.
    pub centre: [f64; 3],
    /// Its half extents along x and z.
    pub radii: [f64; 2],
    /// Its opacity at the centre.
    pub opacity: f64,
}

/// The ground shadow of a model in a pose. At rest it is an ellipse under
/// the middle of the rest bounds, 0.42 of their width across and at least
/// 0.5 of their depth deep (and never under 0.6 of its own width), at
/// opacity 0.26, or 0.16 under a robot's hover gear, which floats above
/// its shadow. When the root rises to height `h` above its rest height,
/// with `k = h / (h + height / 2)`, where `height` is the model's rest
/// height ([`avatar_3d::motion::Motion::height`]), the disc shrinks by
/// `1 − k/2` and fades by `1 − 0.8 k`.
pub fn shadow(robot: &Model, pose: &Pose) -> Shadow {
    shadow_within(robot, pose, &rest_bounds(robot))
}

/// The corners of the box holding every part's mesh at rest, lowest and
/// highest, which [`shadow`] places the shadow by. The box never changes
/// with the pose, so a renderer works it out once per robot and passes it
/// to [`shadow_within`].
pub fn rest_bounds(robot: &Model) -> [[f64; 3]; 2] {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in robot.parts.iter().flat_map(|p| p.mesh.positions.iter()) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    [lo, hi]
}

/// [`shadow`] with the robot's rest bounds given, as [`rest_bounds`]
/// returns them.
pub fn shadow_within(robot: &Model, pose: &Pose, bounds: &[[f64; 3]; 2]) -> Shadow {
    let [lo, hi] = *bounds;
    let rx = 0.42 * (hi[0] - lo[0]);
    let rz = (0.5 * (hi[2] - lo[2])).max(0.6 * rx);
    let root = robot.bone("root").expect("every model has a root bone");
    let h = (pose.bones[root][13] - robot.bones[root].joint[1]).max(0.0);
    let height = robot.motion.height.max(1e-9);
    let k = h / (h + 0.5 * height);
    let scale = 1.0 - 0.5 * k;
    let hovers = robot.robot.as_ref().is_some_and(|r| r.gear.hover);
    let base = if hovers { 0.16 } else { 0.26 };
    Shadow {
        centre: [
            0.5 * (lo[0] + hi[0]) + pose.bones[root][12] - robot.bones[root].joint[0],
            0.0,
            0.5 * (lo[2] + hi[2]) + pose.bones[root][14] - robot.bones[root].joint[2],
        ],
        radii: [rx * scale, rz * scale],
        opacity: base * (1.0 - 0.8 * k),
    }
}

#[cfg(test)]
mod tests {
    use avatar_3d::model::{BuildOptions, Finish};
    use avatar_3d::motion::{Actor, Rest, ASLEEP_LAMP};
    use avatar_3d::robot::build_with;
    use avatar_small_robots::{Mood, GENOME_LEN};

    use super::*;

    /// A finish a builder makes from its own values reaches the renderer's
    /// material lanes as exactly those values, beside the colour it shades.
    #[test]
    fn a_finish_from_values_is_drawn_with_those_values() {
        let mut robot = build_with(&[3; GENOME_LEN], BuildOptions::untextured());
        let i = robot
            .materials
            .iter()
            .position(|m| m.emission == Emission::None)
            .expect("a material that does not glow");
        let finish = Finish::from_values("soft", 0.137, 31.25, 0.21, 0.05, 0.4);
        robot.materials[i].finish = finish;
        let pose = Actor::new(&robot, Mood::Neutral).evaluate(0.0);
        let lanes = material_lanes(&robot, i, &pose);
        assert_eq!(lanes[8..], [0.137, 31.25, 0.21, 0.05]);
        let base = robot.materials[i].base;
        assert_eq!(lanes[4..7], dark_ratio(base, 0.4));
        assert_eq!(lanes[..3], linear(base));
        assert_eq!(lanes[3], 0.0);
    }

    /// A material's pixel-finish colours reach the renderer as each
    /// direction's linear colour in the order of the directions, then the
    /// outline's with the step lines' width; a material without them gives
    /// zeros.
    #[test]
    fn the_pixel_colours_are_uploaded_in_direction_order() {
        use avatar_3d::mesh::Direction;
        use avatar_3d::model::{DirectionColours, Material};

        let rgb = |r, g, b| Rgb { r, g, b };
        let (front, surface, outline) = (rgb(250, 10, 10), rgb(40, 160, 90), rgb(20, 30, 25));
        let set = DirectionColours::stepped(front, surface, outline);
        let finish = Finish::new("vinyl", 0.0).expect("a preset");
        let plain = Material::new("body", front, finish, Emission::None);
        assert_eq!(pixel_lanes(&plain), [0.0; PIXEL_LANES]);
        let lanes = pixel_lanes(&plain.with_directions(set));
        for (k, d) in Direction::ALL.into_iter().enumerate() {
            assert_eq!(lanes[4 * k..4 * k + 3], linear(set.colour(d)), "{d:?}");
            assert_eq!(lanes[4 * k + 3], 0.0);
        }
        assert_eq!(lanes[..3], linear(front));
        assert_eq!(lanes[24..27], linear(outline));
        assert_eq!(lanes[27], STEP_LINE);
    }

    /// The yarns reach the renderer as documented: a header per material,
    /// zeros for one without a yarn; each yarn's tones in linear colour
    /// with the dark tone's ratio under the material's finish; the row
    /// table four rows an entry; the full round's columns and the drift.
    /// A model without yarns gets one zero entry.
    #[test]
    fn the_yarns_are_uploaded_as_the_shader_reads_them() {
        use avatar_3d::model::{Columns, Decrease, KnitRow, Yarn, YarnTones};

        let mut robot = build_with(&[3; GENOME_LEN], BuildOptions::untextured());
        assert_eq!(yarn_words(&robot), [[0; 4]]);
        let i = robot
            .materials
            .iter()
            .position(|m| m.emission == Emission::None)
            .expect("a material that does not glow");
        let rgb = |r, g, b| Rgb { r, g, b };
        let own = YarnTones {
            base: robot.materials[i].base,
            mid: rgb(10, 20, 30),
            lit: rgb(40, 50, 60),
            gap: rgb(70, 80, 90),
            deep: rgb(1, 2, 3),
        };
        let stripe = YarnTones {
            base: rgb(200, 100, 0),
            ..own
        };
        let row = |yarn, decrease| KnitRow { yarn, decrease };
        let rows = vec![
            row(0, Decrease::Quartered),
            row(0, Decrease::Halved),
            row(1, Decrease::None),
            row(0, Decrease::None),
            row(1, Decrease::Halved),
        ];
        let columns = Columns::Rounds {
            front: 9,
            drift: 0.25,
        };
        let yarn = Yarn::new(vec![own, stripe], rows, columns);
        robot.materials[i] = robot.materials[i].clone().with_yarn(yarn);
        let words = yarn_words(&robot);
        let header = YARN_HEADER * robot.materials.len();
        let tones_at = header;
        let rows_at = header + 2 * YARN_TONES;
        assert_eq!(words.len(), rows_at + 2);
        for (k, entry) in words[..header].iter().enumerate() {
            if k / YARN_HEADER != i {
                assert_eq!(*entry, [0; 4], "a material without a yarn");
            }
        }
        assert_eq!(
            words[YARN_HEADER * i],
            [tones_at as u32, rows_at as u32, 5, 18]
        );
        assert_eq!(words[YARN_HEADER * i + 1], [0.25_f32.to_bits(), 0, 0, 0]);
        let colour = |entry: [u32; 4]| {
            assert_eq!(entry[3], 0);
            [0, 1, 2].map(|k| f64::from(f32::from_bits(entry[k])))
        };
        let f32_of = |c: [f64; 3]| c.map(|v| f64::from(v as f32));
        let dark = robot.materials[i].finish.dark;
        for (k, tones) in [own, stripe].iter().enumerate() {
            let at = tones_at + k * YARN_TONES;
            for (j, c) in [tones.base, tones.mid, tones.lit, tones.gap]
                .into_iter()
                .enumerate()
            {
                assert_eq!(
                    colour(words[at + j]),
                    f32_of(linear(c)),
                    "yarn {k} tone {j}"
                );
            }
            assert_eq!(colour(words[at + 4]), f32_of(dark_ratio(tones.base, dark)));
        }
        // The own yarn's plain colour and dark ratio are the material's
        // own lanes, bit for bit.
        let pose = Actor::new(&robot, Mood::Neutral).evaluate(0.0);
        let lanes = material_lanes(&robot, i, &pose);
        assert_eq!(
            colour(words[tones_at]),
            f32_of([lanes[0], lanes[1], lanes[2]])
        );
        assert_eq!(
            colour(words[tones_at + 4]),
            f32_of([lanes[4], lanes[5], lanes[6]])
        );
        assert_eq!(words[rows_at], [4 << 16, 2 << 16, 1 | 1 << 16, 1 << 16]);
        assert_eq!(words[rows_at + 1], [1 | 2 << 16, 0, 0, 0]);

        let yarn = Yarn::plain(own, Columns::Wedges);
        robot.materials[i] = robot.materials[i].clone().with_yarn(yarn);
        let words = yarn_words(&robot);
        assert_eq!(words[YARN_HEADER * i][2..], [1, 0]);
    }

    #[test]
    fn the_lamp_dims_the_status_lights_alone() {
        let robot = (0..=u8::MAX)
            .map(|b| build_with(&[b; GENOME_LEN], BuildOptions::untextured()))
            .find(|r| {
                r.materials
                    .iter()
                    .any(|m| matches!(m.emission, Emission::Status { .. }))
            })
            .expect("a robot with a status light");
        let mut actor = Actor::new(&robot, Mood::Neutral).without_idle();
        let awake = actor.evaluate(0.0);
        actor.settle_instantly(1.0, Rest::Asleep);
        let asleep = actor.evaluate(1.0);
        assert_eq!(awake.lamp, 1.0);
        assert_eq!(asleep.lamp, ASLEEP_LAMP);
        for (i, m) in robot.materials.iter().enumerate() {
            let (open, dim) = (emission(&robot, i, &awake), emission(&robot, i, &asleep));
            match m.emission {
                Emission::Status { .. } => {
                    assert_eq!(open, LAMP_REST_EMISSION, "{}", m.name);
                    assert_eq!(dim, LAMP_REST_EMISSION * ASLEEP_LAMP, "{}", m.name);
                }
                // The jet follows the thrust, which the asleep pose turns
                // down by its own rule.
                Emission::Thrust => {}
                _ => assert_eq!((open, dim), (0.0, 0.0), "{}", m.name),
            }
        }
    }
}
