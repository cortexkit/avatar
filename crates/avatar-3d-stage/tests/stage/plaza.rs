//! The plaza: layout jobs, one at a time, over each robot's key and
//! generation; their pace; results that come back stale; robots appearing
//! as layouts land; replacements keeping their place; and what each frame
//! draws, publishes for reads and announces.

use std::collections::{HashMap, HashSet};

use avatar_3d_stage::fake::FakeFrame;
use avatar_3d_stage::{
    rest_footprint, BuildMode, Event, Footprint, Plaza, Target, LAYOUT_INTERVAL,
};
use avatar_3d_wgpu::plaza::{clashes, Clash};

use crate::support::{
    genome, harness, robot, spec, tag, Harness, LayoutCall, HEIGHT, UNTIL_FRAMES, WIDTH,
};

/// The seeds the tests here build robots from.
const SEEDS: [u32; 6] = [1, 2, 3, 4, 5, 6];

/// The generation of the latest build of `key`.
fn latest(h: &Harness, key: &str) -> u64 {
    latest_asked(h, key).unwrap_or_else(|| panic!("{key} was built"))
}

/// The generation of the latest build of `key` a worker has started.
fn latest_asked(h: &Harness, key: &str) -> Option<u64> {
    h.builder.calls_for(key).last().map(|c| c.generation)
}

/// The seed whose genome built `key`'s robot of `generation`.
fn seed_of(h: &Harness, key: &str, generation: u64) -> u32 {
    let call = h
        .builder
        .calls_for(key)
        .into_iter()
        .find(|c| c.generation == generation)
        .unwrap_or_else(|| panic!("{key} {generation} was built"));
    SEEDS
        .into_iter()
        .find(|s| tag(&genome(*s)) == call.tag)
        .expect("built from one of the seeds")
}

/// Whether `call` lays out `key`'s robot of `generation`.
fn lays_out(call: &LayoutCall, key: &str, generation: u64) -> bool {
    call.robots
        .iter()
        .any(|(k, g)| k == key && *g == generation)
}

/// Renders until a layout job laying out `key`'s robot of `generation`
/// has started, and returns its call.
fn until_job_with(h: &mut Harness, key: &str, generation: u64) -> LayoutCall {
    h.until(&format!("a layout job with {key} {generation}"), |h| {
        // The job is logged by the layout thread once it starts.
        h.builder.settle();
        h.builder
            .layout_calls()
            .iter()
            .any(|c| lays_out(c, key, generation))
    });
    h.builder
        .layout_calls()
        .into_iter()
        .find(|c| lays_out(c, key, generation))
        .expect("found above")
}

/// Lets the held layout jobs finish, waits until their results wait in the
/// stage's queue, and holds the next ones again.
fn land_layouts(h: &Harness) {
    h.builder.release_layouts();
    h.builder.settle();
    h.builder.hold_layouts();
}

/// Renders until a frame asks for a layout job, and returns that frame's
/// stage time.
fn until_asked(h: &mut Harness) -> f64 {
    let asked = h.builder.layouts_asked();
    h.until("a layout job asked for", |h| {
        h.builder.layouts_asked() > asked
    });
    h.last().unwrap().stage_time
}

