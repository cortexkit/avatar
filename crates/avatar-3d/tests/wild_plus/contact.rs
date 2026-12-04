//! Every piece of every part touches what it grows from, or rests on the
//! floor.

use avatar_3d::wild_plus::{self, SCALE};

use crate::support::{cases, models, pieces, Solid};

/// How near a piece must come to its host, or the floor, in model units:
/// one canvas unit.
const EPSILON: f64 = SCALE;

/// A piece of a part: the part, and its triangles.
struct Piece<'a> {
    part: usize,
    solid: Solid<'a>,
    /// Its vertices.
    points: Vec<[f64; 3]>,
}

/// Every piece of every part is joined to the body or rests on the floor.
/// A piece is a set of a part's triangles that share corners, with
/// vertices welded by exact position, so a part drawn as several shapes
/// apart, or inflated as several islands, has several. The body's largest
/// piece is joined; another piece is joined when some vertex of it lies
/// inside, or within [`EPSILON`] of the surface of, a joined piece of the
/// body or of a part built from the same layout part (the shape it grows
/// from, the shapes it is laid on, the stalk an eye sits on), or the other
/// way round. A piece that is not joined must rest on the floor, its
/// lowest vertex within [`EPSILON`] of y = 0.
#[test]
fn every_piece_touches_its_host_or_the_floor() {
    let mut failures = Vec::new();
    let mut resting = Vec::new();
    for (case, model) in cases().iter().zip(models()) {
        let ext = wild_plus::extension(model);
        let all: Vec<Piece> = model
            .parts
            .iter()
            .enumerate()
            .flat_map(|(part, p)| {
                pieces(&p.mesh).into_iter().map(move |triangles| {
                    let mut points: Vec<[f64; 3]> = triangles
                        .iter()
                        .flat_map(|&t| p.mesh.triangles[t])
                        .map(|v| p.mesh.positions[v as usize])
                        .collect();
                    points.dedup();
                    Piece {
                        part,
                        solid: Solid::of(&p.mesh, triangles),
                        points,
                    }
                })
            })
            .collect();
        // Which layout part each model part was built from; the body's is
        // none, and its pieces may join only the body's.
        let group = |part: usize| ext.part_of[part];
        let touches = |a: &Piece, b: &Piece| {
            a.points
                .iter()
                .any(|&p| b.solid.contains(p) || b.solid.near(p, EPSILON))
        };
        let mut joined = vec![false; all.len()];
        joined[0] = true;
        loop {
            let mut grew = false;
            for i in 0..all.len() {
                if joined[i] {
                    continue;
                }
                let found = (0..all.len()).any(|h| {
                    joined[h]
                        && (all[h].part == 0 || group(all[h].part) == group(all[i].part))
                        && (touches(&all[i], &all[h]) || touches(&all[h], &all[i]))
                });
                if found {
                    joined[i] = true;
                    grew = true;
                }
            }
            if !grew {
                break;
            }
        }
        for (i, piece) in all.iter().enumerate() {
            if joined[i] {
                continue;
            }
            let low = piece
                .points
                .iter()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min);
            let name = &model.parts[piece.part].name;
            if low <= EPSILON {
                resting.push(format!("{} {name}", case.label));
                continue;
            }
            // How far it is from the joined pieces it may grow from.
            let gap = piece
                .points
                .iter()
                .map(|&p| {
                    (0..all.len())
                        .filter(|&h| {
                            joined[h]
                                && (all[h].part == 0 || group(all[h].part) == group(piece.part))
                        })
                        .map(|h| all[h].solid.distance(p))
                        .fold(f64::INFINITY, f64::min)
                })
                .fold(f64::INFINITY, f64::min);
            failures.push(format!(
                "{} {name}: a piece of {} vertices {:.3} canvas units away and {:.3} above the floor",
                case.label,
                piece.points.len(),
                gap / SCALE,
                low / SCALE
            ));
        }
    }
    println!("pieces resting on the floor apart from their host: {resting:#?}");
    assert!(failures.is_empty(), "{failures:#?}");
}
