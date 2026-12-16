//! Reactions and status loops written once for the creature types that
//! gesture with whatever parts they have: Wild++ and Pixel critters. Each
//! type describes its trunk and its moving parts ([`Gestures`], [`Limb`])
//! and the hands its priority list picks; the clips are the ones Wild's
//! motion plays ([`crate::wild`]), with the same keys, plus a tail that
//! wags where the creature has one.
//!
//! Rotation keys are written in degrees and stored in radians, translations
//! in model units (H is the creature's rest height) and scale keys as
//! factors minus one. A trunk rotation key is given once and shared evenly
//! by the trunk's bones, scaled by the gain and its roll also by the roll
//! cap; head keys are scaled by the gain and the head's share.
//!
//! A limb turns about z on its root bone, raised for a positive angle on
//! either side ([`Limb::raise`]), never past [`ELEVATION_RANGE`], so a part
//! that already points up is raised only a little. A gesture made with a
//! hand uses the limb the type picked on that side, turned by its own
//! share of the angle ([`Limb::hand_share`]); with none there, the body
//! plays the gesture alone. A hand with three bones waves on its middle bone; a hand
//! with one bone carries its wave in the track that lifts it, since a
//! track that sets a bone's turn takes over whatever else turns it.
//! One-sided gestures are made on the camera's side, +x.
//!
//! Each reaction's channel is a value always present, whatever limbs the
//! creature has, and largest at its peak:
//!
//! - hello: the head's turn toward the camera, held through the wave;
//! - ask: the trunk's lean toward the viewer, held through the question;
//! - done: the root's height, highest at the jump's apex;
//! - blocked: the trunk's squash, deepest at the second stomp, or at a
//!   version that draws Blocked as worried waiting, deepest in the sigh;
//! - poke: the startled blink.

use avatar_svg::Mood;

use avatar_svg::wild::math::atan2;

use crate::motion::math::{DEG, V3};
use crate::motion::{Channel, Clip, Keys, Mode, Track, TrackPath};

const Z: V3 = [0.0; 3];

/// The side nearer the stage camera, which one-sided gestures use: +1, the
/// viewer's right.
const CAMERA: f64 = 1.0;

/// What a moving part is, for the gestures that move every part of a kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    /// An arm, wing, fin or flipper at the side.
    Side,
    /// An ear, antenna, eye stalk, sprout or another part on top.
    Top,
    /// A tail.
    Tail,
    /// A leg, a foot or any other part the reactions leave alone.
    Still,
}

/// One moving part, as the gestures move it.
#[derive(Clone, Debug)]
pub(crate) struct Limb {
    /// What it is.
    pub class: Class,
    /// −1 on the viewer's left (−x), +1 on the right, 0 on the axis.
    pub side: f64,
    /// Its bones from the root: one or three.
    pub bones: Vec<usize>,
    /// The sign of a turn about +z that raises it about its root: +1 when
    /// a turn counterclockwise as the viewer sees it lifts its tip; 0 for
    /// a part on the axis, which a raise turns toward the side it serves.
    pub raise: f64,
    /// The share of a gesture's angle it turns when it serves as a hand.
    pub hand_share: f64,
    /// The angle in degrees, above the horizontal, at which it points from
    /// its root to its tip at rest, measured toward the side a raise turns
    /// it ([`elevation`]); 0 for a part on the axis.
    pub elevation: f64,
}

/// The highest a raise turns a part's tip, and the lowest a drop does, in
/// degrees above the horizontal on its raised side: a little past straight
/// up and straight down, so a part that already stands up is not swung
/// over the head, nor one that hangs down tucked under the body.
pub(crate) const ELEVATION_RANGE: [f64; 2] = [-100.0, 100.0];

/// The largest turn, in degrees, of a part on the axis serving as a hand.
pub(crate) const CENTRED_TURN: f64 = 45.0;

/// The angle in degrees above the horizontal at which the direction from
/// `root` to `tip` points, measured toward the side a turn of sign `raise`
/// about +z raises it: toward +x for +1, toward −x for −1.
pub(crate) fn elevation(root: V3, tip: V3, raise: f64) -> f64 {
    let (dx, dy) = (tip[0] - root[0], tip[1] - root[1]);
    if dx == 0.0 && dy == 0.0 {
        return 0.0;
    }
    atan2(dy, dx * raise) / DEG
}

