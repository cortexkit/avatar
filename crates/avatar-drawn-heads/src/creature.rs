//! A whole head: every part decoded from the genome, posed in each mood and
//! placed in the 240-unit frame.

use avatar_svg::wild::tog::TogColour;
use avatar_svg::wild::GENOME_LEN;
use avatar_svg::Mood;

use crate::beard::{beard_kind_of, make_beard, Beard, BeardInputs};
use crate::face::{
    make_brows, make_eyes, make_mouth, make_nose, nose_marks, Brows, Eyes, Mouth, Nose,
};
use crate::genes::Genes;
use crate::geom::{
    box_of, clamp, join_box, lerp, matrix_of, min, pad_box, sample, through, BoxF, Pt,
};
use crate::grow::ears::{grow_ears, grow_shapes};
use crate::grow::face::NoseGrow;
use crate::grow::gaps::close_gaps;
use crate::grow::lopsided::{floor, stray, Lopsided};
use crate::grow::marks::grow_marks;
use crate::grow::Grow;
use crate::hair::{make_hair, Hair, HairInputs};
use crate::head::{
    layout_face, make_ears, make_head, make_neck, Ears, FaceLayout, FaceShift, Head, Neck,
};
use crate::mood::{
    head_ops, make_marks, make_temper, pose_of, Marks, Pose, Temper, Version, MOODS,
};
use crate::palette::{build_palette, Palette};

/// Where a head stands in the frame: moved by (`x`, `y`) and scaled by `s`.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub s: f64,
    pub x: f64,
    pub y: f64,
    /// Whether the width, not the height, limits the scale.
    pub wide: bool,
}

/// Everything one genome decodes to.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Creature {
    pub palette: Palette,
    pub head: Head,
    pub face: FaceLayout,
    pub eyes: Eyes,
    pub brows: Brows,
    pub nose: Nose,
    pub mouth: Mouth,
    pub ears: Ears,
    pub neck: Option<Neck>,
    pub hair: Hair,
    pub beard: Beard,
    pub marks: Marks,
    pub temper: Temper,
    /// How far the head's tip in each mood is cut back to fit the frame.
    pub trim: f64,
    /// Everything that moves with the head, as points, for measuring.
    pub reach: Vec<Pt>,
    /// The head posed in each mood, in [`MOODS`] order.
    pub poses: Vec<Pose>,
    pub fit: Fit,
}

impl Creature {
    pub fn pose(&self, mood: Mood) -> &Pose {
        &self.poses[MOODS
            .iter()
            .position(|&m| m == mood)
            .expect("every mood is posed")]
    }
}

/// Decodes a stored genome into the head it draws, as version 1 draws it: in
/// today's colours, whatever bytes 16,000 to 16,002 hold.
pub fn decode(bytes: &[u8; GENOME_LEN]) -> Creature {
    decode_in(bytes, None, Version::V1)
}

/// Decodes a stored genome into the head it draws, in the TOG colours `tog`
/// when it is set and in today's colours when it is `None`, posed in the
/// moods of `version`. The colours can change more than colour: a head
/// whose recipe is the dark one trades a sparse hair style for a fuller
/// one, so the TOG colours can change the hair, and the parts fitted to it,
/// as well.
pub(crate) fn decode_in(
    bytes: &[u8; GENOME_LEN],
    tog: Option<TogColour>,
    version: Version,
) -> Creature {
    let g = Genes::new(bytes);
    let palette = build_palette(&g, tog);
    let mut c = if version == Version::V4 {
        // Version 4 grows the head version 3 draws. Where version 3 decides
        // a part's kind or count from its measures (whether a moustache has
        // room for body, how many lines fit on the forehead), the grown head
        // takes the decision from the version 3 head, so that it stays the
        // same individual.
        let like = parts(&g, palette.clone(), None, None);
        let gr = Grow::new(bytes);
        let mut c = parts(&g, palette, Some(&gr), Some(&like));
        bend(&mut c, &gr);
        close_gaps(&mut c.hair.front);
        close_gaps(&mut c.hair.back);
        c.marks.grown = Some(grow_marks(&gr, &c));
        c
    } else {
        parts(&g, palette, None, None)
    };
    // A head too wide for the frame when it tips is tipped less, down to
    // about half as far, before it is drawn smaller.
    let mut pass = 0;
    loop {
        c.poses = MOODS
            .iter()
            .map(|&m| pose_of(&c.temper, &c.eyes, &c.mouth, c.trim, m, version))
            .collect();
        c.fit = fit(&c);
        if c.fit.s >= 0.999 || !c.fit.wide || c.trim <= 0.5 || pass >= 6 {
            break;
        }
        c.trim *= 0.86;
        pass += 1;
    }
    c
}

