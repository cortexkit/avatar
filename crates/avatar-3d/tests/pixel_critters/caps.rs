//! Joint caps lie inside their hosts and share no plane with a face the
//! host shows.

use avatar_3d::mesh::Direction;
use avatar_3d::pixel_critters::{self, extension, outward, Shape, Version};
use avatar_pixel_critters::PartKind;
use avatar_svg::wild::probe_genome;

use crate::support::{cases, models, shapes, step};

/// The in-plane steps of a face facing `d`, in the voxel space.
fn in_plane(d: Direction) -> [[i32; 3]; 2] {
    match d {
        Direction::Front | Direction::Back => [[1, 0, 0], [0, 1, 0]],
        Direction::Top | Direction::Underside => [[1, 0, 0], [0, 0, 1]],
        Direction::Right | Direction::Left => [[0, 1, 0], [0, 0, 1]],
    }
}

/// Checks that no cap face lies in the plane of a face the cap's host shows
/// at rest, overlapping it or sharing an edge or a corner with it; returns
/// the number of cap faces checked.
fn check_caps(label: &str, shape: &Shape) -> usize {
    let mut checked = 0;
    for f in shape.faces.iter().filter(|f| f.cap) {
        let v = f.voxel;
        assert_eq!(shape.cap_at(v), Some(f.part), "{label}");
        let host = shape.hosts[f.part];
        assert!(
            host.is_some() && shape.at(v) == host,
            "{label}: a cap lies inside its host"
        );
        let out = outward(f.direction);
        let [s, t] = in_plane(f.direction);
        for a in -1..=1 {
            for b in -1..=1 {
                let w = step(
                    v,
                    [
                        s[0] * a + t[0] * b,
                        s[1] * a + t[1] * b,
                        s[2] * a + t[2] * b,
                    ],
                );
                let shown = shape.at(w) == host && shape.at(step(w, out)).is_none();
                assert!(
                    !shown,
                    "{label}: the cap face at {v:?} {:?} meets a shown face at {w:?}",
                    f.direction
                );
            }
        }
        checked += 1;
    }
    checked
}

/// Over every case: each cap voxel lies inside its host and no cap face is
/// coplanar with a face the host shows beside it; a moving part reported
/// without a cap has none, a sprite-detached part has none, and every
/// other moving part has one.
#[test]
fn caps_share_no_plane_with_a_shown_face() {
    let mut caps = 0;
    for ((case, shape), model) in cases().iter().zip(shapes()).zip(models()) {
        caps += check_caps(&case.label, shape);
        let ext = extension(model);
        for (i, part) in ext.anatomy.iter().enumerate() {
            let has_cap = shape.caps.iter().any(|(_, p)| *p == i);
            assert_eq!(part.cap > 0, has_cap, "{}", case.label);
            if part.detached || !part.moving {
                assert!(!has_cap, "{}: {} has a cap", case.label, part.name);
            } else {
                assert_eq!(
                    ext.caps_omitted.contains(&i),
                    !has_cap,
                    "{}: {}",
                    case.label,
                    part.name
                );
            }
            for (v, _) in shape.caps.iter().filter(|(_, p)| *p == i) {
                assert_eq!(
                    shape.at(*v),
                    shape.hosts[i],
                    "{}: a cap lies in its host",
                    case.label
                );
            }
        }
    }
    assert!(caps > 0);
}

/// The flush fixture: the first probe genome with an arm whose front is
/// flush with the front of the body beside it where they touch. Its cap
/// stays a voxel back from that front, so no cap face lies in its plane.
#[test]
fn a_flush_arm_s_cap_stays_behind_the_body_s_front() {
    let flush = (0..3_000).find_map(|seed| {
        let genome = probe_genome(seed);
        let shape = pixel_critters::shape(&genome, Version::V1);
        let arm = (0..shape.grid.parts().len()).find(|&i| {
            let parts = shape.grid.parts();
            parts[i].kind == PartKind::Arm
                && !shape.detached[i]
                && shape.caps.iter().any(|(_, p)| *p == i)
                && shape.voxels.iter().any(|&(v, p)| {
                    p == i
                        && shape.front(v[0], v[1]) == Some(v[2])
                        && [[1, 0, 0], [-1, 0, 0]].iter().any(|d| {
                            let h = step(v, *d);
                            shape.at(h) == shape.hosts[i] && shape.front(h[0], h[1]) == Some(v[2])
                        })
                })
        })?;
        Some((seed, shape, arm))
    });
    let (seed, shape, arm) = flush.expect("a probe genome has an arm flush with the body");
    println!(
        "flush fixture: probe {seed}, part {}",
        shape.grid.parts()[arm].name
    );
    assert!(check_caps("flush fixture", &shape) > 0);
    for (v, p) in &shape.caps {
        if *p == arm {
            assert!(
                shape.front(v[0], v[1]).is_some_and(|f| f > v[2]),
                "the cap stays behind the front"
            );
        }
    }
}