impl Limb {
    /// A turn of `a` degrees raising the limb (negative: dropping it), cut
    /// to what keeps its tip within [`ELEVATION_RANGE`], or within
    /// [`CENTRED_TURN`] for a part on the axis.
    fn within(&self, a: f64) -> f64 {
        if self.raise == 0.0 {
            return a.clamp(-CENTRED_TURN, CENTRED_TURN);
        }
        let [low, high] = ELEVATION_RANGE;
        a.clamp(
            (low - self.elevation).min(0.0),
            (high - self.elevation).max(0.0),
        )
    }
}

/// What a creature's gestures are made from.
pub(crate) struct Gestures<'a> {
    /// The rest height in model units.
    pub height: f64,
    /// The `root` bone, which a hop lifts.
    pub root: usize,
    /// The trunk bone that squashes.
    pub squash: usize,
    /// The bones that share the trunk's turns evenly, the first one's track
    /// first.
    pub trunk: Vec<usize>,
    /// The bone head gestures turn.
    pub head: usize,
    /// The scale of trunk and head turns.
    pub gain: f64,
    /// The further scale of the trunk's roll.
    pub roll: f64,
    /// The further scale of head turns: 1, or less where the head gestures
    /// turn the whole body.
    pub head_share: f64,
    /// The side, ±1 in x, that leads the creature's one-sided gestures.
    pub lead: f64,
    /// Every moving part.
    pub limbs: &'a [Limb],
    /// The index in `limbs` of the hand on the viewer's left, then right.
    pub hands: [Option<usize>; 2],
    /// For a version that draws Blocked as worried waiting rather than
    /// anger, the side, ±1 in x, its Blocked face glances to; `None` for
    /// the earlier versions. With it the blocked reaction is a sigh
    /// ([`Gestures::blocked_waiting`]) and the blocked loop a held sag with
    /// a slow glance ([`Gestures::blocked_waiting_loop`]), neither with a
    /// stomp or a shake.
    pub blocked_waits: Option<f64>,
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

/// The index of `side` (±1) in [`Gestures::hands`].
fn slot(side: f64) -> usize {
    usize::from(side > 0.0)
}

