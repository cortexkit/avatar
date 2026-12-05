//! The box against the algorithm it grew from, kept here as it was: the
//! old slot limits, which refuse a layer whose scale offsets add up to 1
//! or more and so leave such a creature to the reach box, and the plain
//! walk over every vertex for each round of the planted chains' check. It
//! shares only the layer sums and the strays, which did not change.
//! Wherever the old algorithm gives a box, the box must be the same to the
//! bit.

use std::fs;
use std::path::{Path, PathBuf};

use avatar_svg::wild::{probe_genome, Generation, GENOME_LEN};

use super::{bound, strays, Strays};
use crate::model::{Bounds, BuildOptions, Model, Skin};
use crate::motion::math::{DEG, V3};
use crate::motion::planted::{CHAIN_TURN, FLOOR_GIVE};
use crate::motion::FloorRule;

/// The old algorithm: the slot limits as they were, which refuse a scale
/// offset sum of 1 or more, then the plain walk over every vertex, with
/// the chains checked again until none is added, each round walking every
/// vertex and every chain.
mod reference {
    use super::*;
    use crate::model::bound::{largest, magnitude, Layer, Limit};
    use crate::motion::{Mode, TrackPath};

    /// [`Limit::scaled`] as it was: `None` from a sum of 1.
    fn scaled(limit: &mut Limit, sum: f64) -> Option<()> {
        if sum >= 1.0 {
            return None;
        }
        limit.lo *= 1.0 - sum;
        limit.hi /= 1.0 - sum;
        Some(())
    }

    fn slot_limits(model: &Model) -> Option<Vec<Limit>> {
        let n = model.bones.len();
        let motion = &model.motion;

        let mut posture = vec![Layer::default(); n];
        for mood in &motion.moods {
            let mut layers = vec![Layer::default(); n];
            let mut shift = vec![[0.0_f64; 3]; n];
            for o in &mood.offsets {
                let layer = &mut layers[o.bone];
                layer.angle += o.rotation[0].abs() + o.rotation[1].abs() + o.rotation[2].abs();
                layer.scale += o.scale[0].abs().max(o.scale[1].abs()).max(o.scale[2].abs());
                for k in 0..3 {
                    shift[o.bone][k] += o.translation[k];
                }
            }
            for b in 0..n {
                layers[b].shift = [shift[b].map(|v| v.min(0.0)), shift[b].map(|v| v.max(0.0))];
                posture[b] = posture[b].max(layers[b]);
            }
        }
        let loops = largest(&motion.loops, Mode::Add, n);
        let added = largest(&motion.reactions, Mode::Add, n);
        let mut limits = vec![Limit::REST; n];
        for (b, limit) in limits.iter_mut().enumerate() {
            for layer in [posture[b], loops[b], added[b]] {
                limit.angle += layer.angle;
                for k in 0..3 {
                    limit.shift[0][k] += layer.shift[0][k];
                    limit.shift[1][k] += layer.shift[1][k];
                }
                scaled(limit, layer.scale)?;
            }
        }

        let quarter = 0.5 * std::f64::consts::PI;
        for clip in &motion.reactions {
            for track in clip.tracks.iter().filter(|t| t.mode == Mode::Set) {
                let range = track.range(clip.looping, clip.duration);
                let m = magnitude(range);
                let limit = &mut limits[track.bone];
                match track.path {
                    TrackPath::Rotation => {
                        let target = m[0] + m[1] + m[2];
                        limit.angle = if limit.angle < quarter && target < quarter {
                            limit.angle.max(target)
                        } else {
                            std::f64::consts::PI
                        };
                    }
                    TrackPath::Translation => {
                        for k in 0..3 {
                            limit.shift[0][k] = limit.shift[0][k].min(range[0][k]);
                            limit.shift[1][k] = limit.shift[1][k].max(range[1][k]);
                        }
                    }
                    TrackPath::Scale => {
                        let s = m[0].max(m[1]).max(m[2]);
                        limit.lo = limit.lo.min(1.0 - s);
                        limit.hi = limit.hi.max(1.0 + s);
                    }
                }
            }
        }

        match &motion.floor {
            FloorRule::Lift => {
                for arm in &motion.arms {
                    limits[arm.upper].angle += 0.6 * std::f64::consts::PI;
                }
                if let Some(bone) = motion.exhaust {
                    let thrust = motion.moods.iter().map(|m| m.thrust).fold(0.0, f64::max);
                    limits[bone].lo = limits[bone].lo.min(0.0);
                    limits[bone].hi = limits[bone].hi.max(thrust);
                }
            }
            FloorRule::Planted(rule) => {
                let body = &mut limits[rule.body];
                body.lo = body.lo.clamp(1.0 - rule.squash, 1.0 + rule.squash);
                body.hi = body.hi.clamp(1.0 - rule.squash, 1.0 + rule.squash);
            }
        }
        Some(limits)
    }

