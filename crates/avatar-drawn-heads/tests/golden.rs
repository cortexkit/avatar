//! The committed golden corpus of `creature.drawn-heads` in
//! `vectors/drawn-heads/`.
//!
//! `corpus.tsv` lists the genomes, moods and versions of the 72 trees, each
//! genome read from the committed `vectors/wild/<id>.hex`. Version 1 draws
//! twelve wild genomes in neutral and all seven moods of the first; version
//! 2 draws, in neutral, each of those twelve genomes followed by its derived
//! genome `<id>-flip`; version 3 draws the twelve genomes in Blocked, the
//! one mood it draws differently; version 4, which draws every mood
//! differently, draws the genomes and moods version 1 draws. A version 1
//! tree is named `<id>__<mood>`, and a later version adds the version, as in
//! `<id>__v2__<mood>`. For each tree the directory holds its canonical JSON
//! (`tree/`) and its generic SVG (`tree-svg/`), and `manifest.json` pins
//! each file's size and BLAKE3 hash.
//! This test checks that the directory holds exactly those files and that
//! each equals what the generator draws today.
//!
//! To mint after an intended change, run with `UPDATE_GOLDEN=1`; the files
//! are rewritten and then checked.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use avatar_drawn_heads::{
    mood_name, render_tree, render_tree_v2, render_tree_v3, render_tree_v4, CREATURE_TYPE,
    GENOME_LEN, MOODS,
};
use avatar_svg::{serialize_tree, serialize_tree_json, Mood, RenderTree};

fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn root() -> PathBuf {
    vectors().join("drawn-heads")
}

/// One row of `corpus.tsv`.
struct Row {
    project_id: String,
    moods: Vec<Mood>,
    version: u32,
}

impl Row {
    /// Version 1 trees keep the names they shipped with. Later versions add
    /// a version infix, as wild's trees do, so one genome's trees from two
    /// versions can sit side by side.
    fn tree_name(&self, mood: Mood) -> String {
        match self.version {
            1 => format!("{}__{}", self.project_id, mood_name(mood)),
            version => format!("{}__v{version}__{}", self.project_id, mood_name(mood)),
        }
    }

    /// The tree this row's version draws for `genome` in `mood`, at full
    /// detail.
    fn render(&self, genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
        match self.version {
            1 => render_tree(genome, mood, None),
            2 => render_tree_v2(genome, mood, None),
            3 => render_tree_v3(genome, mood, None),
            4 => render_tree_v4(genome, mood, None),
            version => panic!("{CREATURE_TYPE} has no version {version}"),
        }
    }
}

/// The corpus rows: each genome at its row's version in the moods its row
/// names.
fn corpus() -> Vec<Row> {
    let text = fs::read_to_string(root().join("corpus.tsv")).expect("read corpus.tsv");
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [project_id, moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            Row {
                project_id: project_id.to_owned(),
                moods: moods
                    .split(',')
                    .map(|name| {
                        *MOODS
                            .iter()
                            .find(|m| mood_name(**m) == name)
                            .unwrap_or_else(|| panic!("unknown mood {name:?}"))
                    })
                    .collect(),
                version: match version {
                    "1" => 1,
                    "2" => 2,
                    "3" => 3,
                    "4" => 4,
                    other => panic!("{CREATURE_TYPE} has versions 1 to 4, not {other:?}"),
                },
            }
        })
        .collect()
}

fn genome(project_id: &str) -> [u8; GENOME_LEN] {
    let hex = fs::read_to_string(vectors().join("wild").join(format!("{project_id}.hex")))
        .expect("read wild genome");
    assert_eq!(hex.len(), 2 * GENOME_LEN, "{project_id}.hex length");
    let mut out = [0u8; GENOME_LEN];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex genome");
    }
    out
}

/// Every golden file the generator produces today, by path under the root.
///
/// The manifest is written by hand, so its bytes never depend on a JSON
/// library's key order. Its top-level `version` is version 1, which draws
/// every tree whose entry names no version; the entry of a tree drawn at a
/// later version names that version right after the tree's name, so the
/// version 1 entries keep the bytes they shipped with.
fn expected_files() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut entries = Vec::new();
    for row in corpus() {
        let bytes = genome(&row.project_id);
        for &mood in &row.moods {
            let name = row.tree_name(mood);
            let tree = row.render(&bytes, mood);
            let json = serialize_tree_json(&tree).into_bytes();
            let svg = serialize_tree(&tree);
            let version = match row.version {
                1 => String::new(),
                version => format!(", \"version\": {version}"),
            };
            entries.push(format!(
                "    {{\"name\": \"{name}\"{version}, \"project_id\": \"{}\", \"mood\": \"{}\", \"tree_bytes\": {}, \"tree_blake3\": \"{}\", \"svg_bytes\": {}, \"svg_blake3\": \"{}\"}}",
                row.project_id,
                mood_name(mood),
                json.len(),
                blake3::hash(&json).to_hex(),
                svg.len(),
                blake3::hash(&svg).to_hex(),
            ));
            files.push((format!("tree/{name}.json"), json));
            files.push((format!("tree-svg/{name}.svg"), svg));
        }
    }
    let manifest = format!(
        "{{\n  \"type\": \"{CREATURE_TYPE}\",\n  \"version\": 1,\n  \"genome_bytes\": {GENOME_LEN},\n  \"genomes\": \"vectors/wild/<project_id>.hex\",\n  \"trees\": [\n{}\n  ]\n}}\n",
        entries.join(",\n")
    );
    files.push(("manifest.json".to_owned(), manifest.into_bytes()));
    files
}

