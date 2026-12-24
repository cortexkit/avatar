//! Prints one digest per version over the canonical tree JSON of 300 random
//! genomes in every mood: the same before and after a change that must not
//! change what is drawn.

use avatar_sprouts::{render_tree, render_tree_v2, render_tree_v3, render_tree_v4, GENOME_LEN};
use avatar_svg::wild::probe_genome;
use avatar_svg::{serialize_tree_json, Mood, RenderTree};

const MOODS: [Mood; 7] = [
    Mood::Neutral,
    Mood::Working,
    Mood::Happy,
    Mood::Waiting,
    Mood::Blocked,
    Mood::Sad,
    Mood::Sleepy,
];

/// A version's name and what draws it.
type Version = (&'static str, fn(&[u8; GENOME_LEN], Mood) -> RenderTree);

fn main() {
    let versions: [Version; 4] = [
        ("v1", render_tree),
        ("v2", render_tree_v2),
        ("v3", render_tree_v3),
        ("v4", render_tree_v4),
    ];
    let handles: Vec<_> = versions
        .into_iter()
        .map(|(name, draw)| {
            std::thread::spawn(move || {
                let mut all = blake3::Hasher::new();
                for seed in 0..300 {
                    let mut genome = Box::new(probe_genome(seed));
                    // Every other genome is strongly lopsided.
                    if seed % 2 == 1 {
                        genome[2048] = 190 + (seed % 66) as u8;
                    }
                    for mood in MOODS {
                        all.update(serialize_tree_json(&draw(&genome, mood)).as_bytes());
                    }
                }
                format!("{name}\t{}", all.finalize().to_hex())
            })
        })
        .collect();
    for handle in handles {
        println!("{}", handle.join().expect("a version's digest"));
    }
}