    fn length(v: [f64; 3]) -> f64 {
        (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
    }

    fn vertices(
        model: &Model,
        s: &Strays,
        mut each: impl FnMut(V3, [V3; 2], &dyn Fn(usize) -> bool),
    ) {
        let bones = &model.bones;
        let away = |b: usize, y: [f64; 3]| {
            let j = bones[b].joint;
            s.joint[b] + s.linear[b] * length([y[0] - j[0], y[1] - j[1], y[2] - j[2]])
        };
        for part in &model.parts {
            for (i, y) in part.mesh.positions.iter().enumerate() {
                match &part.skin {
                    Skin::Rigid { bone } => {
                        let r = away(*bone, *y);
                        let [lo, hi] = s.root;
                        each(*y, [lo.map(|v| v - r), hi.map(|v| v + r)], &|b| b == *bone);
                    }
                    Skin::Skinned { joints, weights } => {
                        let (js, ws) = (joints[i], weights[i]);
                        let (mut r, mut sum) = (0.0, 0.0);
                        for k in 0..4 {
                            if ws[k] != 0.0 {
                                r += ws[k].abs() * away(js[k] as usize, *y);
                                sum += ws[k];
                            }
                        }
                        let r = r + (sum - 1.0).abs() * length(*y);
                        let [lo, hi] = s.root;
                        let carried = |k: usize| {
                            let (a, b) = (sum * lo[k], sum * hi[k]);
                            (a.min(b), a.max(b))
                        };
                        let moved = |b: usize| (0..4).any(|k| ws[k] != 0.0 && js[k] as usize == b);
                        each(
                            *y,
                            [
                                [0, 1, 2].map(|k| carried(k).0 - r),
                                [0, 1, 2].map(|k| carried(k).1 + r),
                            ],
                            &moved,
                        );
                    }
                }
            }
        }
    }

    pub(super) fn bound(model: &Model) -> Option<Bounds> {
        let base = slot_limits(model)?;
        let chains = match &model.motion.floor {
            FloorRule::Planted(rule) => rule.chains.as_slice(),
            FloorRule::Lift => &[],
        };
        let mut turned = vec![false; chains.len()];
        let (mut lo, mut hi) = loop {
            let mut limits = base.clone();
            for (chain, _) in chains.iter().zip(&turned).filter(|(_, t)| **t) {
                limits[chain.bones[0]].angle += CHAIN_TURN * DEG;
            }
            let s = strays(model, &limits)?;
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            let mut lowest = vec![f64::INFINITY; chains.len()];
            vertices(model, &s, |y, [down, up], moved| {
                for k in 0..3 {
                    lo[k] = lo[k].min(y[k] + down[k]);
                    hi[k] = hi[k].max(y[k] + up[k]);
                }
                for (c, chain) in chains.iter().enumerate() {
                    if !turned[c] && chain.bones.iter().any(|b| moved(*b)) {
                        lowest[c] = lowest[c].min(y[1] + down[1]);
                    }
                }
            });
            let mut added = false;
            for (c, low) in lowest.iter().enumerate() {
                if !turned[c] && *low < -FLOOR_GIVE + 1e-9 {
                    turned[c] = true;
                    added = true;
                }
            }
            if !added {
                break (lo, hi);
            }
        };
        if matches!(model.motion.floor, FloorRule::Lift) {
            hi[1] += (-lo[1]).max(0.0);
        }
        let slack = 1e-9 * (1.0 + lo.iter().chain(&hi).fold(0.0_f64, |a, v| a.max(v.abs())));
        lo = lo.map(|v| v - slack);
        hi = hi.map(|v| v + slack);
        let finite = lo.iter().chain(&hi).all(|v| v.is_finite());
        (finite && (0..3).all(|k| lo[k] <= hi[k])).then_some(Bounds { lo, hi })
    }
}

/// The probe genomes built for every type at every version it builds,
/// beside the corpus rows: seeds 0 to 15, and 19, whose Sprout's mood
/// grows its petals to more than twice their size.
fn probe_seeds() -> impl Iterator<Item = u64> {
    (0..16).chain([19])
}

/// One creature type at one of its versions.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Robot,
    Wild(Generation),
    WildPlus(avatar_wild_plus::Version),
    PixelCritters(crate::pixel_critters::Version),
    Sprouts(avatar_sprouts::layout::Version),
    KnittedToys(avatar_knitted_toys::layout::Version),
}

