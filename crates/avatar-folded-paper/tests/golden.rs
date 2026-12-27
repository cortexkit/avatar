//! Checks and mints the trees, SVGs, manifest and animal digests in `vectors/folded-paper/`.
//!
//! `UPDATE_GOLDEN=1 cargo test -p cortexkit-avatar-folded-paper --test golden`

use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

use avatar_folded_paper::{decode, render_tree, GENOME_LEN, MOODS, TYPE};
use avatar_svg::{serialize_tree, serialize_tree_json, Paint, Shape};

#[path = "../examples/support/mod.rs"]
mod support;

// The order, head counts and pose counts are part of the version 1 contract.
const ANIMALS: [(&str, usize, usize); 55] = [
    ("fox", 4, 4),
    ("bear", 2, 4),
    ("hare", 5, 4),
    ("owl", 5, 4),
    ("cat", 4, 4),
    ("frog", 3, 4),
    ("deer", 4, 3),
    ("songbird", 4, 4),
    ("monkey", 3, 4),
    ("gorilla", 3, 4),
    ("lemur", 3, 3),
    ("sloth", 3, 4),
    ("eagle", 3, 4),
    ("parrot", 4, 4),
    ("penguin", 4, 4),
    ("rooster", 3, 4),
    ("raven", 3, 4),
    ("hornbill", 3, 4),
    ("duck", 3, 4),
    ("flamingo", 3, 4),
    ("ostrich", 3, 3),
    ("elephant", 4, 4),
    ("rhino", 4, 4),
    ("hippo", 2, 4),
    ("warthog", 2, 4),
    ("pig", 3, 4),
    ("cow", 4, 4),
    ("buffalo", 2, 4),
    ("goat", 3, 4),
    ("ram", 2, 4),
    ("kudu", 2, 3),
    ("giraffe", 3, 4),
    ("zebra", 3, 4),
    ("horse", 3, 4),
    ("llama", 3, 4),
    ("wolf", 3, 4),
    ("fennec", 3, 3),
    ("hound", 5, 5),
    ("panda", 3, 4),
    ("redpanda", 3, 5),
    ("koala", 3, 4),
    ("raccoon", 3, 4),
    ("otter", 3, 4),
    ("turtle", 3, 4),
    ("crocodile", 3, 4),
    ("chameleon", 3, 4),
    ("lion", 3, 3),
    ("tiger", 3, 4),
    ("leopard", 3, 4),
    ("lynx", 3, 4),
    ("mouse", 4, 4),
    ("squirrel", 2, 4),
    ("beaver", 3, 4),
    ("hedgehog", 3, 3),
    ("meerkat", 3, 4),
];

fn animal_digests(vectors: &Path) -> String {
    let mut genome =
        support::genome(&vectors.join("wild/wild-port-0005.hex")).expect("read genome");
    let mut digests = String::new();
    for (index, (name, heads, bodies)) in ANIMALS.into_iter().enumerate() {
        let word = (((2 * index + 1) * 32_768) / ANIMALS.len()) as u16;
        genome[1024..1026].copy_from_slice(&word.to_be_bytes());
        assert_eq!(decode(&genome).animal, name, "animal at index {index}");
        let mut head_bytes = vec![None; heads];
        let mut body_bytes = vec![None; bodies];
        for byte in 0..=u8::MAX {
            genome[1026] = byte;
            genome[1047] = byte;
            let traits = decode(&genome);
            head_bytes[traits.head].get_or_insert(byte);
            body_bytes[traits.body].get_or_insert(byte);
        }
        let mut hash = blake3::Hasher::new();
        for head in &head_bytes {
            genome[1026] = head.expect("head kind must be reachable");
            for body in &body_bytes {
                genome[1047] = body.expect("body pose must be reachable");
                for scheme in 0..=1 {
                    genome[16_002] = (genome[16_002] & !1) | scheme;
                    for (_, mood) in MOODS {
                        let json = serialize_tree_json(&render_tree(&genome, mood));
                        hash.update(&(json.len() as u64).to_le_bytes());
                        hash.update(json.as_bytes());
                    }
                }
            }
        }
        writeln!(digests, "{name}\t{}", hash.finalize().to_hex()).unwrap();
    }
    digests
}