/// A clash between robots named by key and generation, in a form that does
/// not depend on their order.
type Named = (&'static str, (String, u64), Option<(String, u64)>);

fn named(clashes: Vec<Clash>, ids: &[(String, u64)]) -> HashSet<Named> {
    let id = |i: usize| ids[i].clone();
    clashes
        .into_iter()
        .map(|c| match c {
            Clash::Face { face, by } => ("face", id(face), Some(id(by))),
            Clash::Labels(i, j) => {
                let (a, b) = if id(i) < id(j) { (i, j) } else { (j, i) };
                ("labels", id(a), Some(id(b)))
            }
            Clash::LabelOnRobot { label, robot } => ("label on robot", id(label), Some(id(robot))),
            Clash::Outside(i) => ("outside", id(i), None),
        })
        .collect()
}

/// What a run of frames has shown so far.
#[derive(Default)]
struct Seen {
    shown: HashSet<(String, u64)>,
    /// Each seed's robot's footprint in its neutral rest pose.
    prints: HashMap<u32, Footprint>,
}

impl Seen {
    /// Renders a frame and checks what it drew, published and announced:
    ///
    /// - the draw list, the anchors and the tap outlines name the same keys;
    /// - every robot drawn stands where one layout that has landed places
    ///   its generation, and the frame looks through that layout's camera;
    /// - that layout laid each robot out from its footprint in its neutral
    ///   rest pose, and the robots drawn break no plaza rule the layout's
    ///   own result does not;
    /// - the frame's `Ready` events name exactly the robots it shows for
    ///   the first time.
    fn frame(&mut self, h: &mut Harness) -> FakeFrame {
        let before = h.events.len();
        h.frame().expect("the frame draws");
        let frame = h.last().unwrap();
        let keys = frame.keys();

        let mut anchor_keys: Vec<String> = Vec::new();
        for anchor in h.stage.anchors() {
            if anchor_keys.last() != Some(&anchor.key) {
                anchor_keys.push(anchor.key);
            }
        }
        assert_eq!(anchor_keys, keys);
        assert_eq!(h.stage.hit_keys(), keys);

        let readies: Vec<&str> = h.events[before..]
            .iter()
            .filter_map(|e| match e {
                Event::Ready { key, .. } => Some(key.as_str()),
                _ => None,
            })
            .collect();
        let first: Vec<&str> = frame
            .items
            .iter()
            .filter(|i| !self.shown.contains(&(i.key.clone(), i.generation)))
            .map(|i| i.key.as_str())
            .collect();
        assert_eq!(readies, first);
        for item in &frame.items {
            self.shown.insert((item.key.clone(), item.generation));
        }

        if !frame.items.is_empty() {
            self.check_layout(h, &frame);
        }
        frame
    }

    /// Checks that `frame` draws its robots where one landed layout places
    /// them, through that layout's camera, from their footprints in their
    /// neutral rest poses, and breaks no plaza rule that layout's own
    /// result does not.
    fn check_layout(&mut self, h: &Harness, frame: &FakeFrame) {
        let calls = h.builder.layout_calls();
        let layout = calls
            .iter()
            .rev()
            .filter(|c| c.finished)
            .find(|c| {
                frame
                    .items
                    .iter()
                    .all(|i| c.place(&i.key, i.generation) == Some(i.offset))
            })
            .expect("a layout that landed places every robot drawn where it stands");
        let placed = layout.placed.as_ref().expect("a layout that landed placed");
        let aspect = f64::from(frame.width_px) / f64::from(frame.height_px);
        assert_eq!(frame.view, Some(placed.view.with_aspect(aspect)));

        for ((key, generation), print) in layout.robots.iter().zip(&layout.prints) {
            let seed = seed_of(h, key, *generation);
            let rest = self
                .prints
                .entry(seed)
                .or_insert_with(|| rest_footprint(&robot(&genome(seed))));
            assert_eq!(print, rest, "{key}");
        }
        let ids: Vec<(String, u64)> = frame
            .items
            .iter()
            .map(|i| (i.key.clone(), i.generation))
            .collect();
        let prints: Vec<Footprint> = ids
            .iter()
            .map(|id| {
                let i = layout.robots.iter().position(|r| r == id).unwrap();
                layout.prints[i].clone()
            })
            .collect();
        let drawn = Plaza {
            view: placed.view,
            width: layout.width_px,
            height: layout.height_px,
            offsets: frame.items.iter().map(|i| i.offset).collect(),
            label_scale: placed.label_scale,
        };
        let own = named(clashes(placed, &layout.prints), &layout.robots);
        let seen = named(clashes(&drawn, &prints), &ids);
        assert!(
            seen.is_subset(&own),
            "the robots drawn break {:?}, which their layout does not",
            seen.difference(&own).collect::<Vec<_>>()
        );
    }
}

#[test]
fn no_robot_draws_or_is_ready_before_a_layout_places_it() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.builder.hold_layouts();
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    let (a, b) = {
        h.frame().unwrap();
        h.frame().unwrap();
        (latest(&h, "a"), latest(&h, "b"))
    };
    let job = until_job_with(&mut h, "b", b);
    assert_eq!(job.robots, [("a".to_owned(), a), ("b".to_owned(), b)]);
    // Built, with faces to show, but not laid out: nothing draws for a
    // second of frames, and nothing is ready.
    for _ in 0..60 {
        h.frame().unwrap();
        assert!(h.last().unwrap().items.is_empty());
        assert!(h.stage.anchors().is_empty());
        assert_eq!(h.stage.tap(0.0, 0.0), None);
    }
    assert_eq!((h.readies("a"), h.readies("b")), (0, 0));

    let mut seen = Seen::default();
    land_layouts(&h);
    let frame = seen.frame(&mut h);
    assert_eq!(frame.keys(), ["a", "b"]);
    assert_eq!((h.readies("a"), h.readies("b")), (1, 1));
    let b_place = frame.item("b").unwrap().offset;

    // A removed robot vanishes at once, and the others keep their places
    // until the next layout lands.
    h.stage.set_creatures(&[spec("b", 2)]);
    let frame = seen.frame(&mut h);
    assert_eq!(frame.keys(), ["b"]);
    assert_eq!(frame.item("b").unwrap().offset, b_place);
}

