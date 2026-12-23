//! The committed golden corpus in `vectors/pixel-critters/`: the 72 trees
//! `vectors/pixel-critters/corpus.tsv` names, as tree JSON and tree SVG,
//! with a manifest that pins each file's size and BLAKE3 hash. Each genome
//! is read from the committed `vectors/wild/<id>.hex` and drawn at its row's
//! version in the listed moods. Version 1 draws the twelve wild corpus
//! genomes in neutral, plus all seven moods of `wild-port-0005`; version 2
//! draws, in neutral, each of those twelve genomes followed by its derived
//! genome `<id>-flip`; version 3 draws the twelve genomes in Blocked, the
//! one mood it draws differently; version 4, which draws every mood
//! differently, draws the genomes and moods version 1 draws. Version 1 trees
//! are named `<id>__<mood>`, and later versions add the version, as in
//! `<id>__v2__<mood>`.
//!
//! `golden_corpus_matches_generator` checks the directory's exact contents.
//! To regenerate after an intended change (which for a shipped type is a
//! new version, never an edit of version 1), run
//! `UPDATE_GOLDEN=1 cargo test -p cortexkit-avatar-pixel-critters --test golden -- --ignored mint`
//! in a checkout, not on a build server, and review the trees.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use avatar_pixel_critters::{
    render_tree, render_tree_v2, render_tree_v3, render_tree_v4, GENOME_LEN, TYPE, VERSION,
};
use avatar_svg::{serialize_tree, serialize_tree_json, Mood, RenderTree, Shape};

/// The corpus rows: project id, moods and version.
const CORPUS: &str = include_str!("../../../vectors/pixel-critters/corpus.tsv");

struct Row {
    project_id: String,
    moods: Vec<String>,
    version: u32,
}

impl Row {
    /// Version 1 trees keep the names they shipped with. Later versions add
    /// a version infix, as wild's trees do, so one genome's trees from two
    /// versions can sit side by side.
    fn tree_name(&self, mood: &str) -> String {
        match self.version {
            1 => format!("{}__{mood}", self.project_id),
            version => format!("{}__v{version}__{mood}", self.project_id),
        }
    }

    /// The tree this row's version draws for `genome` in `mood`.
    fn render(&self, genome: &[u8; GENOME_LEN], mood: Mood) -> RenderTree {
        match self.version {
            1 => render_tree(genome, mood),
            2 => render_tree_v2(genome, mood),
            3 => render_tree_v3(genome, mood),
            4 => render_tree_v4(genome, mood),
            version => panic!("{TYPE} has no version {version}"),
        }
    }
}

fn rows() -> Vec<Row> {
    CORPUS
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [project_id, moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            Row {
                project_id: project_id.to_owned(),
                moods: moods.split(',').map(str::to_owned).collect(),
                version: version
                    .parse()
                    .unwrap_or_else(|_| panic!("corpus row has no version: {line:?}")),
            }
        })
        .collect()
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden_root() -> PathBuf {
    repo_root().join("vectors/pixel-critters")
}

fn parse_mood(name: &str) -> Mood {
    match name {
        "neutral" => Mood::Neutral,
        "working" => Mood::Working,
        "happy" => Mood::Happy,
        "waiting" => Mood::Waiting,
        "blocked" => Mood::Blocked,
        "sad" => Mood::Sad,
        "sleepy" => Mood::Sleepy,
        other => panic!("unknown mood {other:?}"),
    }
}

/// Reads a committed wild genome: 32,768 hex digits.
fn read_genome(project_id: &str) -> [u8; GENOME_LEN] {
    let path = repo_root().join(format!("vectors/wild/{project_id}.hex"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let text = text.trim();
    assert_eq!(text.len(), 2 * GENOME_LEN, "{project_id}: genome length");
    let mut genome = [0u8; GENOME_LEN];
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16)
            .unwrap_or_else(|e| panic!("{project_id}: byte {i}: {e}"));
    }
    genome
}

/// One golden tree: its file stem, the version that draws it and its two
/// serializations.
struct Golden {
    name: String,
    version: u32,
    tree: RenderTree,
    json: Vec<u8>,
    svg: Vec<u8>,
}

fn goldens() -> Vec<Golden> {
    let mut out = Vec::new();
    for row in rows() {
        let genome = read_genome(&row.project_id);
        for mood in &row.moods {
            let tree = row.render(&genome, parse_mood(mood));
            out.push(Golden {
                name: row.tree_name(mood),
                version: row.version,
                json: serialize_tree_json(&tree).into_bytes(),
                svg: serialize_tree(&tree),
                tree,
            });
        }
    }
    out
}

