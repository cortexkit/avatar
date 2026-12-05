//! A Knitted toy's knit detail size and tier on the stage: the size is the
//! 2D's knit detail size for the toy as it appears; the tier its faces are
//! drawn at is kept, with nothing asked for, within two pixels past each
//! boundary, however the size wavers there; beyond them the tier changes,
//! its faces are drawn again at the new size, and nothing asked for at the
//! old size is ever shown.

use avatar_3d::model::camera::{frame_box, AZIMUTH, ELEVATION};
use avatar_3d::model::Model;
use avatar_3d::motion::math::{cos, sin};
use avatar_3d_stage::{
    knit_detail_target, StageView, View, KNITTED_TOYS, KNIT_HYSTERESIS, KNIT_TIERS, MAX_ZOOM,
    SMALL_ROBOTS, SPROUTS,
};
use avatar_knitted_toys::layout::{Layout, Version};
use avatar_small_robots::Mood;
use avatar_svg::wild::probe_genome;

use crate::plants_toys::{check_resident, check_shown, muzzle_toy, real_harness, tier, Row};
use crate::support::{model, Harness, TextureWork, UNTIL_FRAMES};

#[test]
fn the_knit_detail_size_is_the_2d_frame_size_for_the_toy_as_it_appears() {
    let genome = muzzle_toy();
    for version in [1, 2] {
        let model = model(KNITTED_TOYS, version, &genome);
        let fit = Layout::from_genome(
            &genome,
            if version == 1 {
                Version::V1
            } else {
                Version::V2
            },
        )
        .fit();
        let reach = model.reach();
        let centre: [f64; 3] = std::array::from_fn(|k| 0.5 * (reach.lo[k] + reach.hi[k]));
        for zoom in [1.0, 2.5, MAX_ZOOM] {
            let view = View::from(&frame_box(
                reach.lo, reach.hi, AZIMUTH, ELEVATION, 1.0, zoom,
            ));
            let depth = view.projector().project(centre).expect("in front")[2];
            for h in [48, 300, 1000] {
                // The toy's height on screen: its height in the 2D frame, at
                // the 3D's model units per frame unit, at the device pixels
                // per model unit where it stands.
                let half = 0.5 * view.fov_y_degrees.to_radians();
                let per_unit = f64::from(h) * cos(half) / (2.0 * depth * sin(half));
                let toy_px = fit.toy_height() * avatar_3d::knitted_toys::SCALE * per_unit;
                let want = fit.detail_px(toy_px);
                let got = knit_detail_target(&model, reach, &view, [0.0; 3], h).expect("a toy");
                assert!(
                    (got - want).abs() <= 1e-9 * want,
                    "version {version}, zoom {zoom}, {h} px: {got} for {want}"
                );
            }
        }
    }
    // Nothing else is knitted.
    let view = View::from(&frame_box(
        [-1.0; 3], [1.0; 3], AZIMUTH, ELEVATION, 1.0, 1.0,
    ));
    for (avatar_type, version) in [(SPROUTS, 1), (SMALL_ROBOTS, 1)] {
        let model = model(avatar_type, version, &probe_genome(3));
        assert_eq!(
            knit_detail_target(&model, model.reach(), &view, [0.0; 3], 500),
            None,
            "{avatar_type}"
        );
    }
}

/// A toy shown alone on a stage whose jobs its own builder makes, through
/// the stage camera at its farthest zoom on a square frame: the camera then
/// stays the same whatever the frame's size, so the toy's knit detail size
/// is a fixed number of pixels per pixel of frame side, small enough that
/// a whole side sets it to within a quarter of a pixel.
struct Shown {
    h: Harness,
    row: Row,
    model: Model,
    view: View,
}

impl Shown {
    /// The toy, drawn and steady at knit detail size `px`: its first frame
    /// is drawn at that size, so it chooses its tier from it.
    fn at(px: f64) -> Self {
        let row = Row::new(KNITTED_TOYS, 1, muzzle_toy());
        let model = row.model();
        let reach = model.reach();
        // The stage camera of a toy shown alone at the default orbit: its
        // reach box framed from the front yaw and pitch, on a square frame.
        let view = View::from(&frame_box(
            reach.lo, reach.hi, AZIMUTH, ELEVATION, 1.0, MAX_ZOOM,
        ));
        let h = real_harness();
        let mut shown = Self {
            h,
            row,
            model,
            view,
        };
        shown.h.stage.set_view(StageView::Stage { key: "k".into() });
        shown.h.stage.zoom(MAX_ZOOM).unwrap();
        shown.resize_to(px);
        shown.h.stage.set_creatures(&[shown.row.spec("k")]);
        shown.h.until_drawn(&["k"]);
        assert_eq!(shown.h.last().unwrap().view, Some(shown.view));
        shown.steady();
        assert_eq!(
            f64::from(shown.h.item("k").detail),
            px.round(),
            "the first frame chose the size"
        );
        shown
    }