#[test]
fn one_layout_runs_at_a_time_and_one_starts_at_most_every_interval() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    let keys = ["a", "b", "c", "d", "e", "f"];
    let mut starts = Vec::new();
    let mut asked = 0;
    // A key joins every few frames, so the input keeps changing.
    for n in 0..120 {
        if n % 4 == 0 && n / 4 < keys.len() {
            let cast: Vec<_> = (0..=n / 4).map(|i| spec(keys[i], SEEDS[i])).collect();
            h.stage.set_creatures(&cast);
        }
        h.frame().unwrap();
        let now = h.builder.layouts_asked();
        if now > asked {
            assert_eq!(now, asked + 1, "one job a frame at most");
            starts.push(h.last().unwrap().stage_time);
            asked = now;
        }
    }
    assert_eq!(h.builder.most_layouts_in_flight(), 1);
    assert!(starts.len() >= 2);
    for pair in starts.windows(2) {
        assert!(
            pair[1] >= pair[0] + LAYOUT_INTERVAL,
            "jobs started at {} and {}",
            pair[0],
            pair[1]
        );
    }
    // Each job's input differs from the one before; each is in cast order.
    h.builder.settle();
    let calls = h.builder.layout_calls();
    for pair in calls.windows(2) {
        assert_ne!(pair[0].robots, pair[1].robots);
    }
    for call in &calls {
        let order: Vec<usize> = call
            .robots
            .iter()
            .map(|(k, _)| keys.iter().position(|x| x == k).unwrap())
            .collect();
        assert!(order.windows(2).all(|w| w[0] <= w[1]), "{order:?}");
    }
    // Once every robot is laid out and nothing changes, no job starts.
    h.until_drawn(&keys);
    let asked = h.builder.layouts_asked();
    for _ in 0..120 {
        h.frame().unwrap();
    }
    assert_eq!(h.builder.layouts_asked(), asked);
}

