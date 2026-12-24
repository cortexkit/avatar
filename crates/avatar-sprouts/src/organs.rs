//! Organs: leaves, flowers, fruit, thorns and tendrils, and the lobes of a
//! rosette.

use crate::creature::Creature;
use crate::geometry::{
    box_of, curve, curve_v, disc, group, join_box, path_item, polygon, pt, ptt, shape, Bx, Node,
    PathD, Pt, Style,
};
use crate::growth::Organ;
use crate::layout::shapes::{
    dir as dir_of, Berry, Blade as LBlade, Bud, Crozier as LCrozier, Fan as LFan,
    Flower as LFlower, FlowerHead, Frame, Fruit as LFruit, Leaflet, Leaflets as LLeaflets, Lens,
    Line, Lobes as LLobes, Needles as LNeedles, OrganShape, Rose, Thorn as LThorn,
};
use crate::maths::{
    clamp, cos, grounded, js_round, lerp, max, min, rot, sign, toward, unit, DOWN, PI, TAU, UP, V,
};
use crate::mood::Mood;
use crate::palette::WHITE;
use crate::reader::{dna, Reader};

/// The outline of a blade: how many points a side has, where it is widest,
/// how round, how blunt its ends are, and its lobes, teeth or heart shape.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BladeForm {
    pub(crate) n: usize,
    pub(crate) peak: f64,
    pub(crate) round: f64,
    pub(crate) tip: f64,
    pub(crate) base: f64,
    pub(crate) heart: f64,
    pub(crate) lobed: bool,
    pub(crate) toothed: bool,
    /// How far the midrib bends one way in its lower half and back in its
    /// upper, in radians.
    pub(crate) twist: f64,
    /// How much wider the right half is than the left, as a share.
    pub(crate) lop: f64,
}

/// A leaf form. A compound form is several blades on one stalk; `side` is
/// how far it reaches to either side of its midline, as a share of its
/// length. A spray form stays a spray when several leaves overlap.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafForm {
    pub(crate) name: &'static str,
    pub(crate) blade: BladeForm,
    pub(crate) compound: bool,
    pub(crate) side: f64,
    pub(crate) wide: f64,
    pub(crate) long: f64,
    pub(crate) spray: bool,
}

const fn simple(
    name: &'static str,
    blade: BladeForm,
    wide: f64,
    long: f64,
    spray: bool,
) -> LeafForm {
    LeafForm {
        name,
        blade,
        compound: false,
        side: 0.0,
        wide,
        long,
        spray,
    }
}

const fn compound(name: &'static str, side: f64, wide: f64, long: f64, spray: bool) -> LeafForm {
    LeafForm {
        name,
        blade: BladeForm {
            n: 0,
            peak: 0.0,
            round: 0.0,
            tip: 0.0,
            base: 0.0,
            heart: 0.0,
            lobed: false,
            toothed: false,
            twist: 0.0,
            lop: 0.0,
        },
        compound: true,
        side,
        wide,
        long,
        spray,
    }
}

const fn bf(n: usize, peak: f64, round: f64, tip: f64, base: f64) -> BladeForm {
    BladeForm {
        n,
        peak,
        round,
        tip,
        base,
        heart: 0.0,
        lobed: false,
        toothed: false,
        twist: 0.0,
        lop: 0.0,
    }
}

pub(crate) const LEAF_FORMS: [LeafForm; 14] = [
    simple("ovate", bf(6, 0.6, 0.75, 0.25, 0.5), 0.42, 1.0, false),
    simple("lance", bf(6, 0.8, 0.3, 0.0, 0.2), 0.24, 1.2, true),
    simple("round", bf(6, 1.0, 1.0, 1.0, 0.6), 0.6, 0.8, false),
    simple(
        "heart",
        BladeForm {
            heart: 0.9,
            ..bf(8, 0.55, 0.9, 0.15, 0.0)
        },
        0.56,
        0.9,
        false,
    ),
    simple(
        "lobed",
        BladeForm {
            lobed: true,
            ..bf(12, 1.0, 0.8, 0.8, 0.3)
        },
        0.46,
        1.0,
        false,
    ),
    simple(
        "toothed",
        BladeForm {
            toothed: true,
            ..bf(10, 0.7, 0.6, 0.0, 0.3)
        },
        0.42,
        1.0,
        false,
    ),
    simple("spoon", bf(6, 1.9, 0.9, 1.0, 0.15), 0.38, 0.9, false),
    simple("strap", bf(8, 0.7, 0.35, 0.1, 0.3), 0.15, 1.6, true),
    compound("trefoil", 0.5, 0.5, 1.0, false),
    compound("palmate", 0.45, 0.5, 1.0, false),
    compound("pinnate", 0.3, 0.5, 1.15, true),
    compound("needles", 0.45, 0.4, 0.9, true),
    compound("fan", 0.6, 0.6, 0.85, false),
    compound("crozier", 0.3, 0.3, 1.2, true),
];
const LEAF_WEIGHTS: [u32; 14] = [5, 3, 3, 3, 3, 3, 2, 3, 2, 2, 3, 1, 1, 2];
/// The flower gene picks one of these slots; aster and rose each hold a
/// second, smaller slot.
const FLOWER_SLOTS: [&str; 9] = [
    "daisy", "star", "tulip", "bell", "cluster", "aster", "rose", "aster", "rose",
];
const FLOWER_WEIGHTS: [u32; 9] = [5, 3, 4, 3, 3, 1, 1, 3, 2];
pub const FRUIT_FORMS: [&str; 4] = ["berry", "pair", "drop", "bean"];
const FRUIT_WEIGHTS: [u32; 4] = [4, 2, 2, 2];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Leaf {
    pub(crate) form: &'static LeafForm,
    pub(crate) len: f64,
    pub(crate) wide_k: f64,
    /// A smooth blunt blade about as wide as it is long: it reads as a ball.
    pub(crate) ball: bool,
    pub(crate) peak_k: f64,
    pub(crate) curl: f64,
    pub(crate) parts: u32,
    pub(crate) depth: f64,
    pub(crate) veins: usize,
    pub(crate) pale: usize,
    pub(crate) stalk: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Flower {
    pub(crate) form: &'static str,
    pub(crate) size: f64,
    pub(crate) petals: u32,
    pub(crate) wide: f64,
    pub(crate) centre: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fruit {
    pub(crate) form: &'static str,
    pub(crate) size: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Thorn {
    pub(crate) len: f64,
    pub(crate) hook: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tendril {
    pub(crate) coil: f64,
    pub(crate) size: f64,
}

/// How one leaf differs from the leaf its plant's genes describe. Every
/// amount but the last four multiplies one of the plant's.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafOwn {
    pub(crate) len: f64,
    pub(crate) wide: f64,
    /// Where the blade is widest: over 1 nearer its tip.
    pub(crate) peak: f64,
    /// How deep its lobes or teeth are cut.
    pub(crate) depth: f64,
    /// How much further it bends, in radians from base to tip.
    pub(crate) bend: f64,
    /// How far it bends one way in its lower half and back in its upper.
    pub(crate) twist: f64,
    /// How far it is turned on its stem.
    pub(crate) turn: f64,
    /// How much wider its right half is than its left, as a share.
    pub(crate) lop: f64,
}

impl LeafOwn {
    /// A leaf exactly as its plant's genes describe it.
    const PLAIN: Self = Self {
        len: 1.0,
        wide: 1.0,
        peak: 1.0,
        depth: 1.0,
        bend: 0.0,
        twist: 0.0,
        turn: 0.0,
        lop: 0.0,
    };

    pub(crate) fn of(c: &Creature, o: &Organ) -> Self {
        match (&c.plant, o.slot) {
            (Some(plant), Some(slot)) => plant.leaves[slot % plant.leaves.len()],
            _ => Self::PLAIN,
        }
    }
}

/// How one flower differs from the flower its plant's genes describe.
#[derive(Clone, Debug)]
pub(crate) struct FlowerOwn {
    /// The size of the whole flower and of its middle, each a factor.
    pub(crate) size: f64,
    pub(crate) centre: f64,
    /// How far round the ring of petals is turned, in steps from one petal
    /// to the next.
    pub(crate) phase: f64,
    /// How wide a tulip or a bell opens, a factor.
    pub(crate) flare: f64,
    /// How far the flower is turned on its stem.
    pub(crate) turn: f64,
    /// Each petal's length and width, as factors.
    pub(crate) petals: Vec<[f64; 2]>,
}

impl FlowerOwn {
    fn plain() -> Self {
        Self {
            size: 1.0,
            centre: 1.0,
            phase: 0.0,
            flare: 1.0,
            turn: 0.0,
            petals: vec![[1.0, 1.0]],
        }
    }

    fn of(c: &Creature, o: &Organ) -> Self {
        match (&c.plant, o.slot) {
            (Some(plant), Some(slot)) => plant.flower(slot).clone(),
            _ => Self::plain(),
        }
    }

    fn petal(&self, j: usize) -> [f64; 2] {
        self.petals[j % self.petals.len()]
    }

    /// Five knots round the rim of a flower drawn as one round shape, or
    /// `None` for an exact circle.
    fn rim(&self) -> Option<[f64; 5]> {
        (self.petals.len() > 5).then(|| std::array::from_fn(|i| 0.6 * (self.petals[i][0] - 1.0)))
    }
}

/// How one fruit differs from the fruit its plant's genes describe.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FruitOwn {
    pub(crate) size: f64,
    /// Its stalk's length, a factor.
    pub(crate) stalk: f64,
    /// How far it is turned on its stem.
    pub(crate) turn: f64,
    /// How far its outline stands out at five places round it, as shares of
    /// its radius, or `None` for an exact circle.
    pub(crate) edge: Option<[f64; 5]>,
}

impl FruitOwn {
    const PLAIN: Self = Self {
        size: 1.0,
        stalk: 1.0,
        turn: 0.0,
        edge: None,
    };

    /// The blade `form` of a long fruit, widest at a place of its own and
    /// fuller on one side.
    fn form(&self, form: BladeForm) -> BladeForm {
        let Some(e) = self.edge else { return form };
        BladeForm {
            peak: form.peak * (1.0 + 3.0 * e[0]),
            lop: 1.4 * e[1],
            ..form
        }
    }

    /// A long fruit's length and width, as factors, and its bend.
    fn stretch(&self) -> [f64; 2] {
        self.edge.map_or([1.0, 1.0], |e| [1.0 + e[2], 1.0 + e[3]])
    }

    fn bend(&self) -> f64 {
        self.edge.map_or(0.0, |e| 4.0 * e[4])
    }
}

/// How one thorn differs from the thorn its plant's genes describe.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ThornOwn {
    pub(crate) len: f64,
    pub(crate) wide: f64,
    pub(crate) hook: f64,
    pub(crate) turn: f64,
}

impl ThornOwn {
    const PLAIN: Self = Self {
        len: 1.0,
        wide: 1.0,
        hook: 0.0,
        turn: 0.0,
    };
}

/// How one tendril differs from the tendril its plant's genes describe.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TendrilOwn {
    pub(crate) size: f64,
    pub(crate) coil: f64,
    /// How much more it coils near its foot and less near its tip, or the
    /// other way round.
    pub(crate) early: f64,
    /// How far it waves before it coils.
    pub(crate) sway: f64,
    pub(crate) turn: f64,
}