    /// The toy's knit detail size on a square frame `side` pixels a side.
    fn size(&self, side: u32) -> f64 {
        knit_detail_target(&self.model, self.model.reach(), &self.view, [0.0; 3], side)
            .expect("a toy")
    }

    /// The edge its layers are drawn at on a frame `side` pixels a side.
    fn edge(&self, side: u32) -> u32 {
        avatar_3d_stage::edge_target(
            &self.model,
            avatar_3d_stage::EdgeCanvas::Largest,
            self.model.reach(),
            &self.view,
            [0.0; 3],
            side,
        )
    }

    /// The side of the square frame that makes the toy's knit detail size
    /// nearest `px`.
    fn side_for(&self, px: f64) -> u32 {
        let per_side = self.size(1000) / 1000.0;
        let guess = (px / per_side).round() as u32;
        (guess - 2..=guess + 2)
            .min_by(|a, b| {
                let off = |s: &u32| (self.size(*s) - px).abs();
                off(a).total_cmp(&off(b))
            })
            .unwrap()
    }

    /// Resizes the frame to the side that makes the toy's knit detail size
    /// nearest `px`, and returns that size.
    fn resize_to(&mut self, px: f64) -> f64 {
        let side = self.side_for(px);
        let size = self.size(side);
        assert!(
            (size - px).abs() <= 0.25,
            "{px} px needs {side}, which gives {size}"
        );
        self.h.stage.resize(side, side, 1.0).unwrap();
        size
    }

    /// Steps 4 s of stage time, past any wait to draw the layers smaller,
    /// so every move the toy wants has landed.
    fn steady(&mut self) {
        for _ in 0..16 {
            self.h.step(0.25);
            check_shown(&self.h, "k", &self.row, &self.model);
        }
    }
}

/// The knit detail sizes in whole pixels of the tier of `px`, its lowest
/// and its highest.
fn tier_range(px: f64) -> (f64, f64) {
    let t = tier(px);
    let lo = t.checked_sub(1).map_or(0.0, |i| f64::from(KNIT_TIERS[i]));
    let hi = KNIT_TIERS
        .get(t)
        .map_or(f64::INFINITY, |b| f64::from(*b) - 1.0);
    (lo, hi)
}

/// Each case of a boundary: the size its faces are drawn at first, sizes
/// within two pixels past the boundary it wavers through, and a size more
/// than two pixels past it. Going up from the size below each boundary, and
/// down from the boundary itself.
fn cases() -> Vec<(f64, Vec<f64>, f64)> {
    let within = KNIT_HYSTERESIS - 0.25;
    KNIT_TIERS
        .iter()
        .flat_map(|b| {
            let b = f64::from(*b);
            [
                (
                    b - 1.0,
                    vec![b, b + within, b - within, b + 1.0, b + within, b - 1.0],
                    b + 3.0,
                ),
                (
                    b,
                    vec![b - 1.0, b - within, b + within, b - 1.5, b - within, b],
                    b - 3.0,
                ),
            ]
        })
        .collect()
}

#[test]
fn a_toy_keeps_its_tier_and_asks_for_nothing_within_two_pixels_past_a_boundary() {
    for (start, wavering, _) in cases() {
        let mut s = Shown::at(start);
        let item = s.h.item("k");
        let detail = item.detail;
        assert_eq!(f64::from(detail), start);
        // The edge stays too, so nothing here asks for new layers but a
        // change of tier would.
        let sides: Vec<u32> = wavering.iter().map(|px| s.side_for(*px)).collect();
        let edge = item.edge;
        assert!(
            sides.iter().all(|side| s.edge(*side) == edge),
            "{start}: {sides:?}"
        );
        let neutral = s.row.model().textures.iter().position(|t| {
            t.binding.content
                == avatar_3d::model::TextureContent::Face {
                    mood: Mood::Neutral,
                    blinking: false,
                }
        });
        let neutral = neutral.expect("a neutral face");
        let face = s.h.fake.pixels("k", item.generation, neutral).unwrap();
        let asked = s.h.builder.texture_calls().len();
        for px in wavering {
            let size = s.resize_to(px);
            for _ in 0..3 {
                s.h.frame().unwrap();
                let item = s.h.item("k");
                check_shown(&s.h, "k", &s.row, &s.model);
                // The faces are still those drawn at the first size, and the
                // knitting is drawn in their tier, at the size kept within it.
                assert_eq!(item.detail, detail, "{start} then {px}");
                let (lo, hi) = tier_range(start);
                assert_eq!(item.knit_detail_px, size.clamp(lo, hi), "{start} then {px}");
            }
        }
        s.h.builder.settle();
        let calls = s.h.builder.texture_calls();
        assert_eq!(calls[asked..], [], "{start}: nothing asked for");
        let item = s.h.item("k");
        assert_eq!(
            s.h.fake.pixels("k", item.generation, neutral).unwrap(),
            face,
            "{start}: the same face"
        );
    }
}