fn names_in(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

#[test]
fn golden_corpus_matches_the_committed_vectors() {
    let vectors = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors");
    let root = vectors.join("folded-paper");
    let corpus = fs::read_to_string(root.join("corpus.tsv")).expect("read folded-paper corpus.tsv");
    let wild = fs::read_to_string(vectors.join("wild/corpus.tsv")).expect("read wild corpus.tsv");
    let expected: Vec<_> = wild
        .lines()
        .filter_map(|line| {
            let (id, fields) = line.split_once('\t')?;
            (!id.starts_with('#') && fields.ends_with("\t1")).then_some(id)
        })
        .collect();
    assert_eq!(expected.len(), 12);
    let mut names = BTreeSet::new();
    let mut entries = Vec::new();
    let mut files = Vec::new();
    let mut rows = Vec::new();
    for line in corpus
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, moods, "1"] = fields[..] else {
            panic!("expected project_id, moods and version 1: {line:?}");
        };
        let bytes = support::genome(&vectors.join(format!("wild/{id}.hex"))).expect("read genome");
        rows.push(id);
        let moods: Vec<_> = moods.split(',').collect();
        if rows.len() == 1 {
            assert_eq!(moods, MOODS.map(|(name, _)| name));
        } else {
            assert_eq!(moods, ["neutral"]);
        }
        for mood in moods {
            let name = format!("{id}__{mood}");
            assert!(names.insert(name.clone()), "duplicate tree {name}");
            let (_, value) = MOODS.iter().find(|(name, _)| *name == mood).unwrap();
            let tree = render_tree(&bytes, *value);
            assert_eq!(tree.canvas, 240);
            assert!(tree.background.is_none() && tree.pixel_grid.is_none());
            assert!(!tree.primitives.is_empty(), "{name}");
            assert!(tree.primitives.iter().all(|p| {
                p.clip.is_none()
                    && p.role.is_none()
                    && matches!(p.paint, Paint::Solid { .. })
                    && matches!(p.shape, Shape::Path { closed: true, .. })
            }));
            let json = serialize_tree_json(&tree).into_bytes();
            let svg = serialize_tree(&tree);
            entries.push(format!(
                "    {{\"name\": \"{name}\", \"project_id\": \"{id}\", \"mood\": \"{mood}\", \"tree_bytes\": {}, \"tree_blake3\": \"{}\", \"svg_bytes\": {}, \"svg_blake3\": \"{}\"}}",
                json.len(), blake3::hash(&json).to_hex(), svg.len(), blake3::hash(&svg).to_hex(),
            ));
            files.push((format!("tree/{name}.json"), json));
            files.push((format!("tree-svg/{name}.svg"), svg));
        }
    }
    assert_eq!(
        rows,
        expected
            .into_iter()
            .flat_map(|id| [id.to_owned(), format!("{id}-flip")])
            .collect::<Vec<_>>()
    );
    assert_eq!(names.len(), 30);
    let manifest = format!(
        "{{\n  \"type\": \"{TYPE}\",\n  \"version\": 1,\n  \"genome_bytes\": {GENOME_LEN},\n  \"genomes\": \"vectors/wild/<project_id>.hex\",\n  \"trees\": [\n{}\n  ]\n}}\n",
        entries.join(",\n")
    );
    files.push(("manifest.json".to_owned(), manifest.into_bytes()));
    files.push((
        "animals.blake3".to_owned(),
        animal_digests(&vectors).into_bytes(),
    ));

    if std::env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
        for dir in ["tree", "tree-svg"] {
            fs::create_dir_all(root.join(dir)).expect("create golden directory");
        }
        for (name, bytes) in &files {
            fs::write(root.join(name), bytes).expect("write golden file");
        }
    }
    assert_eq!(
        names_in(&root),
        [
            "animals.blake3",
            "corpus.tsv",
            "manifest.json",
            "tree",
            "tree-svg"
        ]
        .map(str::to_owned)
        .into()
    );
    for (dir, ext) in [("tree", "json"), ("tree-svg", "svg")] {
        assert_eq!(
            names_in(&root.join(dir)),
            names.iter().map(|name| format!("{name}.{ext}")).collect()
        );
    }
    for (name, bytes) in files {
        let committed = fs::read(root.join(&name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
        assert!(
            committed == bytes,
            "{name} differs; mint with UPDATE_GOLDEN=1 only for an intended change"
        );
    }
}