impl TendrilOwn {
    const PLAIN: Self = Self {
        size: 1.0,
        coil: 1.0,
        early: 0.0,
        sway: 0.0,
        turn: 0.0,
    };
}

/// A round shape whose radius `r` changes round its rim by the shares
/// `edge`, the first of them at the top.
fn blob(c: V, r: f64, edge: &[f64; 5]) -> Vec<Pt> {
    (0..10)
        .map(|i| {
            let (a, b) = (edge[i / 2], edge[i.div_ceil(2) % 5]);
            let k = r * (1.0 + (a + b) / 2.0);
            let v = rot(UP, TAU * i as f64 / 10.0);
            pt(c[0] + v[0] * k, c[1] + v[1] * k)
        })
        .collect()
}

/// A disc, or a round shape with its own rim.
fn round_item(c: V, r: f64, edge: Option<[f64; 5]>, style: Style) -> Node {
    match edge {
        None => disc(c[0], c[1], r, style),
        Some(edge) => shape(&blob(c, r, &edge), style),
    }
}

/// What the plant's organs look like; each is read only if the plant grew it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Organs {
    pub(crate) leaf: Option<Leaf>,
    pub(crate) flower: Option<Flower>,
    pub(crate) fruit: Option<Fruit>,
    pub(crate) thorn: Option<Thorn>,
    pub(crate) tendril: Option<Tendril>,
}

/// Which organs the plant bears: leaves, flowers, fruit, thorns, tendrils.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Has {
    pub(crate) l: bool,
    pub(crate) u: bool,
    pub(crate) k: bool,
    pub(crate) t: bool,
    pub(crate) c: bool,
}

pub(crate) fn build_organs(r: &Reader<'_>, has: Has) -> Organs {
    let mut out = Organs::default();
    let o = dna::LEAF;
    if has.l {
        let form = &LEAF_FORMS[r.pick(o, &LEAF_WEIGHTS)];
        let simple = !form.compound;
        let name = form.name;
        let wide_k = r.lin(o + 2, 0.8, 1.25);
        let b = form.blade;
        out.leaf = Some(Leaf {
            form,
            len: r.lin(o + 1, 26.0, 46.0),
            wide_k,
            ball: simple
                && !b.lobed
                && !b.toothed
                && b.tip >= 0.9
                && 2.0 * form.wide * wide_k >= 0.9,
            peak_k: if simple { r.lin(o + 3, 0.8, 1.3) } else { 1.0 },
            curl: if simple || name == "pinnate" || name == "needles" {
                r.lin(o + 4, -0.45, 0.75)
            } else {
                0.0
            },
            parts: if b.lobed || name == "pinnate" || name == "needles" {
                r.one(o + 5, 3)
            } else {
                0
            },
            depth: if b.lobed || b.toothed {
                r.lin(o + 6, 0.22, 0.45)
            } else {
                0.0
            },
            veins: if name == "needles" || name == "crozier" {
                0
            } else {
                r.pick(o + 7, &[2, 4, 2])
            },
            pale: if simple { r.pick(o + 8, &[7, 2]) } else { 0 },
            stalk: if simple { r.lin(o + 9, 0.0, 0.26) } else { 0.0 },
        });
    }
    let o = dna::ORGANS;
    if has.u {
        let form = FLOWER_SLOTS[r.pick(o, &FLOWER_WEIGHTS)];
        let rayed = form == "daisy" || form == "aster";
        out.flower = Some(Flower {
            form,
            size: r.lin(o + 2, 8.5, 14.5),
            petals: if rayed { 5 + r.one(o + 1, 8) } else { 5 },
            wide: if rayed { r.lin(o + 3, 0.3, 0.5) } else { 0.4 },
            centre: if rayed || form == "star" || form == "cluster" {
                r.lin(o + 10, 0.32, 0.5)
            } else {
                0.4
            },
        });
    }
    if has.k {
        out.fruit = Some(Fruit {
            form: FRUIT_FORMS[r.pick(o + 4, &FRUIT_WEIGHTS)],
            size: r.lin(o + 5, 4.5, 7.5),
        });
    }
    if has.t {
        out.thorn = Some(Thorn {
            len: r.lin(o + 6, 6.5, 11.0),
            hook: r.lin(o + 7, -0.25, 0.45),
        });
    }
    if has.c {
        out.tendril = Some(Tendril {
            coil: r.lin(o + 8, 0.8, 1.7),
            size: r.lin(o + 9, 9.0, 16.0),
        });
    }
    out
}

/// One blade: its outline, its midrib and the directions along it, and the
/// two edges.
pub(crate) struct Blade {
    pub(crate) out: Vec<Pt>,
    pub(crate) mid: Vec<V>,
    pub(crate) hs: Vec<V>,
    pub(crate) right: Vec<V>,
    pub(crate) left: Vec<V>,
}