/// The manifest, written by hand so its bytes never depend on a JSON
/// library's key order. Every string in it is an identifier or hex. The
/// top-level `version` is version 1, which draws every tree whose entry
/// names no version; the entry of a tree drawn at a later version names
/// that version after the tree's name, so the version 1 entries keep the
/// bytes they shipped with.
fn manifest_bytes(producer_sha: &str, goldens: &[Golden]) -> Vec<u8> {
    let mut out = format!(
        "{{\n  \"type\": \"{TYPE}\",\n  \"version\": {VERSION},\n  \"genome_bytes\": {GENOME_LEN},\n  \"genomes\": \"vectors/wild/<project_id>.hex\",\n  \"producer_sha\": \"{producer_sha}\",\n  \"trees\": ["
    );
    for (i, g) in goldens.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        let version = if g.version == VERSION {
            String::new()
        } else {
            format!(", \"version\": {}", g.version)
        };
        out.push_str(&format!(
            "    {{\"name\": \"{}\"{version}, \"json_bytes\": {}, \"json_blake3\": \"{}\", \"svg_bytes\": {}, \"svg_blake3\": \"{}\"}}",
            g.name,
            g.json.len(),
            blake3::hash(&g.json).to_hex(),
            g.svg.len(),
            blake3::hash(&g.svg).to_hex(),
        ));
    }
    out.push_str("\n  ]\n}\n");
    out.into_bytes()
}

fn update_golden() -> bool {
    std::env::var_os("UPDATE_GOLDEN").is_some()
}