fn names_in(dir: &Path) -> BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .into_string()
                .expect("UTF-8 name")
        })
        .collect()
}

#[test]
fn golden_corpus_matches_the_committed_vectors() {
    let files = expected_files();
    let root = root();
    if std::env::var("UPDATE_GOLDEN").as_deref() == Ok("1") {
        for dir in ["tree", "tree-svg"] {
            let dir = root.join(dir);
            if dir.exists() {
                fs::remove_dir_all(&dir).expect("clear a golden directory");
            }
            fs::create_dir_all(&dir).expect("create a golden directory");
        }
        for (name, bytes) in &files {
            fs::write(root.join(name), bytes).expect("write a golden file");
        }
    }
    // The directory holds exactly the corpus list, the manifest and the trees.
    let top: BTreeSet<String> = ["corpus.tsv", "manifest.json", "tree", "tree-svg"]
        .map(str::to_owned)
        .into();
    assert_eq!(names_in(&root), top);
    for dir in ["tree", "tree-svg"] {
        let wanted: BTreeSet<String> = files
            .iter()
            .filter_map(|(name, _)| name.strip_prefix(&format!("{dir}/")).map(str::to_owned))
            .collect();
        assert_eq!(
            wanted.len(),
            72,
            "at version 1, twelve genomes in neutral plus six more moods of one; at version 2, \
             the twelve genomes and the genome derived from each, in neutral; at version 3, \
             the twelve genomes in Blocked; at version 4, what version 1 draws"
        );
        assert_eq!(
            names_in(&root.join(dir)),
            wanted,
            "{dir}/ holds other files"
        );
    }
    for (name, bytes) in &files {
        let committed = fs::read(root.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"));
        assert!(
            committed == *bytes,
            "{name} differs from what the generator draws; mint with UPDATE_GOLDEN=1 only for an intended change"
        );
    }
}

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BIT_BYTE: usize = 16_002;

/// The version 2 rows draw, in neutral, each reference genome (a version 1
/// row of `vectors/wild/corpus.tsv`) followed by its derived genome
/// `<id>-flip`, which differs from it only in bit 0 of byte 16,002. The
/// version 1 rows draw the reference genomes only, the version 3 rows draw
/// each of them in Blocked, and the version 4 rows draw the version 1 rows'
/// genomes and moods.
#[test]
fn version_2_rows_draw_each_reference_genome_and_its_derived_genome() {
    let wild = fs::read_to_string(vectors().join("wild").join("corpus.tsv"))
        .expect("read the wild corpus.tsv");
    let references: Vec<String> = wild
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [project_id, _moods, version] = fields[..] else {
                panic!("wild corpus row is not project_id, moods and version: {line:?}")
            };
            (version == "1").then(|| project_id.to_owned())
        })
        .collect();
    assert_eq!(references.len(), 12, "twelve reference genomes");

    let rows = corpus();
    assert_eq!(
        rows.len(),
        60,
        "12 rows at version 1, 24 at version 2, 12 at version 3 and 12 at version 4"
    );
    let drawn_at = |version: u32| -> Vec<(&str, &[Mood])> {
        rows.iter()
            .filter(|row| row.version == version)
            .map(|row| (row.project_id.as_str(), row.moods.as_slice()))
            .collect()
    };
    let version_1: Vec<&str> = drawn_at(1).into_iter().map(|(id, _)| id).collect();
    assert_eq!(version_1, references);
    let expected: Vec<String> = references
        .iter()
        .flat_map(|id| [id.clone(), format!("{id}-flip")])
        .collect();
    assert_eq!(
        drawn_at(2),
        expected
            .iter()
            .map(|id| (id.as_str(), &[Mood::Neutral][..]))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        drawn_at(3),
        references
            .iter()
            .map(|id| (id.as_str(), &[Mood::Blocked][..]))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        drawn_at(4),
        drawn_at(1),
        "version 4 rows repeat version 1's"
    );

    for id in &references {
        let reference = genome(id);
        let derived = genome(&format!("{id}-flip"));
        let differing: Vec<usize> = (0..GENOME_LEN)
            .filter(|&i| reference[i] != derived[i])
            .collect();
        assert_eq!(differing, [SCHEME_BIT_BYTE], "{id}-flip");
        assert_eq!(
            reference[SCHEME_BIT_BYTE] ^ derived[SCHEME_BIT_BYTE],
            1,
            "{id}-flip"
        );
    }
}