/// A blade joined to its stem at `at`, leaving along `dir`; `bend` is how
/// far its midrib turns from base to tip.
#[allow(clippy::too_many_arguments)]
pub(crate) fn blade(
    at: V,
    dir: V,
    len: f64,
    wid: f64,
    form: &BladeForm,
    bend: f64,
    parts: f64,
    depth: f64,
) -> Blade {
    let n = form.n;
    let nf = n as f64;
    let mut mid = vec![at];
    let mut hs = vec![dir];
    let mut h = dir;
    let mut p = at;
    for i in 1..=n {
        // A blade bends evenly, or one way and then back.
        let sway = if form.twist != 0.0 {
            form.twist * cos(PI * (i as f64 - 0.5) / nf) * PI / (2.0 * nf)
        } else {
            0.0
        };
        h = rot(h, bend / nf + sway);
        p = [p[0] + h[0] * len / nf, p[1] + h[1] * len / nf];
        mid.push(p);
        hs.push(h);
    }
    let mut right = Vec::new();
    let mut left = Vec::new();
    let mut right_t = Vec::new();
    let mut left_t = Vec::new();
    for i in 1..n {
        let t = i as f64 / nf;
        let s = t / (t + form.peak * (1.0 - t));
        let lens = 4.0 * s * (1.0 - s);
        let mut w = wid * lerp(lens, lens.sqrt(), form.round);
        if form.lobed {
            w *= 1.0 - depth * (0.5 + 0.5 * cos(TAU * parts * t));
        }
        if form.toothed && i % 2 == 0 {
            w *= 1.0 - depth * 0.6;
        }
        // A heart-shaped blade swings its two lobes back past the stem.
        let hh = hs[i];
        let back = if form.heart != 0.0 {
            form.heart * w * max(0.0, 1.0 - t / 0.4)
        } else {
            0.0
        };
        let cx = mid[i][0] - hh[0] * back;
        let cy = mid[i][1] - hh[1] * back;
        let (wr, wl) = (w * (1.0 + form.lop), w * (1.0 - form.lop));
        let rp = [cx - hh[1] * wr, cy + hh[0] * wr];
        let lp = [cx + hh[1] * wl, cy - hh[0] * wl];
        right.push(rp);
        left.push(lp);
        let tension = form.toothed.then_some(0.15);
        right_t.push(Pt {
            x: rp[0],
            y: rp[1],
            t: tension,
        });
        left_t.push(Pt {
            x: lp[0],
            y: lp[1],
            t: tension,
        });
    }
    let mut out = vec![ptt(at[0], at[1], form.base)];
    out.extend(right_t);
    out.push(ptt(mid[n][0], mid[n][1], form.tip));
    out.extend(left_t.into_iter().rev());
    Blade {
        out,
        mid,
        hs,
        right,
        left,
    }
}

/// A petal or a leaflet as two cubics: path data, far tip and box. `round`
/// runs from 0, pointed at the far end, to 1, blunt there.
fn lens_parts(at: V, dir: V, len: f64, wid: f64, round: f64) -> (PathD, V, Bx) {
    let n = [-dir[1], dir[0]];
    let tip = [at[0] + dir[0] * len, at[1] + dir[1] * len];
    let k1 = 1.33 * wid * (1.0 - 0.3 * round);
    let k2 = 1.33 * wid;
    let fwd = len * 0.3;
    let back = len * 0.32 * (1.0 - round);
    let c = |s: f64| {
        (
            [
                at[0] + dir[0] * fwd + n[0] * k1 * s,
                at[1] + dir[1] * fwd + n[1] * k1 * s,
            ],
            [
                tip[0] - dir[0] * back + n[0] * k2 * s,
                tip[1] - dir[1] * back + n[1] * k2 * s,
            ],
        )
    };
    // The outline runs clockwise, so lobes welded to a body fill with it.
    let a = c(-1.0);
    let b = c(1.0);
    let mx = at[0] + dir[0] * len * 0.6;
    let my = at[1] + dir[1] * len * 0.6;
    let mut d = PathD::default();
    d.push_cubics(at, &[(a.0, a.1, tip), (b.1, b.0, at)], true);
    let bx = box_of([
        at,
        tip,
        [mx + n[0] * wid, my + n[1] * wid],
        [mx - n[0] * wid, my - n[1] * wid],
    ]);
    (d, tip, bx)
}

pub(crate) fn lens(at: V, dir: V, len: f64, wid: f64, round: f64) -> Node {
    let (d, _, bx) = lens_parts(at, dir, len, wid, round);
    path_item(d, bx, Style::default())
}

/// How blunt the far end of a petal is, by petal kind.
const PETAL: f64 = 0.8;
const PETAL_SHARP: f64 = 0.0;
const PETAL_CUP: f64 = 0.35;

/// A ring of petals round a point, as one path.
#[allow(clippy::too_many_arguments)]
fn petal_ring(
    c: V,
    dir: V,
    n: u32,
    inner: f64,
    len: f64,
    wid: f64,
    round: f64,
    phase: f64,
    own: &FlowerOwn,
    style: Style,
) -> Node {
    let mut d = PathD::default();
    let mut bx = None;
    for j in 0..n {
        let v = rot(dir, TAU * (f64::from(j) + phase + own.phase) / f64::from(n));
        let [long, wide] = own.petal(j as usize);
        let (zd, _, zb) = lens_parts(
            [c[0] + v[0] * inner, c[1] + v[1] * inner],
            v,
            len * long,
            wid * wide,
            round,
        );
        d.append(zd);
        bx = join_box(bx, Some(zb));
    }
    path_item(d, bx.expect("a ring has petals"), style)
}

/// [`rot`], leaving a vector that is not turned exactly as it is.
fn turned(v: V, a: f64) -> V {
    if a == 0.0 {
        v
    } else {
        rot(v, a)
    }
}

fn with_style(mut node: Node, style: Style) -> Node {
    *node.style_mut() = style;
    node
}