#[test]
fn a_layout_whose_input_changed_places_only_robots_still_eligible() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.until_drawn(&["a", "b"]);
    let (a1, b2) = (latest(&h, "a"), latest(&h, "b"));

    // A job lays out a replacement for b and a new key c, and is held.
    h.builder.hold_layouts();
    h.stage
        .set_creatures(&[spec("a", 1), spec("b", 3), spec("c", 5)]);
    let start = until_asked(&mut h);
    let (b3, c5) = (latest(&h, "b"), latest(&h, "c"));
    h.builder.settle();
    let job = h.builder.layout_calls().last().cloned().unwrap();
    assert_eq!(
        job.robots,
        [
            ("a".to_owned(), a1),
            ("b".to_owned(), b2),
            ("b".to_owned(), b3),
            ("c".to_owned(), c5)
        ]
    );

    // While it runs, c is removed and b's replacement replaced again.
    h.stage.set_creatures(&[spec("a", 1), spec("b", 4)]);
    h.frame().unwrap();
    h.frame().unwrap();
    let b4 = latest(&h, "b");
    let asked = h.builder.layouts_asked();
    land_layouts(&h);
    h.frame().unwrap();
    let job = h.builder.layout_call(job.job);
    let frame = h.last().unwrap();
    // Still inside the interval from the job's start.
    assert!(frame.stage_time < start + LAYOUT_INTERVAL);
    // Installed though its input changed: a and the b still shown stand
    // at the job's places; neither b3 nor c, no longer eligible, draws.
    assert_eq!(frame.keys(), ["a", "b"]);
    assert_eq!(frame.item("a").unwrap().generation, a1);
    assert_eq!(frame.item("b").unwrap().generation, b2);
    assert_eq!(frame.item("a").unwrap().offset, job.place("a", a1).unwrap());
    assert_eq!(frame.item("b").unwrap().offset, job.place("b", b2).unwrap());
    assert!(h
        .fake
        .frames()
        .iter()
        .all(|f| { f.item("c").is_none() && f.item("b").is_none_or(|i| i.generation != b3) }));

    // The next job, for the input as it is now, waits out the interval
    // from the held job's start.
    h.builder.release_layouts();
    let next_start = until_asked(&mut h);
    assert_eq!(h.builder.layouts_asked(), asked + 1);
    assert!(next_start >= start + LAYOUT_INTERVAL);
    h.builder.settle();
    let next = h.builder.layout_calls().last().cloned().unwrap();
    assert_eq!(
        next.robots,
        [
            ("a".to_owned(), a1),
            ("b".to_owned(), b2),
            ("b".to_owned(), b4)
        ]
    );
    h.until_latest_drawn("b");
}

#[test]
fn a_layout_for_a_stale_aspect_is_discarded_and_one_for_the_same_aspect_kept() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.builder.hold_layouts();
    h.stage.set_creatures(&[spec("a", 1)]);
    until_asked(&mut h);

    // The frame changes shape while the job runs: its layout is dropped.
    h.stage.resize(2 * WIDTH, HEIGHT, 1.0).unwrap();
    h.frame().unwrap();
    land_layouts(&h);
    h.frame().unwrap();
    assert!(h.last().unwrap().items.is_empty());
    // The next job lays out for the new shape, and the robot appears once
    // it lands.
    until_asked(&mut h);
    h.builder.settle();
    let call = h.builder.layout_calls().last().cloned().unwrap();
    assert_eq!((call.width_px, call.height_px), (2 * WIDTH, HEIGHT));
    assert!(h.fake.frames().iter().all(|f| f.items.is_empty()));
    land_layouts(&h);
    h.frame().unwrap();
    let frame = h.last().unwrap();
    assert_eq!(frame.keys(), ["a"]);
    let aspect = f64::from(2 * WIDTH) / f64::from(HEIGHT);
    assert_eq!(frame.view.unwrap().aspect, aspect);

    // A resize that keeps the shape keeps the job, and its framing.
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    until_asked(&mut h);
    h.stage.resize(4 * WIDTH, 2 * HEIGHT, 1.0).unwrap();
    h.frame().unwrap();
    land_layouts(&h);
    h.frame().unwrap();
    let frame = h.last().unwrap();
    assert_eq!(frame.keys(), ["a", "b"]);
    let call = h.builder.layout_calls().last().cloned().unwrap();
    assert_eq!((call.width_px, call.height_px), (2 * WIDTH, HEIGHT));
    assert_eq!(
        frame.view,
        Some(call.placed.unwrap().view.with_aspect(aspect))
    );
}

#[test]
fn robots_appear_as_layouts_land_while_each_layout_is_slower_than_the_builds() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    let keys = ["a", "b", "c", "d"];
    for key in keys {
        h.builder.hold(key);
    }
    h.builder.hold_layouts();
    let cast: Vec<_> = keys.iter().zip(SEEDS).map(|(k, s)| spec(k, s)).collect();
    h.stage.set_creatures(&cast);
    let mut seen = Seen::default();
    seen.frame(&mut h);

    h.builder.release("a");
    let asked = |h: &Harness| h.builder.layouts_asked();
    let mut jobs = asked(&h);
    for n in 1..keys.len() {
        // A layout job of the robots that have landed starts...
        for _ in 0..UNTIL_FRAMES {
            seen.frame(&mut h);
            if asked(&h) > jobs {
                break;
            }
        }
        assert_eq!(asked(&h), jobs + 1);
        jobs += 1;
        h.builder.settle();
        let call = h.builder.layout_calls().last().cloned().unwrap();
        let placed: Vec<&str> = call.robots.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(placed, keys[..n]);
        // ... and the next build lands before it finishes.
        h.builder.release(keys[n]);
        let frame = seen.frame(&mut h);
        assert_eq!(frame.keys(), keys[..n - 1]);
        // As it lands, the robots it placed appear; the one built since
        // waits for the next layout.
        land_layouts(&h);
        let frame = seen.frame(&mut h);
        assert_eq!(frame.keys(), keys[..n]);
    }
    for _ in 0..UNTIL_FRAMES {
        seen.frame(&mut h);
        if asked(&h) > jobs {
            break;
        }
    }
    land_layouts(&h);
    let frame = seen.frame(&mut h);
    assert_eq!(frame.keys(), keys);
}