impl Kind {
    fn build(self, genome: &[u8; GENOME_LEN]) -> Model {
        let options = BuildOptions::untextured();
        let built = match self {
            Kind::Robot => return crate::robot::build_with(genome, options),
            Kind::Wild(g) => crate::wild::build_with(genome, g, options).map_err(|e| e.to_string()),
            Kind::WildPlus(v) => {
                crate::wild_plus::build_with(genome, v, options).map_err(|e| e.to_string())
            }
            Kind::PixelCritters(v) => return crate::pixel_critters::build_with(genome, v, options),
            Kind::Sprouts(v) => {
                crate::sprouts::build_with(genome, v, options).map_err(|e| e.to_string())
            }
            Kind::KnittedToys(v) => {
                crate::knitted_toys::build_with(genome, v, options).map_err(|e| e.to_string())
            }
        };
        built.unwrap_or_else(|e| panic!("{self:?}: a corpus or probe genome builds: {e}"))
    }
}

/// A type: its corpus under `vectors/`, what a corpus row at a version is
/// built as, and what every probe genome is built as.
struct Type {
    corpus: &'static str,
    row: fn(u32) -> Kind,
    probes: &'static [Kind],
}

/// Every type. A small robot has one version; a Wild corpus row at
/// version 1 or 2, which has no 3D build, is built at version 3 as the Wild
/// tests build it.
fn types() -> [Type; 6] {
    use crate::pixel_critters::Version as Pixel;
    use avatar_knitted_toys::layout::Version as Knitted;
    use avatar_sprouts::layout::Version as Sprouts;
    use avatar_wild_plus::Version as WildPlus;
    [
        Type {
            corpus: "small-robots",
            row: |_| Kind::Robot,
            probes: &[Kind::Robot],
        },
        Type {
            corpus: "wild",
            row: |v| {
                Kind::Wild(if v == 4 {
                    Generation::V4
                } else {
                    Generation::V3
                })
            },
            probes: &[Kind::Wild(Generation::V3), Kind::Wild(Generation::V4)],
        },
        Type {
            corpus: "wild-plus",
            row: |v| Kind::WildPlus(if v == 1 { WildPlus::V1 } else { WildPlus::V2 }),
            probes: &[Kind::WildPlus(WildPlus::V1), Kind::WildPlus(WildPlus::V2)],
        },
        Type {
            corpus: "pixel-critters",
            row: |v| Kind::PixelCritters(if v == 1 { Pixel::V1 } else { Pixel::V2 }),
            probes: &[
                Kind::PixelCritters(Pixel::V1),
                Kind::PixelCritters(Pixel::V2),
            ],
        },
        Type {
            corpus: "sprouts",
            row: |v| Kind::Sprouts(if v == 1 { Sprouts::V1 } else { Sprouts::V2 }),
            probes: &[Kind::Sprouts(Sprouts::V1), Kind::Sprouts(Sprouts::V2)],
        },
        Type {
            corpus: "knitted-toys",
            row: |v| Kind::KnittedToys(if v == 1 { Knitted::V1 } else { Knitted::V2 }),
            probes: &[
                Kind::KnittedToys(Knitted::V1),
                Kind::KnittedToys(Knitted::V2),
            ],
        },
    ]
}