/// A leaf's drawing, and its geometry in the canvas `frame` when one is
/// given.
fn leaf_parts(
    c: &Creature,
    o: &Organ,
    m: &Mood,
    frame: Option<&Frame>,
) -> (Node, Option<OrganShape>) {
    let l = c.o.leaf.expect("a leaf organ has a leaf form");
    let p = &c.p;
    let form = l.form;
    let own = LeafOwn::of(c, o);
    let mut items = Vec::new();
    // The leaf wilts towards the ground or lifts to the light, then folds
    // along its stem for the night.
    let mut dir = o.h;
    if m.droop > 0.0 {
        dir = toward(dir, DOWN, m.droop * 0.85, o.sign);
    } else {
        dir = toward(dir, UP, c.hb.light - m.droop * 0.35, o.sign);
    }
    if m.fold > 0.0 {
        dir = toward(
            dir,
            if c.t.fold_up {
                o.stem
            } else {
                [-o.stem[0], -o.stem[1]]
            },
            m.fold * 0.8,
            o.sign,
        );
    }
    if own.turn != 0.0 {
        dir = rot(dir, own.turn * o.sign);
    }
    let perk = if m.droop < 0.0 {
        1.0 - m.droop * 0.08
    } else {
        1.0
    };
    let len = l.len * form.long * o.size * perk * own.len;
    // A folded or wilted blade shows less of its face.
    let shut = 1.0 - 0.55 * m.fold - if m.droop > 0.0 { 0.18 * m.droop } else { 0.0 };
    let wid = len * form.wide * l.wide_k * shut * own.wide;
    // A leaf that would hang into the ground lies along it instead.
    let floor = m.floor - 3.0 - (if form.compound { form.side * len } else { wid }) * 0.8;
    let far = len * (1.15 + l.stalk);
    let low = dir[1]
        > (floor
            - (if m.droop > 0.0 {
                0.3 * m.droop * len
            } else {
                0.0
            })
            - o.p[1])
            / far;
    if low {
        dir = grounded(o.p, dir, far, floor);
    }
    let mut bend = (l.curl + own.bend)
        * o.sign
        * (if m.droop < 0.0 { 0.6 } else { 1.0 })
        * (if m.bristle > 1.5 { 0.3 } else { 1.0 });
    if m.droop > 0.0 {
        bend += (if dir[0].abs() > 0.05 {
            sign(dir[0])
        } else {
            o.sign
        }) * 0.75
            * m.droop;
    }
    if low {
        bend = 0.0;
    }
    let green = || Style::filled(p.leaf, p.leaf_dark, 1.3, "sp-blade").round_join();
    let rib = |pts: &[V]| curve_v(pts, Style::line(p.leaf_dark, 1.1, "sp-vein"));
    let stalk = |pts: &[V]| curve_v(pts, Style::line(p.leaf_dark, 2.2, "sp-leaf-stalk"));
    let along = |k: f64| [o.p[0] + dir[0] * len * k, o.p[1] + dir[1] * len * k];
    // The leaflets of a compound leaf are drawn as one path, their ribs as
    // another. Each is kept with the angle it opens at, for the layout.
    let mut lobes = PathD::default();
    let mut ribs = PathD::default();
    let mut lobes_box: Option<Bx> = None;
    let mut kept_leaflets: Vec<(Lens, f64)> = Vec::new();
    let mut kept_ribs: Vec<[V; 2]> = Vec::new();
    let mut leaflet = |at: V, d: V, ll: f64, w: f64, round: f64, angle: f64| {
        let w = w * l.wide_k * shut * own.wide;
        let (zd, tip, zb) = lens_parts(at, d, ll, w, round);
        lobes.append(zd);
        lobes_box = join_box(lobes_box, Some(zb));
        if l.veins != 0 {
            let end = [lerp(at[0], tip[0], 0.78), lerp(at[1], tip[1], 0.78)];
            ribs.push_line(at, end);
            if frame.is_some() {
                kept_ribs.push([at, end]);
            }
        }
        if let Some(f) = frame {
            kept_leaflets.push((f.lens(at, d, ll, w, round), angle));
        }
    };
    let mut geometry = None;
    let mut kept_stalk: Vec<V> = Vec::new();
    if !form.compound {
        let mut f = form.blade;
        f.peak = form.blade.peak * l.peak_k * own.peak;
        f.twist = own.twist * o.sign * if low { 0.0 } else { 1.0 };
        f.lop = own.lop;
        // Two points to a lobe, one at its crest and one in the notch.
        if f.lobed {
            f.n = 2 * (2 + l.parts as usize);
        }
        // The blade may stand off from the stem on a short stalk.
        let at = if l.stalk > 0.04 { along(l.stalk) } else { o.p };
        if l.stalk > 0.04 {
            items.push(stalk(&[o.p, at]));
        }
        let b = blade(
            at,
            dir,
            len,
            wid,
            &f,
            bend,
            2.0 + f64::from(l.parts),
            min(l.depth * own.depth, 0.6),
        );
        items.push(shape(&b.out, green()));
        if l.pale != 0 {
            items.push(with_style(
                lens(at, dir, len * 0.8, wid * 0.36, 0.2),
                Style::fill(p.leaf_light, "sp-blade-pale"),
            ));
        }
        let nf = f.n as f64;
        let idx = |k: f64| js_round(nf * k) as usize;
        let rib_pts =
            (l.veins != 0).then(|| [b.mid[0], b.mid[idx(0.3)], b.mid[idx(0.6)], b.mid[idx(0.86)]]);
        if let Some(pts) = &rib_pts {
            items.push(rib(pts));
        }
        let mut veins = Vec::new();
        if l.veins == 2 && l.pale == 0 {
            let mut d = PathD::default();
            let mut ends = Vec::new();
            for k in [0.3, 0.5, 0.7] {
                let i = idx(k);
                let a = b.mid[i - 1];
                for side in [&b.right, &b.left] {
                    let e = [
                        lerp(a[0], side[i - 1][0], 0.72),
                        lerp(a[1], side[i - 1][1], 0.72),
                    ];
                    d.push_line(a, e);
                    ends.push(e);
                    veins.push([a, e]);
                }
            }
            items.push(path_item(
                d,
                box_of(ends),
                Style::line(p.leaf_dark, 0.8, "sp-vein").round_cap(),
            ));
        }
        geometry = frame.map(|fr| {
            OrganShape::Blade(LBlade {
                form: form.name,
                direction: dir_of(dir),
                length: fr.len(len),
                half_width: fr.len(wid),
                shut,
                perk,
                bend,
                stalk: (l.stalk > 0.04).then(|| fr.segment([o.p, at])),
                outline: fr.spline(&b.out, true),
                midrib: fr.points(&b.mid),
                right_edge: fr.points(&b.right),
                left_edge: fr.points(&b.left),
                rib: rib_pts.map(|pts| fr.points(&pts)),
                veins: veins.iter().map(|&s| fr.segment(s)).collect(),
                pale: (l.pale != 0).then(|| fr.lens(at, dir, len * 0.8, wid * 0.36, 0.2)),
            })
        });
    } else if form.name == "trefoil" {
        let cc = along(0.42 * own.depth);
        let open = 1.15 * (1.0 - 0.8 * m.fold);
        let ll = len * 0.56;
        items.push(stalk(&[o.p, cc]));
        for (a, k) in [
            (-open + 0.6 * own.twist, 1.0 - own.lop),
            (open + 0.6 * own.twist, 1.0 + own.lop),
            (0.6 * own.bend, 0.5 + 0.5 * own.peak),
        ] {
            leaflet(cc, rot(dir, a), ll * k, ll * k * 0.5, 1.0, a);
        }
        kept_stalk = vec![o.p, cc];
    } else if form.name == "palmate" {
        let cc = along(0.22 * own.depth);
        let open = (1.0 - 0.6 * m.fold) * (0.5 + 0.5 * own.peak);
        items.push(stalk(&[o.p, cc]));
        for [a, k] in [
            [-1.2, 0.5],
            [1.2, 0.5],
            [-0.62, 0.7],
            [0.62, 0.7],
            [0.0, 0.82],
        ] {
            // The outer leaflets of one leaf may be longer or shorter than
            // the plant's others, and those on one side longer than those
            // on the other.
            let side = if a > 0.0 {
                1.0 + own.lop
            } else if a < 0.0 {
                1.0 - own.lop
            } else {
                1.0
            };
            let k = k * side * (1.0 + own.twist * 0.4 * (a.abs() - 0.7));
            let a = a * open + own.bend * 0.4 * (1.0 - a.abs() / 1.2);
            leaflet(cc, rot(dir, a), len * k, len * k * 0.2, 0.15, a);
        }
        kept_stalk = vec![o.p, cc];
    } else if form.name == "pinnate" {
        let pairs = 2 + l.parts;
        let n = 6;
        let spine = blade(
            o.p,
            dir,
            len,
            1.0,
            &BladeForm {
                twist: own.twist * o.sign,
                ..bf(n, 1.0, 0.0, 0.0, 0.0)
            },
            bend,
            0.0,
            0.0,
        );
        let open = (1.0 - 0.75 * m.fold) * (0.6 + 0.4 * own.depth);
        let ll = len * 0.36 * (0.7 + 0.3 * own.depth);
        let rachis = [spine.mid[0], spine.mid[2], spine.mid[4], spine.mid[6]];
        items.push(stalk(&rachis));
        for j in 1..=pairs {
            let i = js_round(n as f64 * f64::from(j) / (f64::from(pairs) + 1.3)) as usize;
            for s in [-1.0, 1.0] {
                leaflet(
                    spine.mid[i],
                    rot(spine.hs[i], s * open),
                    // Leaflets shrink towards the tip, or towards the
                    // stem on a leaf that is widest near its tip.
                    ll * (1.0 - 0.1 * f64::from(j))
                        * (1.0 + s * own.lop)
                        * (1.0 + 0.5 * (own.peak - 1.0) * (f64::from(j) - 0.5 * f64::from(pairs))),
                    ll * 0.36,
                    0.15,
                    s * open,
                );
            }
        }
        leaflet(spine.mid[n], spine.hs[n], ll, ll * 0.4, 0.15, 0.0);
        kept_stalk = rachis.to_vec();
    } else if form.name == "needles" {
        let cnt = 4 + l.parts;
        let spread = 0.55 * (1.0 - 0.7 * m.fold) * min(1.3, m.spread) * own.wide;
        let mut ends = vec![o.p];
        let mut d = PathD::default();
        let mut needles = Vec::new();
        for j in 0..cnt {
            let v = rot(
                dir,
                lerp(-spread, spread, f64::from(j) / f64::from(cnt - 1)) + bend * 0.3,
            );
            // From one side of the tuft to the other, -1 to 1: the tuft may
            // be longer in its middle, at its rim or on one side.
            let u = 2.0 * f64::from(j) / f64::from(cnt - 1) - 1.0;
            let ll = len
                * (0.72 + 0.14 * f64::from((j * 7) % 3))
                * (1.0 + 1.2 * own.lop * u)
                * (1.0 + 0.5 * (own.peak - 1.0) * (0.5 - u.abs()));
            let e = [o.p[0] + v[0] * ll, o.p[1] + v[1] * ll];
            d.push_line(o.p, e);
            ends.push(e);
            needles.push([o.p, e]);
        }
        let bx = box_of(ends);
        items.push(path_item(
            d.clone(),
            bx,
            Style::line(p.leaf_dark, 3.6, "sp-needle-edge").round_cap(),
        ));
        items.push(path_item(
            d,
            bx,
            Style::line(p.leaf, 2.0, "sp-needle").round_cap(),
        ));
        geometry = frame.map(|fr| {
            OrganShape::Needles(LNeedles {
                direction: dir_of(dir),
                length: fr.len(len),
                spread,
                needles: needles.iter().map(|&s| fr.segment(s)).collect(),
                width: 2.0,
                edge_width: 3.6,
            })
        });
    } else if form.name == "fan" {
        let open = 0.78 * (1.0 - 0.6 * m.fold) * (0.4 + 0.6 * own.wide);
        let rr0 = len * 0.9;
        let mut pts = vec![ptt(o.p[0], o.p[1], 0.0)];
        let mut ribs2 = Vec::new();
        for j in 0..=8 {
            let u = f64::from(j) / 4.0 - 1.0;
            let v = rot(dir, lerp(-open, open, f64::from(j) / 8.0));
            let rr = rr0
                * (1.0 + own.lop * u)
                * (1.0 + 0.3 * (own.peak - 1.0) * (0.5 - u.abs()))
                * if j == 4 {
                    // How deep the notch in the middle is cut.
                    1.0 - (1.0 - 0.74) * own.depth
                } else if j % 2 == 1 {
                    1.0
                } else {
                    0.94
                };
            pts.push(ptt(
                o.p[0] + v[0] * rr,
                o.p[1] + v[1] * rr,
                if j == 0 || j == 8 {
                    0.3
                } else if j == 4 {
                    0.2
                } else {
                    1.0
                },
            ));
            if j == 2 || j == 6 {
                ribs2.push([o.p[0] + v[0] * rr * 0.8, o.p[1] + v[1] * rr * 0.8]);
            }
        }
        items.push(shape(&pts, green()));
        if l.veins != 0 {
            for &e in &ribs2 {
                items.push(rib(&[o.p, e]));
            }
        }
        geometry = frame.map(|fr| {
            OrganShape::Fan(LFan {
                direction: dir_of(dir),
                length: fr.len(len),
                opening: open,
                outline: fr.spline(&pts, true),
                ribs: if l.veins != 0 {
                    ribs2.iter().map(|&e| fr.segment([o.p, e])).collect()
                } else {
                    Vec::new()
                },
            })
        });
    } else {
        // A crozier, the coiled young frond of a fern: it unrolls when the
        // creature perks up and coils tight for the night.
        let n = 16;
        let coil = clamp(
            1.0 + 0.5 * m.fold
                + (if m.droop < 0.0 {
                    m.droop * 0.9
                } else {
                    -0.25 * m.droop
                })
                + (if m.bristle > 1.5 { 0.25 } else { 0.0 }),
            0.4,
            1.6,
        ) * (0.35 + 0.65 * own.wide)
            + 0.3 * own.bend;
        let mut pts = vec![o.p];
        // Close to the ground it coils upwards.
        let turn = if o.p[1] > m.floor - len {
            if dir[0] > 0.0 {
                -1.0
            } else {
                1.0
            }
        } else {
            o.sign
        };
        let mut h = dir;
        let mut q = o.p;
        for i in 1..=n {
            let t = f64::from(i) / f64::from(n);
            h = rot(
                h,
                turn * coil * 0.94 * t * t + turn * own.twist * 0.12 * (1.0 - t),
            );
            if m.droop > 0.0 && turn == o.sign {
                h = toward(h, DOWN, 0.1 * m.droop, o.sign);
            }
            q = [
                q[0] + h[0] * len * 1.25 / f64::from(n) * (1.0 - 0.6 * t),
                q[1] + h[1] * len * 1.25 / f64::from(n) * (1.0 - 0.6 * t),
            ];
            pts.push(q);
        }
        let parts = [
            (&pts[0..10], 6.0 * o.size * own.depth.sqrt()),
            (&pts[8..], 3.4 * o.size * own.peak.sqrt()),
        ];
        for (run, w) in parts {
            let mut style = Style::line(p.leaf_dark, 2.6, "sp-blade-edge");
            style.wm = w;
            items.push(curve_v(run, style));
        }
        for (run, w) in parts {
            let mut style = Style::line(p.leaf, 0.0, "sp-blade");
            style.wm = w;
            items.push(curve_v(run, style));
        }
        geometry = frame.map(|fr| {
            OrganShape::Crozier(LCrozier {
                direction: dir_of(dir),
                length: fr.len(len),
                coil,
                runs: parts
                    .iter()
                    .map(|&(run, w)| Line {
                        points: fr.points(run),
                        width: fr.len(w),
                    })
                    .collect(),
                edge: 2.6,
            })
        });
    }
    if !lobes.is_empty() {
        let bx = lobes_box.expect("leaflets have a box");
        items.push(path_item(lobes, bx, green()));
        if !ribs.is_empty() {
            items.push(path_item(
                ribs,
                bx,
                Style::line(p.leaf_dark, 1.1, "sp-vein").round_cap(),
            ));
        }
        geometry = frame.map(|fr| {
            OrganShape::Leaflets(LLeaflets {
                form: form.name,
                direction: dir_of(dir),
                length: fr.len(len),
                stalk: Line {
                    points: fr.points(&kept_stalk),
                    width: 2.2,
                },
                leaflets: kept_leaflets
                    .iter()
                    .map(|&(lens, angle)| Leaflet { lens, angle })
                    .collect(),
                ribs: kept_ribs.iter().map(|&s| fr.segment(s)).collect(),
            })
        });
    }
    (group(items), geometry)
}

