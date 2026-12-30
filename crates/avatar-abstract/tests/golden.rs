//! Checks and mints the trees, SVGs, manifest and family digests in `vectors/abstract/`.
//!
//! `UPDATE_GOLDEN=1 cargo test -p cortexkit-avatar-abstract --test golden`

use std::{collections::BTreeSet, fmt::Write, fs, path::Path};

use avatar_abstract::{decode, render_tree, Family, GENOME_LEN, MOODS, TYPE};
use avatar_svg::{serialize_tree, serialize_tree_json, Mood};

/// Trees for small pictures, which have less detail: a size in pixels and a
/// genome that the size draws another tree of than the next larger size here
/// does. The golden images at these sizes are drawn from them.
const SMALL: [(u32, &str); 6] = [
    (48, "wild-port-0009"),
    (48, "wild-port-0043"),
    (48, "wild-port-0002"),
    (28, "wild-port-0031"),
    (28, "wild-port-0077"),
    (28, "wild-port-0016"),
];

type Genome = [u8; GENOME_LEN];

fn read_genome(path: &Path) -> Genome {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = text.trim();
    assert_eq!(hex.len(), 2 * GENOME_LEN, "{}", path.display());
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex digits"))
}

/// One digest for each family. The corpus draws only some of the families,
/// so here every genome of it draws each of them in turn: in neutral at full
/// detail and at the two small sizes, and the first two also in every other
/// mood.
fn family_digests(genomes: &[Genome]) -> String {
    let mut digests = String::new();
    for (index, family) in Family::ALL.into_iter().enumerate() {
        let middle = (2 * index + 1) * 0x8000 / Family::ALL.len();
        let mut hash = blake3::Hasher::new();
        let mut add = |genome: &Genome, mood: Mood, px: u32| {
            let json = serialize_tree_json(&render_tree(genome, mood, px));
            hash.update(&(json.len() as u64).to_le_bytes());
            hash.update(json.as_bytes());
        };
        for (n, genome) in genomes.iter().enumerate() {
            let mut genome = *genome;
            genome[1024..1026].copy_from_slice(&(middle as u16).to_be_bytes());
            assert_eq!(decode(&genome).family, family);
            for px in [0, 48, 28] {
                add(&genome, Mood::Neutral, px);
            }
            if n < 2 {
                for (_, mood) in &MOODS[1..] {
                    add(&genome, *mood, 0);
                }
            }
        }
        writeln!(digests, "{family:?}\t{}", hash.finalize().to_hex()).unwrap();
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
    let root = vectors.join("abstract");
    let corpus = fs::read_to_string(root.join("corpus.tsv")).expect("read abstract corpus.tsv");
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
    let mut genomes = Vec::new();
    for line in corpus
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [id, moods, "1"] = fields[..] else {
            panic!("expected project_id, moods and version 1: {line:?}");
        };
        let bytes = read_genome(&vectors.join(format!("wild/{id}.hex")));
        rows.push(id);
        genomes.push(bytes);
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
            let tree = render_tree(&bytes, *value, 0);
            assert_eq!(tree.canvas, 240);
            assert!(tree.background.is_none() && tree.pixel_grid.is_none());
            assert!(tree.primitives.iter().all(|p| p.role.is_none()), "{name}");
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

    let mut small_entries = Vec::new();
    let mut small_names = BTreeSet::new();
    for (px, id) in SMALL {
        let genome = &genomes[rows.iter().position(|row| *row == id).unwrap()];
        let tree = render_tree(genome, Mood::Neutral, px);
        let larger = if px == 28 { 48 } else { 0 };
        assert_ne!(
            tree,
            render_tree(genome, Mood::Neutral, larger),
            "{id} at {px} px"
        );
        let name = format!("{id}__neutral__{px}px");
        let json = serialize_tree_json(&tree).into_bytes();
        small_entries.push(format!(
            "    {{\"name\": \"{name}\", \"project_id\": \"{id}\", \"mood\": \"neutral\", \"size_px\": {px}, \"tree_bytes\": {}, \"tree_blake3\": \"{}\"}}",
            json.len(), blake3::hash(&json).to_hex(),
        ));
        files.push((format!("tree-small/{name}.json"), json));
        assert!(small_names.insert(format!("{name}.json")));
    }

    let manifest = format!(
        "{{\n  \"type\": \"{TYPE}\",\n  \"version\": 1,\n  \"genome_bytes\": {GENOME_LEN},\n  \"genomes\": \"vectors/wild/<project_id>.hex\",\n  \"trees\": [\n{}\n  ],\n  \"small_trees\": [\n{}\n  ]\n}}\n",
        entries.join(",\n"),
        small_entries.join(",\n")
    );
    files.push(("manifest.json".to_owned(), manifest.into_bytes()));
    files.push((
        "families.blake3".to_owned(),
        family_digests(&genomes).into_bytes(),
    ));

    if std::env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
        for dir in ["tree", "tree-svg", "tree-small"] {
            fs::create_dir_all(root.join(dir)).expect("create golden directory");
        }
        for (name, bytes) in &files {
            fs::write(root.join(name), bytes).expect("write golden file");
        }
    }
    assert_eq!(
        names_in(&root),
        [
            "corpus.tsv",
            "families.blake3",
            "manifest.json",
            "tree",
            "tree-small",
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
    assert_eq!(names_in(&root.join("tree-small")), small_names);
    for (name, bytes) in files {
        let committed = fs::read(root.join(&name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
        assert!(
            committed == bytes,
            "{name} differs; mint with UPDATE_GOLDEN=1 only for an intended change"
        );
    }
}