/// The repository's `vectors/` directory.
fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

/// The genome stored as `vectors/wild/<id>.hex`.
fn read_genome(id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = vectors().join(format!("wild/{id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(
        hex.len(),
        2 * GENOME_LEN,
        "{} holds one genome",
        path.display()
    );
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome files are hex");
    }
    genome
}

/// One genome built as one kind, labelled.
struct Case {
    label: String,
    kind: Kind,
    genome: Box<[u8; GENOME_LEN]>,
}

/// Every type's corpus rows at their versions, each once, then the probe
/// genomes ([`probe_seeds`]) as every kind the type's probes are built as.
fn cases() -> Vec<Case> {
    let mut out: Vec<Case> = Vec::new();
    for t in types() {
        let list = vectors().join(t.corpus).join("corpus.tsv");
        let text =
            fs::read_to_string(&list).unwrap_or_else(|e| panic!("read {}: {e}", list.display()));
        let mut rows: Vec<(String, Kind)> = Vec::new();
        for line in text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let columns: Vec<&str> = line.split('\t').collect();
            let version: u32 = columns[2]
                .trim()
                .parse()
                .unwrap_or_else(|e| panic!("{}: a row's version {line:?}: {e}", t.corpus));
            let row = (columns[0].to_owned(), (t.row)(version));
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        for (id, kind) in rows {
            out.push(Case {
                label: format!("{}/corpus/{id}/{kind:?}", t.corpus),
                kind,
                genome: read_genome(&id),
            });
        }
        for seed in probe_seeds() {
            for &kind in t.probes {
                out.push(Case {
                    label: format!("{}/probe/{seed}/{kind:?}", t.corpus),
                    kind,
                    genome: Box::new(probe_genome(seed)),
                });
            }
        }
    }
    out
}

/// The box's values as bits, so that equal means bit for bit.
fn bits(b: Option<Bounds>) -> Option<[u64; 6]> {
    b.map(|b| {
        let [lo, hi] = [b.lo, b.hi].map(|v| v.map(f64::to_bits));
        [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
    })
}

/// For every type's corpus rows at their versions and the probe genomes
/// ([`probe_seeds`]) at every version, a box is worked out without the
/// reach box. Where the old algorithm gave one, it is that box bit for
/// bit; where it gave none, as for a Sprout whose coat a mood shrinks to
/// nothing or whose petals it grows past twice their size, the new box
/// holds the reach box on every side.
#[test]
fn the_box_is_the_old_one_bit_for_bit_or_holds_the_reach_box() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    let cases = cases();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let new_boxes = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let model = case.kind.build(&case.genome);
                    let (new, old) = (bound(&model), reference::bound(&model));
                    let failure = match (new, old) {
                        (None, _) => Some("no box is worked out".to_owned()),
                        (Some(_), Some(_)) => (bits(new) != bits(old))
                            .then(|| format!("the box is {new:?} where it was {old:?}")),
                        (Some(b), None) => {
                            new_boxes.fetch_add(1, Ordering::Relaxed);
                            let reach = model.reach();
                            (0..3)
                                .any(|k| b.lo[k] > reach.lo[k] || reach.hi[k] > b.hi[k])
                                .then(|| {
                                    format!("the box {b:?} does not hold the reach box {reach:?}")
                                })
                        }
                    };
                    if let Some(failure) = failure {
                        let mut failures = failures.lock().expect("no test thread panics");
                        failures.push(format!("{}: {failure}", case.label));
                    }
                }
            });
        }
    });
    let failures = failures.into_inner().expect("no test thread panics");
    assert!(
        failures.is_empty(),
        "{} of {} cases fail:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
    // The Sprouts the old algorithm left to the reach box are among the
    // cases, so new boxes were checked.
    assert!(
        new_boxes.into_inner() > 0,
        "no case was left to the reach box by the old algorithm"
    );
}