impl Gestures<'_> {
    /// The hand on `side` (±1), if the creature has one there.
    fn hand(&self, side: f64) -> Option<&Limb> {
        self.hands[slot(side)].map(|i| &self.limbs[i])
    }

    /// The sign of a raise of `limb` serving `side`: its own, or for a part
    /// on the axis a turn whose tip moves toward that side.
    fn raise_for(limb: &Limb, side: f64) -> f64 {
        if limb.raise == 0.0 {
            -side
        } else {
            limb.raise
        }
    }

    /// Tracks raising the hand on `side` by keys `(t, a)` degrees, with an
    /// additive wave of keys `(t, w)` degrees on top; see the module
    /// documentation.
    fn gesture(&self, side: f64, lift: &[(f64, f64)], wave: &[(f64, f64)]) -> Vec<Track> {
        let Some(limb) = self.hand(side) else {
            return Vec::new();
        };
        let r = Self::raise_for(limb, side);
        let share = limb.hand_share;
        let z = |a: f64| [0.0, 0.0, limb.within(a * share) * r];
        if limb.bones.len() >= 2 || wave.is_empty() {
            let keys: Vec<(f64, V3)> = lift.iter().map(|&(t, a)| (t, z(a))).collect();
            let mut out = vec![track(limb.bones[0], TrackPath::Rotation, Mode::Set, &keys)];
            if !wave.is_empty() {
                let keys: Vec<(f64, V3)> =
                    wave.iter().map(|&(t, w)| (t, [0.0, 0.0, w * r])).collect();
                out.push(track(limb.bones[1], TrackPath::Rotation, Mode::Add, &keys));
            }
            return out;
        }
        // One bone: the wave rides in the lift's own keys, at every time
        // either has a key.
        let as_track = |k: &[(f64, f64)]| {
            let k: Vec<(f64, V3)> = k.iter().map(|&(t, a)| (t, [a, 0.0, 0.0])).collect();
            Track::new(0, TrackPath::Rotation, Mode::Set, &k)
        };
        let (lifted, waved) = (as_track(lift), as_track(wave));
        let mut times: Vec<f64> = lift.iter().chain(wave).map(|k| k.0).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let keys: Vec<(f64, V3)> = times
            .iter()
            .map(|&t| {
                let a = lifted.sample(t, false, 0.0)[0];
                let w = waved.sample(t, false, 0.0)[0];
                (t, [0.0, 0.0, (limb.within(a * share) + w) * r])
            })
            .collect();
        vec![track(limb.bones[0], TrackPath::Rotation, Mode::Set, &keys)]
    }

    /// Tracks turning every part of `class` but the hands on `hands` at its
    /// root by keys `(t, a, b)`: `a` degrees raising it about z and `b`
    /// degrees about x.
    fn turn_class(
        &self,
        class: Class,
        k: &[(f64, f64, f64)],
        mode: Mode,
        hands: &[f64],
    ) -> Vec<Track> {
        let used: Vec<usize> = hands.iter().filter_map(|&s| self.hands[slot(s)]).collect();
        self.limbs
            .iter()
            .enumerate()
            .filter(|(i, l)| l.class == class && !used.contains(i))
            .map(|(_, l)| {
                let keys: Vec<(f64, V3)> = k
                    .iter()
                    .map(|&(t, a, b)| (t, [b, 0.0, l.within(a) * l.raise]))
                    .collect();
                track(l.bones[0], TrackPath::Rotation, mode, &keys)
            })
            .collect()
    }

    /// Every part on top but the hands on `hands`, turned by keys
    /// `(t, a, b)`.
    fn ears(&self, k: &[(f64, f64, f64)], mode: Mode, hands: &[f64]) -> Vec<Track> {
        self.turn_class(Class::Top, k, mode, hands)
    }

    /// Every side part but the hands on `hands`, raised by keys `(t, a)`.
    fn sides(&self, k: &[(f64, f64)], mode: Mode, hands: &[f64]) -> Vec<Track> {
        let k: Vec<_> = k.iter().map(|&(t, a)| (t, a, 0.0)).collect();
        self.turn_class(Class::Side, &k, mode, hands)
    }

    /// Every tail wagged about y by additive keys `(t, a)` degrees, on its
    /// middle bone, so a tail of three bones keeps its root against the
    /// body and swings its end.
    fn wag(&self, k: &[(f64, f64)]) -> Vec<Track> {
        let keys: Vec<(f64, V3)> = k.iter().map(|&(t, a)| (t, [0.0, a, 0.0])).collect();
        self.limbs
            .iter()
            .filter(|l| l.class == Class::Tail)
            .map(|l| {
                track(
                    l.bones[l.bones.len() / 2],
                    TrackPath::Rotation,
                    Mode::Add,
                    &keys,
                )
            })
            .collect()
    }

    /// The trunk's additive turn by keys in degrees; see the module
    /// documentation. The first trunk bone's track comes first.
    fn trunk(&self, k: &[(f64, V3)]) -> Vec<Track> {
        let n = self.trunk.len() as f64;
        let (g, roll) = (self.gain, self.roll);
        let keys: Vec<(f64, V3)> = k
            .iter()
            .map(|(t, v)| (*t, [v[0] * g / n, v[1] * g / n, v[2] * g * roll / n]))
            .collect();
        self.trunk
            .iter()
            .map(|&bone| track(bone, TrackPath::Rotation, Mode::Add, &keys))
            .collect()
    }

    /// The head's additive turn by keys in degrees, scaled by the gain and
    /// the head's share.
    fn head(&self, k: &[(f64, V3)]) -> Track {
        let s = self.gain * self.head_share;
        let keys: Vec<(f64, V3)> = k.iter().map(|(t, v)| (*t, v.map(|x| x * s))).collect();
        track(self.head, TrackPath::Rotation, Mode::Add, &keys)
    }

    /// The root's additive rise by keys `(t, share of H)`.
    fn hop(&self, k: &[(f64, f64)]) -> Track {
        let keys: Vec<(f64, V3)> = k
            .iter()
            .map(|&(t, y)| (t, [0.0, y * self.height, 0.0]))
            .collect();
        track(self.root, TrackPath::Translation, Mode::Add, &keys)
    }

    /// The trunk's additive squash by keys `(t, y)`.
    fn squash(&self, k: &[(f64, f64)]) -> Track {
        let keys: Vec<(f64, V3)> = k.iter().map(|&(t, y)| sq(t, y)).collect();
        track(self.squash, TrackPath::Scale, Mode::Add, &keys)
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
    /// the head turned and tipped toward the camera, the happy face, the
    /// camera-side hand raised and waved three times and the tail wagging;
    /// the peak, raised and mid-wave, holds from 0.35 s to 1.2 s.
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
        tracks.extend(self.gesture(
            CAMERA,
            &[(0.0, 70.0)],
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
        tracks.extend(self.wag(&[
            (0.0, 0.0),
            (0.3, 12.0),
            (0.55, -12.0),
            (0.8, 12.0),
            (1.05, -12.0),
            (1.3, 0.0),
            (1.6, 0.0),
        ]));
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
    /// head cocked, the parts on top pricked, the waiting face, the
    /// camera-side hand raised high with a small eager bob, the other side
    /// limb dropped a little, the tail wagging.
    fn ask(&self) -> Clip {
        let lean = [12.0, 6.0, -10.0];
        let mut tracks = self.trunk(&[(0.0, Z), (0.38, lean), (1.3, lean), (1.7, Z)]);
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
        tracks.extend(self.gesture(
            CAMERA,
            &[(0.0, 85.0)],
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
        if self.hand(-CAMERA).is_some_and(|l| l.class == Class::Side) {
            tracks.extend(self.gesture(-CAMERA, &[(0.0, -10.0)], &[]));
        }
        tracks.extend(self.wag(&[
            (0.0, 0.0),
            (0.4, 10.0),
            (0.6, -10.0),
            (0.8, 10.0),
            (1.0, 0.0),
            (1.7, 0.0),
        ]));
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
        tracks.extend(self.gesture(-1.0, &fling, &[]));
        tracks.extend(self.gesture(1.0, &fling, &[]));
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
            &[-1.0, 1.0],
        ));
        tracks.extend(self.wag(&[(0.0, 0.0), (0.3, 14.0), (0.6, -8.0), (0.9, 0.0), (1.3, 0.0)]));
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
    /// shake and the blocked face, then a small slump with the parts on
    /// top and the hands drooping and a sighing blink. The second stomp, at
    /// 0.46 s, squashes deepest and is the peak. A version that draws
    /// Blocked as worried waiting sighs instead ([`Self::blocked_waiting`]).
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
        let both = [-1.0, 1.0];
        tracks.extend(self.ears(&[(0.0, -24.0, 0.0)], Mode::Set, &both));
        tracks.extend(self.gesture(-1.0, &[(0.0, -20.0)], &[]));
        tracks.extend(self.gesture(1.0, &[(0.0, -20.0)], &[]));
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

    /// blocked, for a version that draws Blocked as worried waiting: a
    /// sigh, with no stomp, hop or shake. A small breath in, then the trunk
    /// sags gently with a small nod, deepest at 0.46 s, the peak, as the
    /// angry clip's squash is; the parts on top and at the sides sink a
    /// little with it; the head turns slowly toward `side` (±1 in x), where
    /// the face glances, and back; the blocked face and the sighing blink.
    /// The clip's length, envelope, peak and channel are the angry clip's.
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
            &[],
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

    /// The blocked loop's tracks for a version that draws Blocked as
    /// worried waiting, over 2.8 s: a held slight sag that breathes, and a
    /// slow glance toward `side` (±1 in x), where the face glances, and
    /// back; no shake.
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
    /// rest, rocking toward its leading side, the parts on top, the side
    /// limbs and the tail flicking.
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
            &[],
        ));
        tracks.extend(self.wag(&[
            (0.0, 0.0),
            (0.06, 14.0),
            (0.2, -8.0),
            (0.34, 4.0),
            (0.5, 0.0),
            (1.0, 0.0),
        ]));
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
        for l in self.limbs.iter().filter(|l| l.class == Class::Side) {
            let leads = l.side == lead;
            let (a, b) = if leads { (-10.0, 0.0) } else { (0.0, -10.0) };
            let keys: Vec<(f64, V3)> = [(0.0, 0.0), (0.3, a), (0.6, 0.0), (0.9, b), (1.2, 0.0)]
                .iter()
                .map(|&(t, v)| (t, [0.0, 0.0, v * l.raise]))
                .collect();
            working.push(track(l.bones[0], TrackPath::Rotation, Mode::Add, &keys));
        }
        // waiting: slow looks left and right, a gentle sway, the parts on
        // top pricking.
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
        // blocked: slumped, with a short frustrated shake each cycle; for a
        // version that draws Blocked as worried waiting, a held slight sag
        // with a slow glance instead.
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