#[test]
fn a_larger_replacement_keeps_the_old_place_until_a_layout_places_it() {
    let width = |seed: u32| {
        let print = rest_footprint(&robot(&genome(seed)));
        print.hi[0] - print.lo[0]
    };
    let larger = (2..12)
        .find(|s| width(*s) > width(1))
        .expect("a robot wider than seed 1's");
    let mut h = harness(Target::Image, BuildMode::Workers);
    h.stage.set_creatures(&[spec("a", 1), spec("b", 2)]);
    h.until_drawn(&["a", "b"]);
    let old = h.item("a");

    h.builder.hold_layouts();
    h.stage.set_creatures(&[spec("a", larger), spec("b", 2)]);
    until_asked(&mut h);
    let new = latest(&h, "a");
    h.builder.settle();
    let job = h.builder.layout_calls().last().cloned().unwrap();
    assert!(lays_out(&job, "a", new));
    // Built and drawable, the new robot waits; the old one keeps its place.
    for _ in 0..60 {
        h.frame().unwrap();
        let item = h.item("a");
        assert_eq!((item.generation, item.offset), (old.generation, old.offset));
    }
    land_layouts(&h);
    h.frame().unwrap();
    let job = h.builder.layout_call(job.job);
    let item = h.item("a");
    assert_eq!(item.generation, new);
    assert_eq!(item.offset, job.place("a", new).unwrap());
}

#[test]
fn every_frame_draws_publishes_and_announces_the_same_robots() {
    let mut h = harness(Target::Image, BuildMode::Workers);
    // Large enough that the layouts break no plaza rule of their own.
    h.stage.resize(1600, 1000, 1.0).unwrap();
    let mut seen = Seen::default();
    let phases: [&[(&str, u32)]; 5] = [
        &[("a", 1), ("b", 2), ("c", 3)],
        // Reordered.
        &[("c", 3), ("a", 1), ("b", 2)],
        // b replaced.
        &[("c", 3), ("a", 1), ("b", 4)],
        // a removed and d added.
        &[("c", 3), ("b", 4), ("d", 5)],
        // Reordered, and c replaced.
        &[("d", 5), ("b", 4), ("c", 6)],
    ];
    for phase in phases {
        let cast: Vec<_> = phase.iter().map(|(k, s)| spec(k, *s)).collect();
        h.stage.set_creatures(&cast);
        let order: Vec<&str> = phase.iter().map(|(k, _)| *k).collect();
        let mut settled = None;
        for n in 0..UNTIL_FRAMES {
            let frame = seen.frame(&mut h);
            // Drawn in cast order; a removed key is gone at once.
            let at: Vec<usize> = frame
                .keys()
                .iter()
                .map(|k| {
                    order
                        .iter()
                        .position(|o| o == k)
                        .expect("drawn keys are cast")
                })
                .collect();
            assert!(at.windows(2).all(|w| w[0] < w[1]), "{:?}", frame.keys());
            let all = order.iter().all(|k| {
                let latest = latest_asked(&h, k);
                latest.is_some() && frame.item(k).map(|i| i.generation) == latest
            });
            if all && settled.is_none() {
                settled = Some(n);
            }
            // A second of frames after every latest robot shows.
            if settled.is_some_and(|s| n >= s + 60) {
                break;
            }
        }
        assert!(settled.is_some(), "{order:?} all drawn");
    }
    assert_eq!(h.builder.most_layouts_in_flight(), 1);
}