/// The petals of [`petal_ring`] as lenses on the canvas.
#[allow(clippy::too_many_arguments)]
fn ring_lenses(
    fr: &Frame,
    c: V,
    dir: V,
    n: u32,
    inner: f64,
    len: f64,
    wid: f64,
    round: f64,
    phase: f64,
    own: &FlowerOwn,
) -> Vec<Lens> {
    (0..n)
        .map(|j| {
            let v = rot(dir, TAU * (f64::from(j) + phase + own.phase) / f64::from(n));
            let [long, wide] = own.petal(j as usize);
            fr.lens(
                [c[0] + v[0] * inner, c[1] + v[1] * inner],
                v,
                len * long,
                wid * wide,
                round,
            )
        })
        .collect()
}

/// A flower's drawing, and its geometry in the canvas `frame` when one is
/// given.
fn flower_parts(
    c: &Creature,
    o: &Organ,
    m: &Mood,
    frame: Option<&Frame>,
) -> (Node, Option<OrganShape>) {
    let f = c.o.flower.expect("a flower organ has a flower form");
    let p = &c.p;
    let own = FlowerOwn::of(c, o);
    let s = f.size * o.size * own.size;
    let mut items = Vec::new();
    // A flower close to the ground is lifted clear of it.
    let op = if o.p[1] > m.floor - s * 1.2 {
        [o.p[0], m.floor - s * 1.2]
    } else {
        o.p
    };
    // How far open: a late flower is still a bud when its twin blooms.
    let b = clamp(m.bloom * if o.late { 0.3 } else { 1.0 }, 0.0, 1.1);
    let mut dir = turned(o.h, own.turn);
    if m.droop > 0.0 {
        dir = toward(dir, DOWN, m.droop * 0.8, o.sign);
    }
    dir = grounded(op, dir, s * 2.6, m.floor - 2.0);
    let petal = || Style::filled(p.petal, p.petal_dark, 1.1, "sp-petal").round_join();
    let along = |k: f64| [op[0] + dir[0] * s * k, op[1] + dir[1] * s * k];
    let mut shape_of = frame.map(|fr| LFlower {
        form: f.form,
        base: fr.point(op),
        direction: dir_of(dir),
        openness: b,
        late: o.late,
        bud: None,
        heads: Vec::new(),
        bell: None,
        rose: None,
        rim: None,
    });
    if b < 0.2 {
        let l = s * 1.25;
        items.push(with_style(lens(op, dir, l, l * 0.3, PETAL_CUP), petal()));
        for a in [-0.5, 0.5] {
            items.push(with_style(
                lens(op, rot(dir, a * 0.7), l * 0.62, l * 0.2, 0.15),
                Style::filled(p.leaf, p.leaf_dark, 1.0, "sp-sepal").round_join(),
            ));
        }
        if let (Some(fr), Some(shape)) = (frame, shape_of.as_mut()) {
            let sepal = |a: f64| fr.lens(op, rot(dir, a * 0.7), l * 0.62, l * 0.2, 0.15);
            shape.bud = Some(Bud {
                bud: fr.lens(op, dir, l, l * 0.3, PETAL_CUP),
                sepals: [sepal(-0.5), sepal(0.5)],
            });
        }
        return (group(items), shape_of.map(OrganShape::Flower));
    }
    if f.form == "daisy" || f.form == "aster" || f.form == "star" {
        let n = if f.form == "star" {
            5
        } else if f.form == "aster" {
            f.petals + 7
        } else {
            f.petals
        };
        let cc = along(0.35);
        let len = s * (0.5 + 0.62 * b);
        let wid = if f.form == "star" {
            len * 0.42
        } else {
            min(len * f.wide, (s * 0.3 + len * 0.5) * 3.1 / f64::from(n))
        };
        let round = if f.form == "star" { PETAL_SHARP } else { PETAL };
        items.push(petal_ring(
            cc,
            dir,
            n,
            s * 0.22,
            len,
            wid,
            round,
            0.5,
            &own,
            petal(),
        ));
        items.push(disc(
            cc[0],
            cc[1],
            s * f.centre * own.centre,
            Style::filled(p.centre, p.petal_dark, 1.0, "sp-flower-centre"),
        ));
        if let (Some(fr), Some(shape)) = (frame, shape_of.as_mut()) {
            shape.heads.push(FlowerHead {
                centre: fr.point(cc),
                petals: ring_lenses(fr, cc, dir, n, s * 0.22, len, wid, round, 0.5, &own),
                disc: Some(fr.disc(cc, s * f.centre * own.centre)),
            });
        }
    } else if f.form == "tulip" {
        let open = (0.1 + 0.5 * b) * own.flare;
        let l = s * 1.7;
        let cup = |j: usize, a: f64, k: f64| {
            let [long, wide] = own.petal(j);
            (rot(dir, a), l * k * long, l * 0.3 * wide)
        };
        let cups = [cup(0, -open, 1.0), cup(1, open, 1.0), cup(2, 0.0, 1.04)];
        for (v, long, wide) in &cups[..2] {
            items.push(with_style(lens(op, *v, *long, *wide, PETAL_CUP), petal()));
        }
        let mut light = petal();
        light.fill = Some(p.petal_light);
        let (v, long, wide) = cups[2];
        items.push(with_style(lens(op, v, long, wide, PETAL_CUP), light));
        if let (Some(fr), Some(shape)) = (frame, shape_of.as_mut()) {
            shape.heads.push(FlowerHead {
                centre: fr.point(op),
                petals: cups
                    .iter()
                    .map(|&(v, long, wide)| fr.lens(op, v, long, wide, PETAL_CUP))
                    .collect(),
                disc: None,
            });
        }
    } else if f.form == "bell" {
        // A bell hangs whichever way its stalk points, and flares as it opens.
        let g = grounded(
            op,
            unit(dir[0] * 0.3, dir[1] * 0.3 + 0.9),
            s * 1.7,
            m.floor - 2.0,
        );
        let n = [-g[1], g[0]];
        let l = s * 1.5 * own.petal(0)[0];
        let w = s * 0.62 * own.petal(1)[0];
        let wide = w + s * 0.42 * b * own.flare;
        let at = |u: f64, v: f64| pt(op[0] + g[0] * u + n[0] * v, op[1] + g[1] * u + n[1] * v);
        let att = |u: f64, v: f64, t: f64| Pt {
            t: Some(t),
            ..at(u, v)
        };
        let outline = [
            att(0.0, 0.0, 0.6),
            at(l * 0.3, w * 0.8),
            at(l * 0.65, w * 0.95),
            att(l * 1.02, wide, 0.1),
            at(l * 0.9, wide * 0.45),
            att(l * 1.08, 0.0, 0.2),
            at(l * 0.9, -wide * 0.45),
            att(l * 1.02, -wide, 0.1),
            at(l * 0.65, -w * 0.95),
            at(l * 0.3, -w * 0.8),
        ];
        items.push(shape(&outline, petal()));
        if let (Some(fr), Some(shape)) = (frame, shape_of.as_mut()) {
            shape.direction = dir_of(g);
            shape.bell = Some(fr.spline(&outline, true));
        }
    } else if f.form == "cluster" {
        for (j, [a, k, far]) in [[-2.0, 0.55, 0.62], [2.0, 0.55, 0.62], [0.0, 0.62, 0.8]]
            .into_iter()
            .enumerate()
        {
            // Each head of the cluster has its own size and place.
            let [near, big] = own.petal(5 + j);
            let v = rot(dir, a + 1.2 * (own.petal(8 + j)[0] - 1.0));
            let far = far * near;
            let cc = [op[0] + v[0] * s * far, op[1] + v[1] * s * far];
            let rr = s * k * big;
            let len = rr * (0.45 + 0.5 * b);
            items.push(petal_ring(
                cc,
                dir,
                5,
                rr * 0.2,
                len,
                len * 0.46,
                PETAL,
                0.5,
                &own,
                petal(),
            ));
            items.push(disc(
                cc[0],
                cc[1],
                rr * f.centre * 0.85 * own.centre,
                Style::filled(p.centre, p.petal_dark, 0.9, "sp-flower-centre"),
            ));
            if let (Some(fr), Some(shape)) = (frame, shape_of.as_mut()) {
                shape.heads.push(FlowerHead {
                    centre: fr.point(cc),
                    petals: ring_lenses(
                        fr,
                        cc,
                        dir,
                        5,
                        rr * 0.2,
                        len,
                        len * 0.46,
                        PETAL,
                        0.5,
                        &own,
                    ),
                    disc: Some(fr.disc(cc, rr * f.centre * 0.85 * own.centre)),
                });
            }
        }
    } else {
        let cc = along(0.4);
        let rr = s * (0.5 + 0.35 * b);
        items.push(round_item(cc, rr, own.rim(), petal()));
        // The swirl of its petals, turned its own way and wound its own way.
        let coil = own.phase * TAU;
        let swirl: [Pt; 5] = [
            [-0.55, 0.1],
            [-0.1, -0.5],
            [0.5, -0.15],
            [0.2, 0.4],
            [-0.15, 0.15],
        ]
        .map(|v| turned(v, coil))
        .map(|v| pt(cc[0] + rr * v[0], cc[1] + rr * v[1]));
        items.push(curve(
            &swirl,
            Style::line(p.petal_dark, 1.1, "sp-petal-line"),
        ));
        if let (Some(fr), Some(shape)) = (frame, shape_of.as_mut()) {
            shape.rose = Some(Rose {
                ball: fr.disc(cc, rr),
                swirl: fr.spline(&swirl, false),
            });
            shape.rim = own.rim().map(|e| fr.spline(&blob(cc, rr, &e), true));
        }
    }
    (group(items), shape_of.map(OrganShape::Flower))
}

