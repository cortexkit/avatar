//! The committed golden corpus in `vectors/small-robots/`, and checks that
//! hold for every robot.
//!
//! The corpus is the 72 trees `corpus.tsv` lists, each genome read from the
//! committed `vectors/wild/<id>.hex` and drawn at its row's version. Version
//! 1 draws twelve genomes in neutral and one of them in all seven moods;
//! version 2 draws, in neutral, each of those twelve genomes followed by its
//! derived genome `<id>-flip`; version 3 draws the twelve genomes in
//! Blocked, the one mood it draws differently; version 4, which draws every
//! mood differently, draws the genomes and moods version 1 draws. A version
//! 1 tree is named `<id>__<mood>`, and a later version adds the version, as
//! in `<id>__v2__<mood>`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use avatar_svg::{serialize_tree, serialize_tree_json, RenderTree, Role, Shape};

use crate::{
    decode, mood_name, render_tree, render_tree_v2, render_tree_v3, render_tree_v4, Mood,
    GENOME_LEN, MOODS,
};

const TYPE: &str = "creature.small-robots";

fn vectors() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn root() -> PathBuf {
    vectors().join("small-robots")
}

/// One committed tree: the genome it is drawn from, its mood and the
/// version it is drawn at.
struct Case {
    project_id: String,
    mood: Mood,
    version: u32,
}

impl Case {
    /// Version 1 trees keep the names they shipped with. Later versions add
    /// a version infix, as wild's trees do, so one genome's trees from two
    /// versions can sit side by side.
    fn name(&self) -> String {
        match self.version {
            1 => format!("{}__{}", self.project_id, mood_name(self.mood)),
            version => format!("{}__v{version}__{}", self.project_id, mood_name(self.mood)),
        }
    }

    /// The tree this case's version draws for `genome`, at full detail.
    fn render(&self, genome: &[u8; GENOME_LEN]) -> RenderTree {
        match self.version {
            1 => render_tree(genome, self.mood, None),
            2 => render_tree_v2(genome, self.mood, None),
            3 => render_tree_v3(genome, self.mood, None),
            4 => render_tree_v4(genome, self.mood, None),
            version => panic!("{TYPE} has no version {version}"),
        }
    }
}

/// The corpus rows: each genome at its row's version in the moods its row
/// names.
fn corpus() -> Vec<Case> {
    let text = fs::read_to_string(root().join("corpus.tsv")).expect("read the corpus list");
    let mut cases = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let fields: Vec<&str> = line.split('\t').collect();
        let [project_id, moods, version] = fields[..] else {
            panic!("corpus row is not project_id, moods and version: {line:?}")
        };
        let version = match version {
            "1" => 1,
            "2" => 2,
            "3" => 3,
            "4" => 4,
            other => panic!("{TYPE} has versions 1 to 4, not {other:?}"),
        };
        for mood in moods.split(',') {
            let mood = MOODS
                .into_iter()
                .find(|m| mood_name(*m) == mood)
                .unwrap_or_else(|| panic!("unknown mood {mood:?}"));
            cases.push(Case {
                project_id: project_id.to_owned(),
                mood,
                version,
            });
        }
    }
    cases
}

/// The genomes of the version 1 rows, each once. The layout checks read
/// them through `decode`, which describes the version 1 robot; a version 2
/// row's derived genome decodes to the same robot as its reference genome,
/// so the version 2 rows would add no new robot.
pub(crate) fn corpus_ids() -> impl Iterator<Item = String> {
    corpus()
        .into_iter()
        .filter(|case| case.version == 1)
        .map(|case| case.project_id)
        .collect::<BTreeSet<_>>()
        .into_iter()
}

pub(crate) fn genome(project_id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = vectors().join("wild").join(format!("{project_id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let hex = hex.trim();
    assert_eq!(hex.len(), GENOME_LEN * 2, "{project_id} is a whole genome");
    let mut out = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome hex");
    }
    out
}

/// Every committed file the corpus mints, by path under `vectors/small-robots/`.
///
/// The manifest's top-level `version` is the version the type shipped with,
/// and an entry without a `version` of its own is drawn at it. Entries drawn
/// at a later version carry that version, so the entries listed before it
/// existed keep their bytes.
fn minted() -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut trees = Vec::new();
    for case in corpus() {
        let tree = case.render(&genome(&case.project_id));
        let json = serialize_tree_json(&tree).into_bytes();
        let svg = serialize_tree(&tree);
        let mut entry = serde_json::json!({
            "name": case.name(),
            "project_id": case.project_id,
            "mood": mood_name(case.mood),
            "tree_bytes": json.len(),
            "tree_blake3": blake3::hash(&json).to_hex().as_str(),
            "svg_bytes": svg.len(),
            "svg_blake3": blake3::hash(&svg).to_hex().as_str(),
        });
        if case.version != 1 {
            entry["version"] = serde_json::json!(case.version);
        }
        trees.push(entry);
        files.push((format!("tree/{}.json", case.name()), json));
        files.push((format!("tree-svg/{}.svg", case.name()), svg));
    }
    let manifest = serde_json::json!({
        "type": TYPE,
        "version": 1,
        "genome_bytes": GENOME_LEN,
        "trees": trees,
    });
    let mut manifest = serde_json::to_string_pretty(&manifest).expect("serialize the manifest");
    manifest.push('\n');
    files.push(("manifest.json".to_owned(), manifest.into_bytes()));
    files
}

