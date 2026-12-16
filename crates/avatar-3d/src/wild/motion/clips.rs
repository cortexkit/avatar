//! The Wild creature's reactions and status loops.
//!
//! Rotation keys are written in degrees and stored in radians, translations
//! in model units (H is the creature's rest height) and scale keys as
//! factors minus one. Trunk rotation keys are given once and stored half on
//! `body`, half on `chest`, scaled by the gain and their roll by the roll
//! cap; head keys are scaled by the gain (see the parent module).
//!
//! Each reaction's channel is a value always present, whatever limbs the
//! creature has, and largest at its peak:
//!
//! - hello: the head's turn toward the camera, held through the wave;
//! - ask: the trunk's lean toward the viewer, held through the question;
//! - done: the root's height, highest at the jump's apex;
//! - blocked: the trunk's squash, deepest at the second stomp, or at
//!   version 5 deepest in the sigh;
//! - poke: the startled blink.

use avatar_svg::wild::layout::Side;
use avatar_svg::Mood;

use super::{
    hand_candidates, sign, HandKind, Rig, RigLimb, EAR_HAND_SHARE, HANDS, LOBE_SHARE, WELDED_AMP,
    WELDED_ROOT_SHARE,
};
use crate::inflated::{choose_hand, HandCandidate};
use crate::motion::math::{DEG, V3};
use crate::motion::{Channel, Clip, Keys, Mode, Track, TrackPath};
use crate::wild::LimbKind;

const Z: V3 = [0.0; 3];

/// The side nearer the stage camera, which one-sided gestures use.
const CAMERA: Side = Side::Right;

/// The other side.
fn other(side: Side) -> Side {
    match side {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
    }
}

/// A track from keys whose rotations are in degrees.
fn track(bone: usize, path: TrackPath, mode: Mode, keys: &[(f64, V3)]) -> Track {
    let k = if path == TrackPath::Rotation {
        DEG
    } else {
        1.0
    };
    let keys: Vec<(f64, V3)> = keys.iter().map(|(t, v)| (*t, v.map(|x| x * k))).collect();
    Track::new(bone, path, mode, &keys)
}

/// Scalar keys.
fn keys(k: &[(f64, f64)]) -> Keys {
    k.iter().map(|(t, v)| [*t, *v]).collect()
}

/// A volume-keeping squash key: `y` up, half as much in across.
fn sq(t: f64, y: f64) -> (f64, V3) {
    (t, [-0.5 * y, y, -0.5 * y])
}

/// A key of a translation along y.
fn ty(t: f64, y: f64) -> (f64, V3) {
    (t, [0.0, y, 0.0])
}

/// What a gesture made with a hand uses on one side.
enum Hand<'a> {
    Limb(&'a RigLimb),
    Lobe { side: f64, bone: usize },
    Ear(&'a RigLimb),
}

/// Writes the clips of one creature.
pub(in crate::wild) struct Author<'a> {
    h: f64,
    g: f64,
    roll: f64,
    root: usize,
    body: usize,
    chest: usize,
    head: usize,
    limbs: &'a [RigLimb],
    /// Every limb and lobe arm that may serve as a hand.
    hands: Vec<HandCandidate<HandKind>>,
    /// The side, ±1 in x, that leads the creature's one-sided gestures.
    lead: f64,
    /// For version 5, which draws Blocked as worried waiting rather than
    /// anger, the side, ±1 in x, its Blocked face glances to: the viewer's
    /// right, +1, as `avatar_svg::wild::mood::gaze_at` moves the pupils.
    /// `None` for the earlier versions.
    blocked_waits: Option<f64>,
}

impl<'a> Author<'a> {
    pub fn new(rig: &'a Rig, g: f64, roll: f64, lead: f64) -> Self {
        Self {
            h: rig.height,
            g,
            roll,
            root: rig.trunk.root,
            body: rig.trunk.body,
            chest: rig.trunk.chest,
            head: rig.trunk.head,
            limbs: &rig.limbs,
            hands: hand_candidates(&rig.limbs, &rig.lobes),
            lead,
            blocked_waits: rig.blocked_waits.then_some(1.0),
        }
    }