/// A fruit's drawing, and its geometry in the canvas `frame` when one is
/// given.
fn fruit_parts(
    c: &Creature,
    o: &Organ,
    m: &Mood,
    frame: Option<&Frame>,
) -> (Node, Option<OrganShape>) {
    let f = c.o.fruit.expect("a fruit organ has a fruit form");
    let p = &c.p;
    let own = match (&c.plant, o.slot) {
        (Some(plant), Some(slot)) => plant.fruit[slot % plant.fruit.len()],
        _ => FruitOwn::PLAIN,
    };
    let r = f.size * o.size * own.size;
    let mut items = Vec::new();
    let op = if o.p[1] > m.floor - r * 2.4 {
        [o.p[0], m.floor - r * 2.4]
    } else {
        o.p
    };
    let g = grounded(
        op,
        unit(o.h[0] * 0.45, o.h[1] * 0.45 + 0.8),
        r * 3.4,
        m.floor - 2.0,
    );
    let g = turned(g, own.turn);
    let skin = || Style::filled(p.fruit, p.fruit_dark, 1.1, "sp-fruit-skin").round_join();
    // Each berry as its stalk's two ends, its centre and radius, and its
    // highlight's centre and radius.
    let mut berries: Vec<([V; 2], V, f64, V, f64)> = Vec::new();
    let mut berry = |dir: V, rr: f64| {
        let far = rr + 3.0 * own.stalk;
        let cc = [op[0] + dir[0] * far, op[1] + dir[1] * far];
        let stalk = [op, [cc[0] - dir[0] * rr, cc[1] - dir[1] * rr]];
        items.push(curve_v(
            &stalk,
            Style::line(p.outline, 1.4, "sp-fruit-stalk"),
        ));
        items.push(round_item(cc, rr, own.edge, skin()));
        let shine = [cc[0] - rr * 0.32, cc[1] - rr * 0.34];
        items.push(disc(
            shine[0],
            shine[1],
            rr * 0.24,
            Style::fill(WHITE, "sp-shine").op(0.55),
        ));
        berries.push((stalk, cc, rr, shine, rr * 0.24));
    };
    let mut outline = None;
    match f.form {
        "berry" => berry(g, r),
        "pair" => {
            // The two differ as far as their rims do.
            let k = own.edge.map_or(0.0, |e| 0.8 * e[0]);
            berry(rot(g, -0.5), r * (0.9 + k));
            berry(rot(g, 0.5), r * (0.9 - k));
        }
        "drop" => {
            let form = own.form(bf(6, 1.7, 1.0, 1.0, 0.4));
            let [long, wide] = own.stretch();
            let b = blade(op, g, r * 2.5 * long, r * wide, &form, own.bend(), 0.0, 0.0);
            items.push(shape(&b.out, skin()));
            outline = Some(b.out);
        }
        _ => {
            let [long, wide] = own.stretch();
            let b = blade(
                op,
                g,
                r * 3.2 * long,
                r * 0.62 * wide,
                &own.form(bf(6, 1.0, 0.9, 0.5, 0.4)),
                0.5 * o.sign + own.bend(),
                0.0,
                0.0,
            );
            items.push(shape(&b.out, skin()));
            outline = Some(b.out);
        }
    }
    let geometry = frame.map(|fr| {
        OrganShape::Fruit(LFruit {
            form: f.form,
            base: fr.point(op),
            direction: dir_of(g),
            berries: berries
                .iter()
                .map(|&(stalk, cc, rr, shine, sr)| Berry {
                    stalk: fr.segment(stalk),
                    ball: fr.disc(cc, rr),
                    shine: fr.disc(shine, sr),
                })
                .collect(),
            rims: own.edge.map_or(Vec::new(), |edge| {
                berries
                    .iter()
                    .map(|&(_, cc, rr, _, _)| fr.spline(&blob(cc, rr, &edge), true))
                    .collect()
            }),
            outline: outline.as_ref().map(|pts| fr.spline(pts, true)),
        })
    });
    (group(items), geometry)
}