#[test]
fn a_toy_leaving_its_tier_draws_its_faces_at_the_new_size_and_never_shows_the_old_sizes_jobs() {
    for (start, _, end) in cases() {
        let mut s = Shown::at(start);
        let old = s.h.item("k").detail;
        let generation = s.h.item("k").generation;
        let new = end.round() as u32;
        assert_ne!(tier(f64::from(old)), tier(end), "{start} to {end}");
        assert_eq!(
            s.edge(s.side_for(end)),
            s.h.item("k").edge,
            "{start} to {end}"
        );

        // A face set and talking faces asked for at the old size wait, and
        // so does any move to new layers.
        s.h.builder.hold_textures();
        s.h.builder.hold_layers();
        s.h.stage.set_state("k", Mood::Happy, None);
        s.h.stage.set_speaking("k", 0.9);
        let waiting = |work: TextureWork, detail: u32| {
            move |calls: &[crate::support::TextureCall]| {
                calls
                    .iter()
                    .any(|c| c.generation == generation && c.work == work && c.detail == detail)
            }
        };
        s.h.until("the old size's happy set and talking faces", |h| {
            h.builder.settle();
            let calls = h.builder.texture_calls();
            waiting(TextureWork::Faces(Mood::Happy), old)(&calls)
                && waiting(TextureWork::Talk(Mood::Neutral), old)(&calls)
        });

        // Past the boundary: the new tier's layers are asked for at once,
        // at the new size, and nothing more at the old.
        let asked = s.h.builder.texture_calls().len();
        s.resize_to(end);
        s.h.frame().unwrap();
        s.h.builder.settle();
        let calls = s.h.builder.texture_calls();
        let fresh: Vec<_> = calls[asked..].iter().map(|c| (c.work, c.detail)).collect();
        assert!(
            matches!(fresh[..], [(TextureWork::Layers(moods), d)] if d == new && moods.contains(Mood::Happy)),
            "{start} to {end}: {fresh:?}"
        );

        // The old size's face set and talking faces land first, while the
        // new layers still wait: they are dropped, and the toy keeps showing
        // only what it held before, its neutral face at the old size with
        // no talking face, and changes no layer.
        let changes = s.h.fake.layer_changes().len();
        s.h.builder.release_textures();
        for i in 0..30 {
            s.h.stage
                .set_speaking("k", if i % 20 < 10 { 0.9 } else { 0.5 });
            s.h.frame().unwrap();
            let item = s.h.item("k");
            check_shown(&s.h, "k", &s.row, &s.model);
            assert_eq!(
                (item.detail, item.pose.face, item.talking),
                (old, Mood::Neutral, None),
                "{start} to {end}: frame {i} while the new layers wait"
            );
        }
        let stale: Vec<_> =
            s.h.builder
                .texture_calls()
                .into_iter()
                .filter(|c| c.generation == generation && c.detail == old && c.finished)
                .map(|c| c.work)
                .collect();
        assert!(
            stale.contains(&TextureWork::Faces(Mood::Happy)),
            "{stale:?}"
        );
        assert!(
            stale.contains(&TextureWork::Talk(Mood::Neutral)),
            "{stale:?}"
        );
        assert_eq!(
            s.h.fake.layer_changes().len(),
            changes,
            "{start} to {end}: no layer changed while the new layers wait"
        );

        // The new layers land: from then on the toy's faces are drawn at the
        // new size, its happy face and talking faces too. No face, blinking
        // face or talking face asked for at the old size ever shows.
        s.h.builder.release_layers();
        let mut moved = false;
        for i in 0..UNTIL_FRAMES {
            s.h.stage
                .set_speaking("k", if i % 40 < 20 { 0.9 } else { 0.5 });
            s.h.frame().unwrap();
            let item = s.h.item("k");
            check_shown(&s.h, "k", &s.row, &s.model);
            if item.detail == old {
                assert!(!moved, "{start} to {end}: back to the old size");
                assert_eq!(
                    (item.pose.face, item.talking),
                    (Mood::Neutral, None),
                    "{start} to {end}"
                );
            } else {
                assert_eq!(item.detail, new, "{start} to {end}");
                moved = true;
            }
            if moved && item.pose.face == Mood::Happy && item.talking.is_some() {
                break;
            }
        }
        let item = s.h.item("k");
        assert!(
            item.detail == new && item.pose.face == Mood::Happy && item.talking.is_some(),
            "{start} to {end}: {item:?}"
        );
        // No layer was changed at the old size since the old size's jobs
        // landed: the first change is the move to the new size, which draws
        // every layer again.
        let since = &s.h.fake.layer_changes()[changes..];
        assert!(
            since.iter().all(|c| c.layers.detail == new),
            "{start} to {end}: {since:?}"
        );
        assert_eq!(since[0].fresh, since[0].layers.resident, "{start} to {end}");
        check_resident(&s.h, "k", generation, &s.row);
    }
}
