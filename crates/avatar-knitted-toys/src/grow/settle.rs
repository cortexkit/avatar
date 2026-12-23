//! Moving a built toy to where its bend puts it: the pieces point by point,
//! and everything sewn on them as whole pieces.

use super::lopsided::{Bend, Extent, On};
use crate::build::{Part, Toy};
use crate::geom::{atan2, clamp, crossings, dist, rot, sub, Pt};
use crate::piece::{Piece, Tube};

/// The most a sewn-on part turns with the slope under it, in radians.
const MOST_TURN: f64 = 0.45;

/// A whole piece's move: a turn about `about`, then a shift.
#[derive(Clone, Copy, Debug)]
struct Move {
    about: Pt,
    turn: f64,
    by: Pt,
}

impl Move {
    fn point(&self, p: Pt) -> Pt {
        let q = if self.turn == 0.0 {
            p
        } else {
            rot(p, self.turn, Some(self.about))
        };
        [q[0] + self.by[0], q[1] + self.by[1]]
    }

    /// A direction turns but does not shift.
    fn direction(&self, d: Pt) -> Pt {
        if self.turn == 0.0 {
            d
        } else {
            rot(d, self.turn, None)
        }
    }

    fn tube(&self, tb: &mut Tube) {
        for p in tb.spine.iter_mut().chain(&mut tb.outline) {
            *p = self.point(*p);
        }
        for d in tb.nrm.iter_mut().chain(&mut tb.tan) {
            *d = self.direction(*d);
        }
    }

    fn part(&self, p: &mut Part) {
        for q in p.outline.iter_mut().chain(p.loops.iter_mut().flatten()) {
            *q = self.point(*q);
        }
        p.c = self.point(p.c);
        if let Some(tb) = &mut p.tube {
            self.tube(tb);
        }
    }
}

fn extent(p: &Piece) -> Extent {
    Extent {
        top: p.y_top,
        base: p.y_bot,
        w: p.w,
    }
}

/// How far the middle between the two edges of a bent outline lies from
/// x = 0 at height `y`.
fn middle_at(outline: &[Pt], y: f64) -> f64 {
    let xs = crossings(outline, y);
    match (xs.first(), xs.last()) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        _ => 0.0,
    }
}

/// How the bend moves what is sewn to `piece` at `root`. Where `turns`, the
/// part also turns as the outline beside it does, as an ear or a horn on a
/// leaning head does.
fn move_at(bend: &Bend, (on, piece): (On, &Piece), root: Pt, turns: bool) -> Move {
    let o = &piece.outline;
    let n = o.len();
    let near = (0..n)
        .min_by(|&a, &b| dist(o[a], root).total_cmp(&dist(o[b], root)))
        .unwrap_or(0);
    // What is sewn near the edge goes where the edge goes, even if its root
    // lies a little inside it.
    let from = if dist(o[near], root) < 0.3 * piece.w {
        o[near]
    } else {
        root
    };
    let to = bend.warp(on, from);
    let turn = if turns {
        let (a, b) = (o[(near + n - 3) % n], o[(near + 3) % n]);
        let angle = |v: Pt| atan2(v[1], v[0]);
        let turn = crate::build::ang_delta(
            angle(sub(b, a)),
            angle(sub(bend.warp(on, b), bend.warp(on, a))),
        );
        clamp(turn, -MOST_TURN, MOST_TURN)
    } else {
        0.0
    };
    Move {
        about: root,
        turn,
        by: sub(to, from),
    }
}