/// A thorn's drawing, and its geometry in the canvas `frame` when one is
/// given.
fn thorn_parts(
    c: &Creature,
    o: &Organ,
    m: &Mood,
    frame: Option<&Frame>,
) -> (Node, Option<OrganShape>) {
    let t = c.o.thorn.expect("a thorn organ has a thorn form");
    let own = match (&c.plant, o.slot) {
        (Some(plant), Some(slot)) => plant.thorns[slot % plant.thorns.len()],
        _ => ThornOwn::PLAIN,
    };
    let l = t.len * o.size * m.bristle * own.len;
    let h = turned(o.h, own.turn);
    let n = [-h[1], h[0]];
    let w = t.len * o.size * 0.3 * own.wide;
    let hook = t.hook + own.hook;
    let tip = [
        o.p[0] + h[0] * l + n[0] * hook * l * o.sign,
        o.p[1] + h[1] * l + n[1] * hook * l * o.sign,
    ];
    let corners = [
        [
            o.p[0] - n[0] * w - h[0] * 2.0,
            o.p[1] - n[1] * w - h[1] * 2.0,
        ],
        tip,
        [
            o.p[0] + n[0] * w - h[0] * 2.0,
            o.p[1] + n[1] * w - h[1] * 2.0,
        ],
    ];
    let node = polygon(
        &corners,
        Style::filled(c.p.thorn, c.p.outline, 1.1, "sp-thorn").round_join(),
    );
    let geometry = frame.map(|fr| {
        OrganShape::Thorn(LThorn {
            outline: [
                fr.point(corners[0]),
                fr.point(corners[1]),
                fr.point(corners[2]),
            ],
        })
    });
    (node, geometry)
}

/// A tendril's drawing, and its geometry in the canvas `frame` when one is
/// given.
fn tendril_parts(
    c: &Creature,
    o: &Organ,
    m: &Mood,
    frame: Option<&Frame>,
) -> (Node, Option<OrganShape>) {
    let t = c.o.tendril.expect("a tendril organ has a tendril form");
    let own = match (&c.plant, o.slot) {
        (Some(plant), Some(slot)) => plant.tendrils[slot % plant.tendrils.len()],
        _ => TendrilOwn::PLAIN,
    };
    let size = t.size * own.size;
    let start = turned(o.h, own.turn);
    let n = 14;
    let mut pts = vec![o.p];
    // A tendril coils tighter for the night and hangs slack when the
    // creature wilts. Close to the ground it coils upwards.
    let coil = t.coil
        * clamp(
            1.0 + 0.5 * m.fold - 0.45 * max(0.0, m.droop) + if m.droop < 0.0 { 0.15 } else { 0.0 },
            0.35,
            1.7,
        )
        * own.coil;
    let low = o.p[1] > m.floor - size * o.size * 1.2;
    let turn = if low {
        if start[0] > 0.0 {
            -1.0
        } else {
            1.0
        }
    } else {
        o.sign
    };
    let mut h = if low {
        grounded(o.p, start, size * o.size, m.floor - 3.0)
    } else {
        start
    };
    let mut q = o.p;
    for i in 1..=n {
        let tt = f64::from(i) / f64::from(n);
        let step = size * o.size * 0.22 * (1.0 - 0.55 * tt);
        h = rot(
            h,
            turn * coil * (0.1 + 0.62 * tt) * (1.0 + own.early * (1.0 - 2.0 * tt))
                - turn * own.sway * (1.0 - tt),
        );
        if m.droop > 0.0 && !low {
            h = toward(h, DOWN, 0.12 * m.droop, o.sign);
        }
        q = [q[0] + h[0] * step, q[1] + h[1] * step];
        pts.push(q);
    }
    let node = curve_v(&pts, Style::line(c.p.leaf_dark, 2.4, "sp-tendril"));
    let geometry = frame.map(|fr| {
        OrganShape::Tendril(Line {
            points: fr.points(&pts),
            width: 2.4,
        })
    });
    (node, geometry)
}

