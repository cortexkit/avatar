//! Prints one digest per version over the canonical tree JSON of 300 random
//! genomes in every mood at three detail sizes.
use avatar_small_robots::{decode, decode_v2, decode_v3, decode_v4, Creature, GENOME_LEN, MOODS};
use avatar_svg::serialize_tree_json;

fn genome(seed: u64, index: u64) -> Box<[u8; GENOME_LEN]> {
    let mut key = [0_u8; 32];
    key[..8].copy_from_slice(&seed.to_le_bytes());
    key[8..16].copy_from_slice(&index.to_le_bytes());
    let mut hasher = blake3::Hasher::new_keyed(&key);
    hasher.update(b"avatar random_sheet genome");
    let mut genome = Box::new([0_u8; GENOME_LEN]);
    hasher.finalize_xof().fill(&mut genome[..]);
    genome
}

/// A version's name and its decoder.
type Decoder = (&'static str, fn(&[u8; GENOME_LEN]) -> Creature);

fn main() {
    let decoders: [Decoder; 4] = [
        ("v1", decode),
        ("v2", decode_v2),
        ("v3", decode_v3),
        ("v4", decode_v4),
    ];
    let handles: Vec<_> = decoders
        .into_iter()
        .map(|(name, d)| {
            std::thread::spawn(move || {
                let mut all = blake3::Hasher::new();
                for i in 0..300 {
                    let mut g = genome(91, i);
                    // Every other genome is strongly lopsided.
                    if i % 2 == 1 {
                        g[2560] = 190 + (i % 66) as u8;
                    }
                    let c = d(&g);
                    for mood in MOODS {
                        for px in [256, 72, 48] {
                            let tree = c.render_tree(mood, Some(px));
                            all.update(serialize_tree_json(&tree).as_bytes());
                        }
                    }
                }
                format!("{name}\t{}", all.finalize().to_hex())
            })
        })
        .collect();
    for h in handles {
        println!("{}", h.join().expect("a version's digest"));
    }
}