/// Bends a toy built even. Its pieces keep their even shape, which their
/// rows are laid on, and take their bent outlines.
pub fn settle(g: &mut Toy) {
    let Some(lopsided) = g.t.grown.as_ref().and_then(|grown| grown.lopsided) else {
        return;
    };
    let body = g.body.clone();
    let face_piece = g.face_piece().clone();
    let bend = lopsided.bend(extent(&body), extent(&face_piece), g.head.is_some());
    let bent =
        |on: On, p: &Piece| -> Vec<Pt> { p.outline.iter().map(|&q| bend.warp(on, q)).collect() };
    let body_out = bent(On::Body, &body);
    let face_out = bent(On::Face, &face_piece);
    let on_body = (On::Body, &body);
    let on_face = (On::Face, &face_piece);

    // The joints move with what they are sewn to. A joint's part turns
    // about it, so each part below finds its move from its joint.
    let mut moves: Vec<(&'static str, Move)> = Vec::new();
    // A tail moves with the spot it is sewn on at, which may be lower down
    // than its joint.
    let tail = g.parts.iter().find(|p| p.id == "tail");
    let tail = tail.and_then(|p| p.tube.as_ref()).map(|tb| tb.spine[0]);
    for r in &g.rigs {
        let root = match r.name {
            "tail" => tail.unwrap_or(r.pivot),
            _ => r.pivot,
        };
        let (piece, turns) = match r.name {
            "earR" | "earL" => (on_face, true),
            // Eyes on stalks stay level: their mounts move but don't turn.
            "stalkR" | "stalkL" => (on_face, false),
            "root" => continue,
            _ => (on_body, false),
        };
        moves.push((r.name, move_at(&bend, piece, root, turns)));
    }
    for (name, m) in &moves {
        if let Some(r) = g.rig_mut(name) {
            r.pivot = m.point(r.pivot);
        }
    }

    // What stands on the crown has no joint of its own: each part moves from
    // its own root, and what is sewn to its tip moves with it.
    let roots: Vec<(String, Pt)> = g
        .parts
        .iter()
        .filter_map(|p| {
            let root = match (&p.tube, p.group) {
                (Some(tb), _) => tb.spine[0],
                (None, "tuft") => *p.loops.first()?.first()?,
                _ => p.c,
            };
            Some((p.id.clone(), root))
        })
        .collect();
    let root_of = |id: &str| roots.iter().find(|(name, _)| name == id).map(|r| r.1);
    let mut parts = std::mem::take(&mut g.parts);
    for p in &mut parts {
        if p.kind == "piece" {
            p.outline = if p.id == "body" { &body_out } else { &face_out }.clone();
            continue;
        }
        let jointed = moves
            .iter()
            .find(|(name, _)| *name == p.rig && *name != "head");
        let m = if let Some((_, m)) = jointed {
            *m
        } else {
            let host = |prefix: &str| {
                let side = p.id.rsplit('-').next().map_or("", |s| &s[..1]);
                root_of(&format!("{prefix}{side}"))
            };
            match p.group {
                "horns" | "antennae" | "tuft" | "sprout" | "spines" => {
                    let root = if p.id.starts_with("tine-") {
                        host("antler-")
                    } else if p.id.starts_with("antenna-ball") {
                        host("antenna-")
                    } else if p.group == "sprout" {
                        root_of("sprout-stalk")
                    } else {
                        root_of(&p.id)
                    };
                    move_at(&bend, on_face, root.unwrap_or(p.c), true)
                }
                // The snout and the belly sit in the middle of their piece.
                "face" => shift(middle_at(&face_out, p.c[1])),
                "patches" if p.id == "belly" => {
                    let ys = p.outline.iter().map(|q| q[1]);
                    let (lo, hi) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
                        (lo.min(y), hi.max(y))
                    });
                    shift(middle_at(&body_out, (lo + hi) / 2.0))
                }
                // A foot's pads move with the foot, and legs and feet stay
                // on the ground.
                "legs" => {
                    let root = if p.id.starts_with("pad-") || p.id.starts_with("bean-") {
                        host("foot-")
                    } else {
                        root_of(&p.id)
                    };
                    let root = root.unwrap_or(p.c);
                    shift(bend.warp(On::Body, root)[0] - root[0])
                }
                _ => {
                    let n = p.outline.len() as f64;
                    let sum = p
                        .outline
                        .iter()
                        .fold([0.0, 0.0], |s, q| [s[0] + q[0], s[1] + q[1]]);
                    move_at(&bend, on_body, [sum[0] / n, sum[1] / n], false)
                }
            }
        };
        m.part(p);
    }
    g.parts = parts;
    for (i, name) in ["armR", "armL"].iter().enumerate() {
        if let (Some(b), Some((_, m))) = (
            g.joint_buttons.get_mut(i),
            moves.iter().find(|(rig, _)| rig == name),
        ) {
            b.0 = m.point(b.0);
        }
    }

    let mounts: [Option<Move>; 2] =
        ["stalkL", "stalkR"].map(|name| moves.iter().find(|m| m.0 == name).map(|m| m.1));
    let level = match mounts {
        [Some(l), Some(r)] => (l.by[1] + r.by[1]) / 2.0,
        _ => 0.0,
    };
    // A leaning crown takes the two mounts to different heights, but eyes
    // stay level: each stalk stays sewn where the crown is and stretches or
    // shrinks to hold its eye at the height between the two.
    for (m, rig) in mounts.iter().zip(["stalkL", "stalkR"]) {
        let Some(m) = m else { continue };
        let up = level - m.by[1];
        for p in g.parts.iter_mut().filter(|p| p.rig == rig) {
            match &mut p.tube {
                Some(tb) => tb.stretch([0.0, up]),
                None => {
                    p.c[1] += up;
                    for q in &mut p.outline {
                        q[1] += up;
                    }
                    continue;
                }
            }
            p.outline = p.tube.as_ref().expect("just stretched").outline.clone();
        }
    }
    let f = g.face.as_mut().expect("the face is laid out");
    let on_snout = f.snout.map(|s| middle_at(&face_out, s.c[1]));
    if f.off_face {
        for e in &mut f.eyes {
            if let Some(m) = mounts[usize::from(e.side > 0.0)] {
                [e.x, e.y] = m.point([e.x, e.y]);
                e.y += level - m.by[1];
            }
        }
    } else {
        let eye_y = f.eyes[0].y;
        f.eyes_x = middle_at(&face_out, eye_y);
        for e in &mut f.eyes {
            e.x += f.eyes_x;
        }
    }
    if let (Some(s), Some(dx)) = (&mut f.snout, on_snout) {
        s.c[0] += dx;
    }
    if let Some(n) = &mut f.nose {
        n.c[0] += on_snout.unwrap_or_else(|| middle_at(&face_out, n.c[1]));
    }
    // A mouth sewn on a muzzle moves with the muzzle.
    f.mouth.x = match (f.snout, on_snout) {
        (Some(s), Some(dx)) if s.kind == "muzzle" => dx,
        _ => middle_at(&face_out, f.mouth.y),
    };
    if let Some(c) = &mut f.cheeks {
        c.middle = middle_at(&face_out, c.y);
    }

    g.body.outline = body_out;
    if let Some(h) = &mut g.head {
        h.outline = face_out;
    }
    g.bend = Some(bend);
}

fn shift(dx: f64) -> Move {
    Move {
        about: [0.0, 0.0],
        turn: 0.0,
        by: [dx, 0.0],
    }
}