/// The items one organ draws, as a group or a single item.
pub(crate) fn organ_item(c: &Creature, o: &Organ, m: &Mood) -> Node {
    organ_parts(c, o, m, None).0
}

/// The items one organ draws, and its geometry in the canvas `frame` when
/// one is given.
pub(crate) fn organ_parts(
    c: &Creature,
    o: &Organ,
    m: &Mood,
    frame: Option<&Frame>,
) -> (Node, Option<OrganShape>) {
    match o.kind {
        'L' => leaf_parts(c, o, m, frame),
        'U' => flower_parts(c, o, m, frame),
        'K' => fruit_parts(c, o, m, frame),
        'T' => thorn_parts(c, o, m, frame),
        _ => tendril_parts(c, o, m, frame),
    }
}

/// The lobes of a rosette: how many, how long against the body's
/// half-width, how wide, and how blunt.
#[derive(Clone, Debug)]
pub(crate) struct Lobes {
    pub(crate) n: u32,
    pub(crate) len: f64,
    pub(crate) wide: f64,
    pub(crate) round: f64,
    /// Where each lobe joins the body.
    pub(crate) at: Vec<V>,
    /// How each lobe differs from the others.
    pub(crate) own: Vec<LobeOwn>,
    /// Each lobe at rest as four points, for telling whether a point is in
    /// the head.
    pub(crate) quads: Vec<[V; 4]>,
}

/// How one lobe differs from the rosette's own: its length and width, each a
/// factor, and how far it is turned, in radians.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LobeOwn {
    pub(crate) len: f64,
    pub(crate) wide: f64,
    pub(crate) turn: f64,
}

impl Lobes {
    /// The direction lobe `j` grows in: half a step round from the top, so
    /// that no lobe stands on the crown.
    fn dir(&self, j: usize) -> V {
        rot(UP, TAU * (j as f64 + 0.5) / f64::from(self.n))
    }

    /// The longest lobe against the rosette's own length.
    pub(crate) fn longest(&self) -> f64 {
        self.own.iter().fold(1.0, |m, l| max(m, l.len))
    }
}

pub(crate) fn build_lobes(r: &Reader<'_>, body_w: f64, body_top: f64, body_h: f64) -> Lobes {
    let o = dna::EXTRA;
    let n = 7 + r.one(o, 6);
    let mut lobes = Lobes {
        n,
        len: r.lin(o + 1, 0.42, 0.7),
        wide: r.lin(o + 2, 0.34, 0.5),
        round: [0.85, 0.2, 0.5][r.pick(o + 4, &[3, 2, 2])],
        at: Vec::new(),
        own: vec![
            LobeOwn {
                len: 1.0,
                wide: 1.0,
                turn: 0.0,
            };
            n as usize
        ],
        quads: Vec::new(),
    };
    lobes.at = (0..n as usize)
        .map(|j| {
            let v = lobes.dir(j);
            [
                v[0] * body_w * 0.82,
                body_top + body_h / 2.0 + v[1] * body_h * 0.41,
            ]
        })
        .collect();
    lobes.quads = lobe_quads(&lobes, body_w);
    lobes
}

/// The lobes at rest as four points each: where a lobe joins the body, its
/// tip, and its two sides where it is widest.
pub(crate) fn lobe_quads(x: &Lobes, body_w: f64) -> Vec<[V; 4]> {
    (0..x.n as usize)
        .map(|j| {
            let own = x.own[j];
            let v = turned(x.dir(j), own.turn);
            let at = x.at[j];
            let len = body_w * x.len;
            let wid = min(len * x.wide, 3.4 * (body_w + len * 0.4) / f64::from(x.n)) * own.wide;
            let len = len * own.len;
            let mid = [at[0] + v[0] * len * 0.6, at[1] + v[1] * len * 0.6];
            [
                at,
                [mid[0] - v[1] * wid, mid[1] + v[0] * wid],
                [at[0] + v[0] * len, at[1] + v[1] * len],
                [mid[0] + v[1] * wid, mid[1] - v[0] * wid],
            ]
        })
        .collect()
}

/// The lobes `x` of a body `w` wide to each side in one mood: where each
/// starts, its direction, its length and its half-width, and how blunt they
/// all are.
fn lobes_in(x: &Lobes, w: f64, m: &Mood) -> (Vec<(V, V, f64, f64)>, f64) {
    let spiky = m.bristle > 1.5;
    let open = if m.fold > 0.5 {
        0.6
    } else if m.droop > 0.5 {
        0.88
    } else if m.droop < -0.3 {
        1.12
    } else {
        1.0
    };
    let len = w * x.len * open * if spiky { 1.08 } else { 1.0 };
    let wid = min(len * x.wide, 3.4 * (w + len * 0.4) / f64::from(x.n))
        * if spiky {
            0.6
        } else if m.fold > 0.5 {
            0.85
        } else {
            1.0
        };
    let round = if spiky { 0.0 } else { x.round };
    let lobes = (0..x.n as usize)
        .map(|j| {
            let own = x.own[j];
            let v0 = turned(x.dir(j), own.turn);
            let mut v = v0;
            if m.droop > 0.0 {
                v = toward(
                    v,
                    DOWN,
                    m.droop * 0.45,
                    if v0[0] >= 0.0 { 1.0 } else { -1.0 },
                );
            }
            (x.at[j], v, len * own.len, wid * own.wide)
        })
        .collect();
    (lobes, round)
}

/// The crease down the middle of a lobe that starts at `at` and is `len`
/// long along `v`.
fn crease_of(at: V, v: V, len: f64) -> [V; 2] {
    [
        [at[0] + v[0] * len * 0.3, at[1] + v[1] * len * 0.3],
        [at[0] + v[0] * len * 0.74, at[1] + v[1] * len * 0.74],
    ]
}

/// The lobes `x` of a body `w` wide to each side as geometry in the canvas
/// `frame`, in one mood.
pub(crate) fn lobe_layout(x: &Lobes, w: f64, m: &Mood, frame: &Frame) -> LLobes {
    let (lobes, round) = lobes_in(x, w, m);
    LLobes {
        lobes: lobes
            .iter()
            .map(|&(at, v, len, wid)| frame.lens(at, v, len, wid, round))
            .collect(),
        creases: lobes
            .iter()
            .map(|&(at, v, len, _)| frame.segment(crease_of(at, v, len)))
            .collect(),
        crease_width: 1.4,
    }
}

/// The lobes in one mood: shapes welded to the body, and the crease down the
/// middle of each.
pub(crate) fn lobe_shapes(c: &Creature, m: &Mood) -> (Vec<(PathD, Bx)>, Node) {
    let x = c.lobes.as_ref().expect("only a rosette has lobes");
    let (lobes, round) = lobes_in(x, c.b.w, m);
    let mut shapes = Vec::new();
    let mut creases = PathD::default();
    let mut bx = None;
    for &(at, v, len, wid) in &lobes {
        let (zd, _, zb) = lens_parts(at, v, len, wid, round);
        shapes.push((zd, zb));
        let [a, b] = crease_of(at, v, len);
        creases.push_line(a, b);
        bx = join_box(bx, Some(zb));
    }
    let crease = path_item(
        creases,
        bx.expect("a rosette has lobes"),
        Style::line(c.p.tone_down, 1.4, "sp-lobe-crease").round_cap(),
    );
    (shapes, crease)
}