/// Every part of a head, not yet posed or fitted: as version 3 builds it
/// when `gr` is `None`, and grown by version 4's genes when it is set. `like`
/// is the version 3 head, from which a grown head takes the decisions
/// version 3 bases on measures.
fn parts(g: &Genes, palette: Palette, gr: Option<&Grow>, like: Option<&Creature>) -> Creature {
    let head = make_head(g, palette.hair_style, gr);
    let face = layout_face(g, &head, gr);
    let eyes = make_eyes(g, &head, &face, gr);
    let brows = make_brows(g, &eyes, head.size, gr);
    let mut nose = make_nose(g, head.size, gr);
    if let Some(gr) = gr {
        let marks = nose_marks(&nose, face.nose_y, eyes.y, eyes.bu);
        nose.grown = Some(NoseGrow::read(gr, head.size).grow(marks, face.nose_y, nose.w));
    }
    let mouth = make_mouth(g, &head, &face, gr);
    let mut ears = make_ears(g, &head, &face, gr);
    if let Some(gr) = gr {
        grow_ears(gr, &mut ears, &head);
        ears.grown = Some(grow_shapes(gr, &ears, &head));
    }
    let style = palette.hair_style;
    // Facial hair is chosen before the neck and the hair are built: a long
    // beard hides a grown neck, and sideburns stop short above a beard.
    let beard_kind = beard_kind_of(g, style);
    let neck = make_neck(g, &head, style, beard_kind, gr);
    let hair = make_hair(
        g,
        &HairInputs {
            head: &head,
            face: &face,
            eyes: &eyes,
            brows: &brows,
            ears: &ears,
            neck: neck.as_ref(),
            beard_on_jaw: beard_kind.on_jaw(),
        },
        style,
        gr,
    );
    let beard = make_beard(
        g,
        &BeardInputs {
            head: &head,
            face: &face,
            mouth: &mouth,
            ears: &ears,
            palette: &palette,
            like: like.map(|l| (&l.head, &l.face, &l.mouth)),
        },
        beard_kind,
        gr,
    );
    let marks = match like {
        Some(l) => l.marks.clone(),
        None => make_marks(g, &brows, &eyes, hair.fore, &beard, &mouth, &head),
    };
    let temper = make_temper(g);
    let mut c = Creature {
        palette,
        head,
        face,
        eyes,
        brows,
        nose,
        mouth,
        ears,
        neck,
        hair,
        beard,
        marks,
        temper,
        trim: 1.0,
        reach: Vec::new(),
        poses: Vec::new(),
        fit: Fit {
            s: 1.0,
            x: 0.0,
            y: 0.0,
            wide: false,
        },
    };
    c.reach = reach_of(&c);
    c
}

/// Everything that moves with the head, as points, for measuring.
fn reach_of(c: &Creature) -> Vec<Pt> {
    let mut reach = c.head.poly.clone();
    reach.extend(c.ears.drawn(&c.head, -1.0).pts);
    reach.extend(c.ears.drawn(&c.head, 1.0).pts);
    c.hair.front.reach_pts(&mut reach);
    c.hair.back.reach_pts(&mut reach);
    c.beard.mass.reach_pts(&mut reach);
    reach
}

/// Bends a lopsided head, built symmetric, into its form: the outline, the
/// ears, the hair and the beard go through one bend, and each feature of
/// the face moves sideways to the middle of the head at its height. The
/// neck stays where it is.
fn bend(c: &mut Creature, gr: &Grow) {
    let Some(mut lop) = Lopsided::read(gr, c.hair.style, c.head.h, c.head.w) else {
        return;
    };
    // How lopsided the finished outline is, as a person sees it.
    let seen = |lop: &Lopsided| {
        let bent: Vec<Pt> = c.head.pts.iter().map(|&p| lop.warp(p)).collect();
        stray(&sample(&bent, true, 8))
    };
    let floor = floor(c.hair.style);
    // Two forms can cancel each other out. The second then turns to the
    // other side.
    if seen(&lop) < floor {
        let turned = lop.turned();
        if seen(&turned) > seen(&lop) {
            lop = turned;
        }
    }
    // A form too timid to see is drawn stronger, up to two and a half times.
    for _ in 0..8 {
        if seen(&lop) >= floor {
            break;
        }
        lop = lop.stronger(1.12);
    }
    let warp = |p: Pt| lop.warp(p);
    c.hair.front.map_pts(warp);
    c.hair.back.map_pts(warp);
    c.beard.mass.map_pts(warp);
    if let Some(shapes) = &mut c.ears.grown {
        for s in shapes.iter_mut() {
            s.pts = s.pts.iter().map(|&p| warp(p)).collect();
            s.curl = s.curl.take().map(|l| l.iter().map(|&p| warp(p)).collect());
        }
    }
    let e = &c.eyes;
    let m = &c.mouth;
    c.face.shift = FaceShift {
        eyes: lop.shift(e.y),
        brows: lop.shift(c.brows.y),
        nose: lop.shift(c.face.nose_y),
        mouth: lop.shift(m.y),
        cheeks: lop.shift(lerp(e.y + e.bl, m.y, 0.42)),
        forehead: lop.shift(c.brows.y - c.brows.w / 2.0 - 8.0),
        chin: lop.shift(-8.0 * c.head.size),
    };
    c.head.bend(lop);
    c.reach = reach_of(c);
}

/// The box one mood's drawing fills, before the fit.
fn mood_box(c: &Creature, p: &Pose) -> BoxF {
    let mut b = pad_box(
        box_of(&through(&matrix_of(&head_ops(&c.head, p)), &c.reach)),
        3.0,
    );
    if let Some(n) = &c.neck {
        b = join_box(Some(b), pad_box(box_of(&n.pts), 1.5));
    }
    b
}

/// The head is drawn at its own size, and smaller only if some mood would
/// otherwise leave the frame. The head at rest is centred in the frame.
fn fit(c: &Creature) -> Fit {
    let mut all = None;
    let mut rest = None;
    for p in &c.poses {
        let b = mood_box(c, p);
        if p.mood == Mood::Neutral {
            rest = Some(b);
        }
        all = Some(join_box(all, b));
    }
    let all = all.expect("seven moods");
    let rest = rest.expect("a neutral mood");
    let w = all[2] - all[0];
    let h = all[3] - all[1];
    let s = min(min(1.0, 224.0 / w), 226.0 / h);
    let x = clamp(
        120.0 - s * (rest[0] + rest[2]) / 2.0,
        8.0 - s * all[0],
        232.0 - s * all[2],
    );
    let y = clamp(
        120.0 - s * (rest[1] + rest[3]) / 2.0,
        7.0 - s * all[1],
        233.0 - s * all[3],
    );
    Fit {
        s,
        x,
        y,
        wide: 224.0 / w < 226.0 / h,
    }
}