    fn of_kind(&self, kind: LimbKind) -> impl Iterator<Item = &'a RigLimb> {
        self.limbs.iter().filter(move |l| l.kind == kind)
    }

    /// The hand on `side`, if the creature has one there: the first of
    /// [`HANDS`] it has on that side.
    fn hand(&self, side: Side) -> Option<Hand<'a>> {
        let hand = &self.hands[choose_hand(&HANDS, &self.hands, side)?];
        Some(match hand.kind {
            HandKind::Side => Hand::Limb(&self.limbs[hand.index]),
            HandKind::Lobe => Hand::Lobe {
                side: sign(side),
                bone: hand.bone,
            },
            HandKind::Ear => Hand::Ear(&self.limbs[hand.index]),
        })
    }

    /// The bones and turns, in degrees, a turn `v` of a limb at its root
    /// becomes: all on the root bone for a layered limb; for a welded limb
    /// [`WELDED_AMP`] of it, split between the root bone and the next.
    pub fn root_turn(&self, limb: &RigLimb, v: V3) -> Vec<(usize, V3)> {
        if limb.welded {
            let a = WELDED_AMP;
            vec![
                (limb.bones[0], v.map(|x| x * a * WELDED_ROOT_SHARE)),
                (limb.bones[1], v.map(|x| x * a * (1.0 - WELDED_ROOT_SHARE))),
            ]
        } else {
            vec![(limb.bones[0], v)]
        }
    }

    /// Tracks turning `limb` at its root by keys `(t, a, b)`: `a` degrees
    /// upward about z and `b` degrees about x.
    fn limb_turn(&self, limb: &RigLimb, k: &[(f64, f64, f64)], mode: Mode) -> Vec<Track> {
        let s = sign(limb.side);
        let shares = self.root_turn(limb, [1.0, 1.0, 1.0]);
        shares
            .into_iter()
            .map(|(bone, share)| {
                let keys: Vec<(f64, V3)> = k
                    .iter()
                    .map(|&(t, a, b)| (t, [b * share[0], 0.0, a * s * share[2]]))
                    .collect();
                track(bone, TrackPath::Rotation, mode, &keys)
            })
            .collect()
    }

    /// An additive swing of `limb` upward by keys `(t, a)` degrees, on the
    /// bone a wave turns: the middle one of a layered limb, the last of a
    /// welded one, whose middle bone the lift holds.
    fn limb_wave(&self, limb: &RigLimb, k: &[(f64, f64)]) -> Track {
        let (bone, amp) = if limb.welded {
            (limb.bones[2], WELDED_AMP)
        } else {
            (limb.bones[1], 1.0)
        };
        let s = sign(limb.side) * amp;
        let keys: Vec<(f64, V3)> = k.iter().map(|&(t, a)| (t, [0.0, 0.0, a * s])).collect();
        track(bone, TrackPath::Rotation, Mode::Add, &keys)
    }

    /// The hand on `side` lifted by keys `(t, a)` degrees.
    fn lift(&self, side: Side, k: &[(f64, f64)], mode: Mode) -> Vec<Track> {
        match self.hand(side) {
            Some(Hand::Limb(l)) => {
                let k: Vec<_> = k.iter().map(|&(t, a)| (t, a, 0.0)).collect();
                self.limb_turn(l, &k, mode)
            }
            Some(Hand::Lobe { side, bone }) => {
                let keys: Vec<(f64, V3)> = k
                    .iter()
                    .map(|&(t, a)| (t, [0.0, 0.0, a * LOBE_SHARE * side]))
                    .collect();
                vec![track(bone, TrackPath::Rotation, mode, &keys)]
            }
            Some(Hand::Ear(l)) => {
                let k: Vec<_> = k
                    .iter()
                    .map(|&(t, a)| (t, a * EAR_HAND_SHARE, 0.0))
                    .collect();
                self.limb_turn(l, &k, mode)
            }
            None => Vec::new(),
        }
    }

    /// The hand on `side` waved by additive keys `(t, a)` degrees.
    fn wave(&self, side: Side, k: &[(f64, f64)]) -> Vec<Track> {
        match self.hand(side) {
            Some(Hand::Limb(l)) | Some(Hand::Ear(l)) => vec![self.limb_wave(l, k)],
            Some(Hand::Lobe { side, bone }) => {
                let keys: Vec<(f64, V3)> = k
                    .iter()
                    .map(|&(t, a)| (t, [0.0, 0.0, a * LOBE_SHARE * side]))
                    .collect();
                vec![track(bone, TrackPath::Rotation, Mode::Add, &keys)]
            }
            None => Vec::new(),
        }
    }

    /// Every ear but those used as hands on `hands`, turned by keys
    /// `(t, a, b)`.
    fn ears(&self, k: &[(f64, f64, f64)], mode: Mode, hands: &[Side]) -> Vec<Track> {
        let used: Vec<usize> = hands
            .iter()
            .filter_map(|&s| match self.hand(s) {
                Some(Hand::Ear(l)) => Some(l.bones[0]),
                _ => None,
            })
            .collect();
        self.of_kind(LimbKind::Ear)
            .filter(|l| !used.contains(&l.bones[0]))
            .flat_map(|l| self.limb_turn(l, k, mode))
            .collect()
    }

    /// Every side limb turned by keys `(t, a)`.
    fn sides(&self, k: &[(f64, f64)], mode: Mode) -> Vec<Track> {
        let k: Vec<_> = k.iter().map(|&(t, a)| (t, a, 0.0)).collect();
        self.of_kind(LimbKind::Side)
            .flat_map(|l| self.limb_turn(l, &k, mode))
            .collect()
    }

    /// The trunk's additive turn by keys in degrees: half on `body`, half
    /// on `chest`, scaled by the gain, the roll also by the roll cap. The
    /// body's track comes first.
    fn trunk(&self, k: &[(f64, V3)]) -> [Track; 2] {
        let (g, roll) = (self.g, self.roll);
        let keys: Vec<(f64, V3)> = k
            .iter()
            .map(|(t, v)| (*t, [v[0] * g / 2.0, v[1] * g / 2.0, v[2] * g * roll / 2.0]))
            .collect();
        [
            track(self.body, TrackPath::Rotation, Mode::Add, &keys),
            track(self.chest, TrackPath::Rotation, Mode::Add, &keys),
        ]
    }

    /// The head's additive turn by keys in degrees, scaled by the gain.
    fn head(&self, k: &[(f64, V3)]) -> Track {
        let keys: Vec<(f64, V3)> = k.iter().map(|(t, v)| (*t, v.map(|x| x * self.g))).collect();
        track(self.head, TrackPath::Rotation, Mode::Add, &keys)
    }

    /// The root's additive rise by keys `(t, share of H)`.
    fn hop(&self, k: &[(f64, f64)]) -> Track {
        let keys: Vec<(f64, V3)> = k.iter().map(|&(t, y)| ty(t, y * self.h)).collect();
        track(self.root, TrackPath::Translation, Mode::Add, &keys)
    }

    /// The trunk's additive squash by keys `(t, y)`.
    fn squash(&self, k: &[(f64, f64)]) -> Track {
        let keys: Vec<(f64, V3)> = k.iter().map(|&(t, y)| sq(t, y)).collect();
        track(self.body, TrackPath::Scale, Mode::Add, &keys)
    }

    fn clip(name: &'static str, duration: f64, tracks: Vec<Track>, envelope: [f64; 2]) -> Clip {
        Clip {
            name,
            duration,
            looping: false,
            envelope,
            tracks,
            blink: Vec::new(),
            glow: Vec::new(),
            wide: Vec::new(),
            face: None,
            peak: None,
            channel: None,
        }
    }

    /// The five reactions, in [`crate::motion::REACTIONS`] order.
    pub fn reactions(&self) -> Vec<Clip> {
        vec![
            self.hello(),
            self.ask(),
            self.done(),
            self.blocked(),
            self.poke(),
        ]
    }

    /// hello: a hop, a clear side-to-side sway leaning toward the viewer,
    /// the head turned and tipped toward the camera, the happy face, and
    /// the camera-side hand raised and waved three times; the peak, raised
    /// and mid-wave, holds from 0.35 s to 1.2 s.
    fn hello(&self) -> Clip {
        let held = [-4.0, 8.0, -8.0];
        let mut tracks = vec![self.head(&[(0.0, Z), (0.35, held), (1.2, held), (1.6, Z)])];
        tracks.push(self.hop(&[
            (0.0, 0.0),
            (0.1, 0.0),
            (0.26, 0.06),
            (0.42, 0.0),
            (1.6, 0.0),
        ]));
        tracks.push(self.squash(&[
            (0.0, 0.0),
            (0.1, -0.06),
            (0.26, 0.05),
            (0.44, -0.05),
            (0.6, 0.0),
            (1.6, 0.0),
        ]));
        tracks.extend(self.trunk(&[
            (0.0, Z),
            (0.3, [6.0, 8.0, 9.0]),
            (0.6, [6.0, -8.0, -9.0]),
            (0.9, [6.0, 8.0, 9.0]),
            (1.2, [5.0, -6.0, -7.0]),
            (1.6, Z),
        ]));
        tracks.extend(self.ears(&[(0.0, 12.0, -6.0)], Mode::Set, &[CAMERA]));
        tracks.extend(self.lift(CAMERA, &[(0.0, 70.0)], Mode::Set));
        tracks.extend(self.wave(
            CAMERA,
            &[
                (0.0, 0.0),
                (0.35, 0.0),
                (0.5, 22.0),
                (0.68, -22.0),
                (0.86, 22.0),
                (1.04, -22.0),
                (1.2, 0.0),
                (1.6, 0.0),
            ],
        ));
        let mut c = Self::clip("hello", 1.6, tracks, [0.3, 0.35]);
        c.face = Some(Mood::Happy);
        c.peak = Some(0.6);
        c.channel = Some(Channel::Track {
            track: 0,
            component: 1,
            sign: 1.0,
        });
        c
    }

    /// ask: a hop onto its toes, then held from 0.38 s to 1.3 s: stretched
    /// up, leaning 12° toward the viewer and tilted toward the camera, the
    /// head cocked, ears pricked, the waiting face, the camera-side hand
    /// raised high with a small eager bob, the other hand dropped a little.
    fn ask(&self) -> Clip {
        let lean = [12.0, 6.0, -10.0];
        let mut tracks = self
            .trunk(&[(0.0, Z), (0.38, lean), (1.3, lean), (1.7, Z)])
            .to_vec();
        tracks.push(self.hop(&[
            (0.0, 0.0),
            (0.08, 0.0),
            (0.22, 0.08),
            (0.36, 0.0),
            (1.7, 0.0),
        ]));
        tracks.push(self.squash(&[
            (0.0, 0.0),
            (0.07, -0.08),
            (0.22, 0.08),
            (0.38, 0.05),
            (1.3, 0.05),
            (1.7, 0.0),
        ]));
        let cock = [-6.0, 8.0, -6.0];
        tracks.push(self.head(&[(0.0, Z), (0.4, cock), (1.3, cock), (1.7, Z)]));
        tracks.extend(self.ears(&[(0.0, 18.0, -10.0)], Mode::Set, &[CAMERA]));
        tracks.extend(self.lift(CAMERA, &[(0.0, 85.0)], Mode::Set));
        tracks.extend(self.wave(
            CAMERA,
            &[
                (0.0, 0.0),
                (0.45, 0.0),
                (0.6, 12.0),
                (0.75, -6.0),
                (0.9, 10.0),
                (1.05, 0.0),
                (1.7, 0.0),
            ],
        ));
        if matches!(
            self.hand(other(CAMERA)),
            Some(Hand::Limb(_) | Hand::Lobe { .. })
        ) {
            tracks.extend(self.lift(other(CAMERA), &[(0.0, -10.0)], Mode::Set));
        }
        let mut c = Self::clip("ask", 1.7, tracks, [0.3, 0.4]);
        c.face = Some(Mood::Waiting);
        c.peak = Some(0.7);
        c.channel = Some(Channel::Track {
            track: 0,
            component: 0,
            sign: 1.0,
        });
        c
    }

    /// done: a celebration jump. Crouch, spring up stretched with both
    /// hands flung up, land with a squash straight down about the ground
    /// point, eyes squeezed, and settle; the apex, 0.42 of the height up,
    /// is at 0.42 s.
    fn done(&self) -> Clip {
        let times = [0.0, 0.16, 0.24, 0.32, 0.42, 0.52, 0.6, 0.68, 1.3];
        let heights = [0.0, 0.0, 0.52, 0.85, 1.0, 0.85, 0.52, 0.0, 0.0];
        let jump: Vec<(f64, f64)> = times
            .iter()
            .zip(heights)
            .map(|(&t, k)| (t, k * 0.42))
            .collect();
        let mut tracks = vec![self.hop(&jump)];
        tracks.push(self.squash(&[
            (0.0, 0.0),
            (0.14, -0.16),
            (0.24, 0.12),
            (0.42, 0.02),
            (0.62, 0.06),
            (0.71, -0.18),
            (0.84, 0.05),
            (1.0, -0.02),
            (1.3, 0.0),
        ]));
        tracks.extend(self.trunk(&[
            (0.0, Z),
            (0.14, [4.0, 0.0, 0.0]),
            (0.3, [-3.0, 0.0, 0.0]),
            (0.6, Z),
            (1.3, Z),
        ]));
        tracks.push(self.head(&[
            (0.0, Z),
            (0.3, [-6.0, 0.0, 0.0]),
            (0.6, [-4.0, 0.0, 0.0]),
            (0.76, [3.0, 0.0, 0.0]),
            (0.95, [-2.0, 0.0, 0.0]),
            (1.3, Z),
        ]));
        let fling = [(0.2, 65.0), (0.56, 65.0), (0.74, -6.0), (0.95, 4.0)];
        tracks.extend(self.lift(Side::Left, &fling, Mode::Set));
        tracks.extend(self.lift(Side::Right, &fling, Mode::Set));
        tracks.extend(self.ears(
            &[
                (0.0, 0.0, 0.0),
                (0.24, 12.0, 0.0),
                (0.6, 12.0, 0.0),
                (0.74, -16.0, 0.0),
                (0.9, 8.0, 0.0),
                (1.1, 0.0, 0.0),
                (1.3, 0.0, 0.0),
            ],
            Mode::Add,
            &[Side::Left, Side::Right],
        ));
        let mut c = Self::clip("done", 1.3, tracks, [0.2, 0.4]);
        c.blink = keys(&[
            (0.0, 0.0),
            (0.66, 0.0),
            (0.71, 1.0),
            (0.84, 1.0),
            (0.95, 0.0),
        ]);
        c.peak = Some(0.42);
        c.channel = Some(Channel::Track {
            track: 0,
            component: 1,
            sign: 1.0,
        });
        c
    }

    /// blocked: stuck and needs help. Two frustrated stomps with a "no"
    /// shake and the blocked face, then a small slump with ears and hands
    /// drooping and a sighing blink. The second stomp, at 0.46 s, squashes
    /// deepest and is the peak. Version 5 sighs instead
    /// ([`Self::blocked_waiting`]).
    fn blocked(&self) -> Clip {
        if let Some(side) = self.blocked_waits {
            return self.blocked_waiting(side);
        }
        let mut tracks = vec![self.squash(&[
            (0.0, 0.0),
            (0.08, 0.03),
            (0.18, -0.1),
            (0.28, -0.03),
            (0.36, 0.03),
            (0.46, -0.12),
            (0.6, -0.04),
            (0.9, -0.04),
            (1.15, -0.07),
            (1.45, -0.07),
            (1.7, 0.0),
        ])];
        tracks.push(self.hop(&[
            (0.0, 0.0),
            (0.08, 0.035),
            (0.18, 0.0),
            (0.36, 0.035),
            (0.46, 0.0),
            (1.7, 0.0),
        ]));
        tracks.extend(self.trunk(&[
            (0.0, Z),
            (0.12, [0.0, 12.0, 0.0]),
            (0.24, [0.0, -12.0, 0.0]),
            (0.36, [0.0, 12.0, 0.0]),
            (0.48, [0.0, -12.0, 0.0]),
            (0.6, [0.0, 6.0, 0.0]),
            (0.75, [3.0, 0.0, 0.0]),
            (1.15, [7.0, 0.0, 0.0]),
            (1.45, [7.0, 0.0, 0.0]),
            (1.7, Z),
        ]));
        tracks.push(self.head(&[
            (0.0, Z),
            (0.15, [4.0, 10.0, 0.0]),
            (0.3, [4.0, -10.0, 0.0]),
            (0.45, [4.0, 10.0, 0.0]),
            (0.6, [4.0, 0.0, 0.0]),
            (1.15, [11.0, 0.0, 0.0]),
            (1.45, [11.0, 0.0, 0.0]),
            (1.7, Z),
        ]));
        let both = [Side::Left, Side::Right];
        tracks.extend(self.ears(&[(0.0, -24.0, 0.0)], Mode::Set, &both));
        tracks.extend(self.lift(Side::Left, &[(0.0, -20.0)], Mode::Set));
        tracks.extend(self.lift(Side::Right, &[(0.0, -20.0)], Mode::Set));
        let mut c = Self::clip("blocked", 1.7, tracks, [0.15, 0.3]);
        c.face = Some(Mood::Blocked);
        c.blink = keys(&[(0.0, 0.0), (1.0, 0.0), (1.06, 0.7), (1.16, 0.0)]);
        c.peak = Some(0.46);
        c.channel = Some(Channel::Track {
            track: 0,
            component: 1,
            sign: -1.0,
        });
        c
    }

    /// blocked, for version 5, which draws Blocked as worried waiting: a
    /// sigh, with no stomp, hop or shake. A small breath in, then the trunk
    /// sags gently with a small nod, deepest at 0.46 s, the peak, as the
    /// angry clip's squash is; the ears and side limbs sink a little with
    /// it; the head turns slowly toward `side` (±1 in x), where the face
    /// glances, and back; the blocked face and the sighing blink. The
    /// clip's length, envelope, peak and channel are the angry clip's.
    fn blocked_waiting(&self, side: f64) -> Clip {
        let mut tracks = vec![self.squash(&[
            (0.0, 0.0),
            (0.2, 0.012),
            (0.46, -0.045),
            (0.9, -0.03),
            (1.45, -0.03),
            (1.7, 0.0),
        ])];
        tracks.extend(self.trunk(&[
            (0.0, Z),
            (0.46, [2.0, 0.0, 0.0]),
            (1.45, [2.0, 0.0, 0.0]),
            (1.7, Z),
        ]));
        let aside = [3.0, 9.0 * side, 0.0];
        tracks.push(self.head(&[
            (0.0, Z),
            (0.46, [3.0, 0.0, 0.0]),
            (0.95, aside),
            (1.25, aside),
            (1.7, Z),
        ]));
        tracks.extend(self.ears(
            &[
                (0.0, 0.0, 0.0),
                (0.46, -6.0, 0.0),
                (1.45, -6.0, 0.0),
                (1.7, 0.0, 0.0),
            ],
            Mode::Add,
            &[],
        ));
        tracks.extend(self.sides(
            &[(0.0, 0.0), (0.46, -5.0), (1.45, -5.0), (1.7, 0.0)],
            Mode::Add,
        ));
        let mut c = Self::clip("blocked", 1.7, tracks, [0.15, 0.3]);
        c.face = Some(Mood::Blocked);
        c.blink = keys(&[(0.0, 0.0), (1.0, 0.0), (1.06, 0.7), (1.16, 0.0)]);
        c.peak = Some(0.46);
        c.channel = Some(Channel::Track {
            track: 0,
            component: 1,
            sign: -1.0,
        });
        c
    }

    /// The blocked loop's tracks for version 5, over 2.8 s: a held slight
    /// sag that breathes, and a slow glance toward `side` (±1 in x), where
    /// the face glances, and back; no shake.
    fn blocked_waiting_loop(&self, side: f64) -> Vec<Track> {
        let mut tracks = vec![self.squash(&[(0.0, -0.025), (1.4, -0.035), (2.8, -0.025)])];
        tracks.extend(self.trunk(&[(0.0, [2.0, 0.0, 0.0]), (2.8, [2.0, 0.0, 0.0])]));
        let aside = [0.0, 8.0 * side, 0.0];
        tracks.push(self.head(&[
            (0.0, Z),
            (0.4, Z),
            (1.1, aside),
            (1.7, aside),
            (2.4, Z),
            (2.8, Z),
        ]));
        tracks.extend(self.ears(&[(0.0, -4.0, 0.0), (2.8, -4.0, 0.0)], Mode::Add, &[]));
        tracks
    }

    /// poke: the answer to a click. Squeezed shut and squashed by the
    /// poke, it recoils away from the viewer, pops back and jiggles to
    /// rest, rocking toward its leading side, its ears and side limbs
    /// flicking.
    fn poke(&self) -> Clip {
        let s = self.lead;
        let mut tracks = vec![self.hop(&[
            (0.0, 0.0),
            (0.08, 0.0),
            (0.16, 0.03),
            (0.26, 0.0),
            (1.0, 0.0),
        ])];
        tracks.push(self.squash(&[
            (0.0, 0.0),
            (0.06, -0.14),
            (0.16, 0.08),
            (0.28, -0.05),
            (0.4, 0.03),
            (0.52, -0.015),
            (0.7, 0.0),
            (1.0, 0.0),
        ]));
        tracks.extend(self.trunk(&[
            (0.0, Z),
            (0.07, [-9.0, 0.0, 0.0]),
            (0.25, [3.0, 0.0, 2.0 * s]),
            (0.45, [-1.5, 0.0, -1.5 * s]),
            (0.7, Z),
            (1.0, Z),
        ]));
        tracks.push(self.head(&[
            (0.0, Z),
            (0.1, [-4.0, 0.0, 4.0 * s]),
            (0.4, [2.0, 0.0, -2.0 * s]),
            (0.7, Z),
            (1.0, Z),
        ]));
        let flick = [
            (0.0, 0.0),
            (0.06, 16.0),
            (0.2, -10.0),
            (0.34, 5.0),
            (0.5, 0.0),
            (1.0, 0.0),
        ];
        let ear_flick: Vec<_> = flick.iter().map(|&(t, a)| (t, a, 0.0)).collect();
        tracks.extend(self.ears(&ear_flick, Mode::Add, &[]));
        tracks.extend(self.sides(
            &[
                (0.0, 0.0),
                (0.06, 18.0),
                (0.2, -10.0),
                (0.34, 5.0),
                (0.5, 0.0),
                (1.0, 0.0),
            ],
            Mode::Add,
        ));
        let mut c = Self::clip("poke", 1.0, tracks, [0.05, 0.2]);
        c.blink = keys(&[(0.0, 0.0), (0.04, 1.0), (0.16, 1.0), (0.3, 0.0)]);
        c.peak = Some(0.1);
        c.channel = Some(Channel::Blink);
        c
    }

    /// The four status loops, in [`crate::motion::STATUS_LOOPS`] order.
    pub fn loops(&self) -> Vec<Clip> {
        let lead = self.lead;
        let looping = |name, duration, tracks| {
            let mut c = Self::clip(name, duration, tracks, [0.01, 0.01]);
            c.looping = true;
            c
        };
        // working: a rhythmic bob and nod, the side limbs tapping in turn,
        // the leading side first.
        let mut working =
            vec![self.squash(&[(0.0, 0.0), (0.3, 0.02), (0.6, 0.0), (0.9, 0.02), (1.2, 0.0)])];
        working.extend(self.trunk(&[
            (0.0, [4.0, 0.0, 0.0]),
            (0.6, [5.0, 0.0, 0.0]),
            (1.2, [4.0, 0.0, 0.0]),
        ]));
        working.push(self.head(&[
            (0.0, [2.0, 0.0, 0.0]),
            (0.3, [6.0, 0.0, 0.0]),
            (0.6, [2.0, 0.0, 0.0]),
            (0.9, [6.0, 0.0, 0.0]),
            (1.2, [2.0, 0.0, 0.0]),
        ]));
        for l in self.of_kind(LimbKind::Side) {
            let leads = sign(l.side) == lead;
            let (a, b) = if leads { (-10.0, 0.0) } else { (0.0, -10.0) };
            working.extend(self.limb_turn(
                l,
                &[
                    (0.0, 0.0, 0.0),
                    (0.3, a, 0.0),
                    (0.6, 0.0, 0.0),
                    (0.9, b, 0.0),
                    (1.2, 0.0, 0.0),
                ],
                Mode::Add,
            ));
        }
        // waiting: slow looks left and right, a gentle sway, ears pricking.
        let mut waiting = vec![self.head(&[
            (0.0, Z),
            (0.8, [-2.0, -14.0, 0.0]),
            (1.6, [-2.0, -14.0, 0.0]),
            (2.4, [-2.0, 12.0, 0.0]),
            (3.2, [-2.0, 12.0, 0.0]),
            (4.0, Z),
        ])];
        waiting.extend(self.trunk(&[(0.0, Z), (2.0, [0.0, 0.0, 2.5]), (4.0, Z)]));
        waiting.extend(self.ears(
            &[
                (0.0, 0.0, 0.0),
                (1.1, 0.0, 0.0),
                (1.2, 12.0, 0.0),
                (1.35, 0.0, 0.0),
                (2.9, 0.0, 0.0),
                (3.0, 10.0, 0.0),
                (3.15, 0.0, 0.0),
                (4.0, 0.0, 0.0),
            ],
            Mode::Add,
            &[],
        ));
        // blocked: slumped, with a short frustrated shake each cycle; at
        // version 5 a held slight sag with a slow glance instead.
        let blocked = if let Some(side) = self.blocked_waits {
            self.blocked_waiting_loop(side)
        } else {
            let mut blocked = vec![self.squash(&[
                (0.0, -0.04),
                (1.6, -0.04),
                (1.75, -0.08),
                (2.2, -0.04),
                (2.8, -0.04),
            ])];
            blocked.extend(self.trunk(&[
                (0.0, [5.0, 0.0, 0.0]),
                (1.6, [5.0, 0.0, 0.0]),
                (1.75, [5.0, 8.0, 0.0]),
                (1.9, [5.0, -8.0, 0.0]),
                (2.05, [5.0, 6.0, 0.0]),
                (2.2, [5.0, 0.0, 0.0]),
                (2.8, [5.0, 0.0, 0.0]),
            ]));
            blocked.extend(self.ears(&[(0.0, -12.0, 0.0), (2.8, -12.0, 0.0)], Mode::Add, &[]));
            blocked
        };
        // sleepy: slow deep breaths and a drooping nod, lowest at 3.2 s,
        // which the asleep pose holds.
        let mut sleepy = vec![self.squash(&[(0.0, 0.0), (2.3, 0.03), (4.6, 0.0)])];
        sleepy.extend(self.trunk(&[
            (0.0, [3.0, 0.0, 0.0]),
            (3.2, [6.0, 0.0, 0.0]),
            (4.6, [3.0, 0.0, 0.0]),
        ]));
        sleepy.push(self.head(&[
            (0.0, [4.0, 0.0, 0.0]),
            (3.2, [14.0, 0.0, 0.0]),
            (3.6, [6.0, 0.0, 0.0]),
            (4.6, [4.0, 0.0, 0.0]),
        ]));
        sleepy.extend(self.ears(
            &[(0.0, -6.0, 0.0), (3.2, -10.0, 0.0), (4.6, -6.0, 0.0)],
            Mode::Add,
            &[],
        ));
        vec![
            looping("loop.working", 1.2, working),
            looping("loop.waiting", 4.0, waiting),
            looping("loop.blocked", 2.8, blocked),
            looping("loop.sleepy", 4.6, sleepy),
        ]
    }
}