fn entry_names(dir: &Path) -> BTreeSet<String> {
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

/// Writes the golden corpus. Run it with `UPDATE_GOLDEN=1` after a change
/// that is meant to change what the committed trees draw.
#[test]
#[ignore]
fn mint() {
    assert_eq!(
        std::env::var("UPDATE_GOLDEN").as_deref(),
        Ok("1"),
        "minting rewrites vectors/small-robots/; set UPDATE_GOLDEN=1 to do it"
    );
    for dir in ["tree", "tree-svg"] {
        let dir = root().join(dir);
        if dir.exists() {
            fs::remove_dir_all(&dir).expect("clear a minted directory");
        }
        fs::create_dir_all(&dir).expect("create a minted directory");
    }
    for (name, bytes) in minted() {
        fs::write(root().join(&name), bytes).unwrap_or_else(|e| panic!("write {name}: {e}"));
    }
    println!("minted {} trees into vectors/small-robots/", corpus().len());
}

/// The committed corpus is exactly what this generator draws: the same
/// files, byte for byte, and nothing else in the directory.
#[test]
fn golden_corpus_matches() {
    let files = minted();
    let mut top = BTreeSet::from(["corpus.tsv".to_owned()]);
    let mut trees = BTreeSet::new();
    let mut svgs = BTreeSet::new();
    for (name, bytes) in &files {
        let committed =
            fs::read(root().join(name)).unwrap_or_else(|e| panic!("read committed {name}: {e}"));
        assert!(
            committed == *bytes,
            "{name} differs from what the generator draws"
        );
        match name.split_once('/') {
            Some(("tree", file)) => {
                top.insert("tree".to_owned());
                trees.insert(file.to_owned());
            }
            Some(("tree-svg", file)) => {
                top.insert("tree-svg".to_owned());
                svgs.insert(file.to_owned());
            }
            _ => {
                top.insert(name.clone());
            }
        }
    }
    assert_eq!(entry_names(&root()), top);
    assert_eq!(entry_names(&root().join("tree")), trees);
    assert_eq!(entry_names(&root().join("tree-svg")), svgs);
    assert_eq!(
        trees.len(),
        72,
        "at version 1, twelve genomes in neutral plus six more moods of one; at version 2, \
         the twelve genomes and the genome derived from each, in neutral; at version 3, the \
         twelve genomes in Blocked; at version 4, what version 1 draws"
    );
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
        .expect("read the wild corpus list");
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

    let text = fs::read_to_string(root().join("corpus.tsv")).expect("read the corpus list");
    let row_count = text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .count();
    assert_eq!(
        row_count, 60,
        "12 rows at version 1, 24 at version 2, 12 at version 3 and 12 at version 4"
    );

    let cases = corpus();
    let drawn_at = |version: u32| -> Vec<(&str, Mood)> {
        cases
            .iter()
            .filter(|case| case.version == version)
            .map(|case| (case.project_id.as_str(), case.mood))
            .collect()
    };
    let version_1: Vec<&str> = cases
        .iter()
        .filter(|case| case.version == 1 && case.mood == Mood::Neutral)
        .map(|case| case.project_id.as_str())
        .collect();
    assert_eq!(version_1, references);
    let expected: Vec<String> = references
        .iter()
        .flat_map(|id| [id.clone(), format!("{id}-flip")])
        .collect();
    assert_eq!(
        drawn_at(2),
        expected
            .iter()
            .map(|id| (id.as_str(), Mood::Neutral))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        drawn_at(3),
        references
            .iter()
            .map(|id| (id.as_str(), Mood::Blocked))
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

/// The reference draws a ground shadow under every robot in every mood:
/// one ellipse under it, before everything else. That primitive, and only
/// it, carries the ground-shadow role, in every committed tree at its own
/// version.
#[test]
fn only_the_shadow_is_a_ground_shadow() {
    for case in corpus() {
        let tree = case.render(&genome(&case.project_id));
        let tagged: Vec<usize> = tree
            .primitives
            .iter()
            .enumerate()
            .filter(|(_, p)| p.role == Some(Role::GroundShadow))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(tagged, [0], "{}", case.name());
        let shadow = &tree.primitives[0];
        assert!(
            matches!(shadow.shape, Shape::Ellipse { .. }),
            "{}",
            case.name()
        );
        assert_eq!(shadow.label, "rb-shadow", "{}", case.name());
        assert!(
            tree.primitives[1..].iter().all(|p| p.label != "rb-shadow"),
            "{}",
            case.name()
        );
    }
}

/// The hull is painted the body colour the genome's creature.wild has. The
/// unversioned `decode` describes the version 1 robot, so this checks the
/// version 1 rows.
#[test]
fn body_is_the_wild_body_colour() {
    use avatar_svg::wild::{decode_genome, palette, render::css_rgb};
    for case in corpus()
        .iter()
        .filter(|c| c.version == 1 && c.mood == Mood::Neutral)
    {
        let bytes = genome(&case.project_id);
        let wild = decode_genome(&bytes);
        let expected = css_rgb(&palette::resolve(wild.recipe, wild.hue).body);
        let robot = decode(&bytes);
        assert_eq!(robot.body, expected, "{}", case.project_id);
        assert_eq!(
            usize::from(robot.palette_recipe),
            wild.recipe,
            "{}",
            case.project_id
        );
    }
}

/// Smaller drawings leave out detail, and every size draws without panic.
#[test]
fn detail_follows_the_size() {
    let bytes = genome("wild-port-0005");
    let full = render_tree(&bytes, Mood::Happy, None);
    assert_eq!(full, render_tree(&bytes, Mood::Happy, Some(256)));
    let icon = render_tree(&bytes, Mood::Happy, Some(48));
    assert!(icon.primitives.len() < full.primitives.len());
    // The reference draws a size of 0 as its own 240-unit frame.
    assert_eq!(
        render_tree(&bytes, Mood::Happy, Some(0)),
        render_tree(&bytes, Mood::Happy, Some(240))
    );
    for px in [1, 16, 56, 96, 1_080, 2_048, u32::MAX] {
        for mood in MOODS {
            assert!(!render_tree(&bytes, mood, Some(px)).primitives.is_empty());
        }
    }
}

/// Genomes from a fixed pseudo-random sequence draw in every mood, and
/// their trees serialize; the serializers assert every tree invariant.
#[test]
fn random_genomes_draw() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    for _ in 0..48 {
        let mut bytes = Box::new([0_u8; GENOME_LEN]);
        for byte in bytes.iter_mut() {
            // xorshift64: any fixed sequence will do.
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 32) as u8;
        }
        let robot = decode(&bytes);
        for mood in MOODS {
            for px in [None, Some(48), Some(96)] {
                let tree = robot.render_tree(mood, px);
                assert!(!serialize_tree_json(&tree).is_empty());
                assert!(!serialize_tree(&tree).is_empty());
            }
        }
    }
}

/// A robot whose temper waits without the closed arc waits at version 2
/// with its resting mouth, the one its neutral mood has, where version 1
/// opens it in a small o; a robot whose temper picks the arc keeps it.
/// Every other part of every mood, every pose and the robot's fit in the
/// frame are version 1's.
#[test]
fn version_2_waits_with_the_resting_mouth_in_place_of_the_o() {
    use crate::face::Form;
    use crate::mood::{MoodSpec, Version};
    use crate::robot::creature;
    let mut rounded = 0;
    for id in corpus_ids() {
        let bytes = genome(&id);
        let v1 = creature(&bytes, None, Version::V1);
        let v2 = creature(&bytes, None, Version::V2);
        assert_eq!(format!("{:?}", v2.fit), format!("{:?}", v1.fit), "{id}");
        for mood in MOODS {
            let m1 = v1.mood(mood);
            let mouth = if mood == Mood::Waiting && m1.mouth.form == Some(Form::O) {
                rounded += 1;
                v2.mood(Mood::Neutral).mouth
            } else {
                m1.mouth
            };
            let expected = MoodSpec {
                mouth,
                ..m1.clone()
            };
            assert_eq!(
                format!("{:?}", v2.mood(mood)),
                format!("{expected:?}"),
                "{id} {mood:?}"
            );
            assert_eq!(
                format!("{:?}", v2.pose(mood)),
                format!("{:?}", v1.pose(mood)),
                "{id} {mood:?}"
            );
        }
    }
    assert!(rounded > 0, "no reference robot waits with the o");
}