fn entry_names(path: &Path) -> BTreeSet<String> {
    fs::read_dir(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .map(|entry| {
            entry
                .expect("read directory entry")
                .file_name()
                .into_string()
                .expect("UTF-8 file name")
        })
        .collect()
}

fn assert_bytes(path: &Path, expected: &[u8]) {
    let actual = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    if actual != expected {
        let offset = expected
            .iter()
            .zip(&actual)
            .position(|(a, b)| a != b)
            .unwrap_or(expected.len().min(actual.len()));
        panic!(
            "golden drift in {}: first differing byte {offset}. Changing what a shipped version draws is a new version (docs/design/012-version-and-type-procedure.md); regenerate only for a new type with UPDATE_GOLDEN=1 and the ignored mint test.",
            path.display()
        );
    }
}

/// The producer SHA recorded in the committed manifest.
fn recorded_sha(manifest: &str) -> String {
    let start = manifest
        .find("\"producer_sha\": \"")
        .expect("manifest records a producer_sha")
        + "\"producer_sha\": \"".len();
    let sha = &manifest[start..start + 40];
    assert!(
        sha.bytes().all(|b| b.is_ascii_hexdigit()),
        "producer_sha is a 40-digit git SHA"
    );
    sha.to_owned()
}

#[test]
fn golden_corpus_matches_generator() {
    if update_golden() {
        return;
    }
    let root = golden_root();
    let goldens = goldens();
    assert_eq!(
        goldens.len(),
        72,
        "at version 1, twelve genomes in neutral plus six more moods of one; at version 2, \
         the twelve genomes and the genome derived from each, in neutral; at version 3, the \
         twelve genomes in Blocked; at version 4, what version 1 draws"
    );
    let manifest = fs::read_to_string(root.join("manifest.json")).expect("read manifest.json");
    let sha = recorded_sha(&manifest);
    assert_bytes(&root.join("manifest.json"), &manifest_bytes(&sha, &goldens));
    for g in &goldens {
        assert_bytes(&root.join("tree").join(format!("{}.json", g.name)), &g.json);
        assert_bytes(
            &root.join("tree-svg").join(format!("{}.svg", g.name)),
            &g.svg,
        );
    }
    // Exactly these files, and nothing else.
    let expect = |suffix: &str| -> BTreeSet<String> {
        goldens
            .iter()
            .map(|g| format!("{}.{suffix}", g.name))
            .collect()
    };
    assert_eq!(
        entry_names(&root),
        ["corpus.tsv", "manifest.json", "tree", "tree-svg"]
            .map(str::to_owned)
            .into_iter()
            .collect::<BTreeSet<_>>()
    );
    assert_eq!(entry_names(&root.join("tree")), expect("json"));
    assert_eq!(entry_names(&root.join("tree-svg")), expect("svg"));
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
    let path = repo_root().join("vectors/wild/corpus.tsv");
    let wild = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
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

    let rows = rows();
    let version_1: Vec<&str> = rows
        .iter()
        .filter(|row| row.version == 1)
        .map(|row| row.project_id.as_str())
        .collect();
    assert_eq!(version_1, references);
    let version_2: Vec<&Row> = rows.iter().filter(|row| row.version == 2).collect();
    let expected: Vec<String> = references
        .iter()
        .flat_map(|id| [id.clone(), format!("{id}-flip")])
        .collect();
    assert_eq!(
        version_2
            .iter()
            .map(|row| row.project_id.clone())
            .collect::<Vec<_>>(),
        expected
    );
    for row in &version_2 {
        assert_eq!(row.moods, ["neutral"], "{}", row.project_id);
    }
    let version_3: Vec<&Row> = rows.iter().filter(|row| row.version == 3).collect();
    assert_eq!(
        version_3
            .iter()
            .map(|row| row.project_id.clone())
            .collect::<Vec<_>>(),
        references
    );
    for row in &version_3 {
        assert_eq!(row.moods, ["blocked"], "{}", row.project_id);
    }
    let drawn_at = |version: u32| -> Vec<(&str, &[String])> {
        rows.iter()
            .filter(|row| row.version == version)
            .map(|row| (row.project_id.as_str(), row.moods.as_slice()))
            .collect()
    };
    assert_eq!(
        drawn_at(4),
        drawn_at(1),
        "version 4 rows repeat version 1's"
    );
    assert_eq!(
        rows.len(),
        60,
        "12 rows at version 1, 24 at version 2, 12 at version 3 and 12 at version 4"
    );

    for id in &references {
        let reference = read_genome(id);
        let derived = read_genome(&format!("{id}-flip"));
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

#[test]
fn golden_trees_are_whole_cells_on_the_grid_and_carry_no_role() {
    for g in goldens() {
        let tree = &g.tree;
        assert_eq!(tree.canvas, 24, "{}", g.name);
        assert_eq!(tree.pixel_grid, Some(24), "{}", g.name);
        assert_eq!(
            tree.extent(),
            2_400,
            "{}: a cell is 100 coordinates",
            g.name
        );
        assert!(tree.background.is_none(), "{}", g.name);
        assert!(!tree.primitives.is_empty(), "{}", g.name);
        for p in &tree.primitives {
            // The reference draws no ground shadow, so no primitive may
            // claim to be one.
            assert_eq!(p.role, None, "{}: {}", g.name, p.label);
            let Shape::Rect { x, y, w, h } = p.shape else {
                panic!("{}: {} is not a rectangle", g.name, p.label);
            };
            assert!(
                [x, y, w, h].iter().all(|v| v % 100 == 0),
                "{}: {} is not whole cells",
                g.name,
                p.label
            );
            assert!(x >= 0 && y >= 0 && w > 0 && h > 0 && x + w <= 2_400 && y + h <= 2_400);
        }
    }
}

#[test]
#[ignore = "writes vectors/pixel-critters; run with UPDATE_GOLDEN=1 in a checkout"]
fn mint() {
    assert!(
        update_golden(),
        "set UPDATE_GOLDEN=1 to rewrite vectors/pixel-critters"
    );
    let root = golden_root();
    let goldens = goldens();
    for dir in ["tree", "tree-svg"] {
        let path = root.join(dir);
        if path.exists() {
            fs::remove_dir_all(&path).expect("clear the old golden files");
        }
        fs::create_dir_all(&path).expect("create golden directory");
    }
    for g in &goldens {
        fs::write(root.join("tree").join(format!("{}.json", g.name)), &g.json)
            .expect("write tree JSON");
        fs::write(
            root.join("tree-svg").join(format!("{}.svg", g.name)),
            &g.svg,
        )
        .expect("write tree SVG");
    }
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(repo_root())
        .output()
        .expect("run git rev-parse HEAD");
    assert!(output.status.success(), "git rev-parse HEAD failed");
    let sha = String::from_utf8(output.stdout).expect("UTF-8 SHA");
    fs::write(
        root.join("manifest.json"),
        manifest_bytes(sha.trim(), &goldens),
    )
    .expect("write manifest");
    println!("minted {} pixel-critters trees", goldens.len());
}
