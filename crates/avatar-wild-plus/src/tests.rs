use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use avatar_svg::{serialize_tree, serialize_tree_json, Effect, Mood, Primitive, RenderTree, Role};
use serde_json::{json, Value};

use super::*;

/// The frozen list of genomes and moods the golden trees are drawn from.
const CORPUS: &str = include_str!("../../../vectors/wild-plus/corpus.tsv");

/// Each golden tree's name, JSON length and BLAKE3 hash, as `tests::mint`
/// printed them. A change to what the type draws shows up here as well as in
/// the files, so it cannot pass review as a refreshed fixture alone.
const TREE_PINS: &[(&str, usize, &str)] = &[
    (
        "wild-port-0005__neutral",
        483470,
        "2ba1c0154b72896cd0de05ab3c364fba3d75a205305b9ec1cf77615783c654b3",
    ),
    (
        "wild-port-0005__working",
        489425,
        "9cb4d640ce6c083024299755da62ba5d3f9340dd6a6641a5930ddf1196f7bed9",
    ),
    (
        "wild-port-0005__happy",
        501372,
        "aeea82b7db5e10146e14d29020709b18edaab78ed8407b0a7ed71e2da32c32ee",
    ),
    (
        "wild-port-0005__waiting",
        487382,
        "1425d0d5f0d2330faa6d69a3b50be60c79cf8cc46f68aa00a15139bb8c1c3f10",
    ),
    (
        "wild-port-0005__blocked",
        499683,
        "1d164599a000485d30e69b8c06b81b69a4d7b2cdcc057445b81f5623620bdf21",
    ),
    (
        "wild-port-0005__sad",
        498877,
        "fa4de6f1aebda9d4d58f0213d326ea0ae673819b57b11225bf968075e1a9b402",
    ),
    (
        "wild-port-0005__sleepy",
        489891,
        "38113a166a7bb0da1ee95cebfc8b38de27561d6ee062d83652681e0a97abd839",
    ),
    (
        "wild-port-0031__neutral",
        312217,
        "6c1dcd84af03326d515eb715e46bb4a29e31967c34f3b1385e50dbba4591438a",
    ),
    (
        "wild-port-0009__neutral",
        202331,
        "525e79d72abc32d92a56e391a09e150a7eaea39f3cb90acb29bc14120a01269c",
    ),
    (
        "wild-port-0022__neutral",
        507323,
        "7789f6972b775e84b8b326c9019b8f671ba961988fb1e32e4a27009ef48ba481",
    ),
    (
        "wild-port-0077__neutral",
        585466,
        "db655a8e983b16e703e43fe0227244fda860e9c11283df27cbd6c291390b1e3e",
    ),
    (
        "wild-port-0043__neutral",
        155156,
        "65d9dc6e12a067705c51f38a8ea29617c12f61fc9dabfe87c87f1e651419a776",
    ),
    (
        "wild-port-0016__neutral",
        112826,
        "86a72f4abdcb211d842994e8f2461832330fbbc50809d9a9f3cadbb2a00806d7",
    ),
    (
        "wild-port-0021__neutral",
        451988,
        "65d631e1ccde38bf2737531b4faf6a27e3f3edfb2e87e2a1954054880715e4dc",
    ),
    (
        "wild-port-0000__neutral",
        146337,
        "cea1bffdbb9db291e5b75275a8876706b49cbdda9a13035b36d6b67c41a2241e",
    ),
    (
        "wild-port-0001__neutral",
        236573,
        "57f7da2e7e2b57c70fb67d3d0976d1e0495de6c659742dab9655bae783a067ac",
    ),
    (
        "wild-port-0002__neutral",
        202530,
        "da82802fe32158113d3f37ab6827de53bc068cad51a3e4ac4fa8a088470882e0",
    ),
    (
        "wild-port-0007__neutral",
        698142,
        "95267378ee82c45209c4a188b6b08b585c919b44f8f9e38d6890160e153e2f41",
    ),
    (
        "wild-port-0005__v2__neutral",
        483470,
        "2ba1c0154b72896cd0de05ab3c364fba3d75a205305b9ec1cf77615783c654b3",
    ),
    (
        "wild-port-0005-flip__v2__neutral",
        483945,
        "1fe726ce86b6edc95d42fdc4ebee50c71006fffd1925ca9103543ea15d6724c6",
    ),
    (
        "wild-port-0031__v2__neutral",
        312229,
        "eafe98141d850891c8e2c38151fd767d39be3e530e7d59bb88d64f66c9b450ac",
    ),
    (
        "wild-port-0031-flip__v2__neutral",
        312217,
        "6c1dcd84af03326d515eb715e46bb4a29e31967c34f3b1385e50dbba4591438a",
    ),
    (
        "wild-port-0009__v2__neutral",
        202331,
        "525e79d72abc32d92a56e391a09e150a7eaea39f3cb90acb29bc14120a01269c",
    ),
    (
        "wild-port-0009-flip__v2__neutral",
        202333,
        "47997170955f7a702d5089deb9883941257c4e7a3d55dc4853275de5f99643e0",
    ),
    (
        "wild-port-0022__v2__neutral",
        507323,
        "7789f6972b775e84b8b326c9019b8f671ba961988fb1e32e4a27009ef48ba481",
    ),
    (
        "wild-port-0022-flip__v2__neutral",
        507370,
        "90d6af88992cc61e6b32f85e154cbddce5e698a5a908f2c5ed4ba6bdddf10e28",
    ),
    (
        "wild-port-0077__v2__neutral",
        585466,
        "db655a8e983b16e703e43fe0227244fda860e9c11283df27cbd6c291390b1e3e",
    ),
    (
        "wild-port-0077-flip__v2__neutral",
        585466,
        "079517131d0d57db5c12e68cafc8d70531bb018b6771ee65c0ecc2cf5ac6db2b",
    ),
    (
        "wild-port-0043__v2__neutral",
        155156,
        "65d9dc6e12a067705c51f38a8ea29617c12f61fc9dabfe87c87f1e651419a776",
    ),
    (
        "wild-port-0043-flip__v2__neutral",
        155169,
        "62b52fb251853ee2151345c3edf9839ee2b80130772c58e0b308509520fdfffb",
    ),
    (
        "wild-port-0016__v2__neutral",
        112775,
        "db81aa21d363cc77f0ef158d59ebf999d29b30d9f63647d911345eef14419b82",
    ),
    (
        "wild-port-0016-flip__v2__neutral",
        112826,
        "86a72f4abdcb211d842994e8f2461832330fbbc50809d9a9f3cadbb2a00806d7",
    ),
    (
        "wild-port-0021__v2__neutral",
        451984,
        "c18b58aeb4d44aca0a6f2051b0089f4b7255161535e0a3274f379e269660747a",
    ),
    (
        "wild-port-0021-flip__v2__neutral",
        451988,
        "65d631e1ccde38bf2737531b4faf6a27e3f3edfb2e87e2a1954054880715e4dc",
    ),
    (
        "wild-port-0000__v2__neutral",
        146337,
        "cea1bffdbb9db291e5b75275a8876706b49cbdda9a13035b36d6b67c41a2241e",
    ),
    (
        "wild-port-0000-flip__v2__neutral",
        146314,
        "42df2bb9a52f1d19698ca8c95f88941c3d34add9185439251d67cc378a6dea5b",
    ),
    (
        "wild-port-0001__v2__neutral",
        236567,
        "5236ec5b562107b2400ed39c898560b09eabf64149e89ff5fd874d99fc75aa1c",
    ),
    (
        "wild-port-0001-flip__v2__neutral",
        236573,
        "57f7da2e7e2b57c70fb67d3d0976d1e0495de6c659742dab9655bae783a067ac",
    ),
    (
        "wild-port-0002__v2__neutral",
        202516,
        "e95c223420b9796e1ff2d7da061a8032181995cb8cc7610634cb67583edb1c55",
    ),
    (
        "wild-port-0002-flip__v2__neutral",
        202530,
        "da82802fe32158113d3f37ab6827de53bc068cad51a3e4ac4fa8a088470882e0",
    ),
    (
        "wild-port-0007__v2__neutral",
        698142,
        "95267378ee82c45209c4a188b6b08b585c919b44f8f9e38d6890160e153e2f41",
    ),
    (
        "wild-port-0007-flip__v2__neutral",
        698099,
        "928be8435d5f7a05969bf6294624ba5bc3307297e5164b7b68ddcbf9c42d5a09",
    ),
    (
        "wild-port-0005__v3__blocked",
        498053,
        "50915f503ac604a6d58fe0af163936a7027e748fb2c69ffc55e58c3e326d24f5",
    ),
    (
        "wild-port-0031__v3__blocked",
        321887,
        "7df321d417c4b14f386b3bdc302a34af27e473ce4d1b940fa7ddbc03b152c75b",
    ),
    (
        "wild-port-0009__v3__blocked",
        212142,
        "6f841052482d18f601097a9391ec2a63dfcbb7e0fa3f245a27dc5037ea90510d",
    ),
    (
        "wild-port-0022__v3__blocked",
        524574,
        "0187de3111ca939567824a4d821a67b529f102f08e78d3598217e58b8ed9df6f",
    ),
    (
        "wild-port-0077__v3__blocked",
        600974,
        "75afa65aeb8194efd245046412791af245ed08db62ff8821e903f5ca242fb92c",
    ),
    (
        "wild-port-0043__v3__blocked",
        161517,
        "6823d48d7e71f3295dabda2272d490ffa5d5b9761daa3db828d873c8b23c316e",
    ),
    (
        "wild-port-0016__v3__blocked",
        120776,
        "76b0e8874e533322378ea1ee6a7f4053d47677445ba3a92ea8b46e7d51f683bd",
    ),
    (
        "wild-port-0021__v3__blocked",
        466629,
        "efe44a344ed13ac861eed9a23224a89ec6a4d06c3bcfbee6392de241d3feab9b",
    ),
    (
        "wild-port-0000__v3__blocked",
        161328,
        "a1e6478d358289880406d9b4733f0c3eb331dd60327976968bd47c15b66d8c08",
    ),
    (
        "wild-port-0001__v3__blocked",
        248362,
        "efec183dad94e16c9e7f30b8583b94f33f30e52b5f144990e5b6592feca82695",
    ),
    (
        "wild-port-0002__v3__blocked",
        213172,
        "36298805bfd5be9c6e89d02d43953e64775fbc20715ab3517801a74884ccd116",
    ),
    (
        "wild-port-0007__v3__blocked",
        714944,
        "655724a8c2ef028e3a57f7db2633973a25e403be0b9cc8e6de6d74496e510534",
    ),
    (
        "wild-port-0005__v4__neutral",
        502538,
        "65441966d3b8766dfec4165a2869b8b6563ca7c5af2c527262ab2338d38d02e0",
    ),
    (
        "wild-port-0005__v4__working",
        508607,
        "d37b15c02b569ff8821385344332387047142ee178db0b5e7b6ed5760dc62718",
    ),
    (
        "wild-port-0005__v4__happy",
        520442,
        "428e8fc7b45928585dc4dcd3043a7f1d3131984ed8adeb6dfd70c82527412667",
    ),
    (
        "wild-port-0005__v4__waiting",
        508579,
        "73c2dc0a964c3da8cb740dfe2b81aaeca2b1fae242474379d5171f6ee22eb55f",
    ),
    (
        "wild-port-0005__v4__blocked",
        517226,
        "bfc83943362bd33070b33fbf1a6ed2674df63ec29ed574d5fdd8ed70e122053d",
    ),
    (
        "wild-port-0005__v4__sad",
        518052,
        "0da085dfe5980eb29eba228df200d04e78bf252f33ad8add7bb3e707ae8f87d6",
    ),
    (
        "wild-port-0005__v4__sleepy",
        508960,
        "b737028974a0dec5e2a8e6b0100b40ec612d376158746cde4a021e8732e2a41b",
    ),
    (
        "wild-port-0031__v4__neutral",
        323300,
        "f00396b85c9f5fa12a052741532a4c229872417dd507417f338b51c3044d59ed",
    ),
    (
        "wild-port-0009__v4__neutral",
        192656,
        "9de806115c0f30319ba1a01cf31e371d3f1f8cff3ead60be4189a0a5cca8f506",
    ),
    (
        "wild-port-0022__v4__neutral",
        503553,
        "ae953a73164deb672a63114b1a482bb757e473480ae3960c15d65d4fe83ae091",
    ),
    (
        "wild-port-0077__v4__neutral",
        561815,
        "2dde7a6708d6e5df2c636a0bc024b1a5cd93dd17528a93b4c2a46399d89cd6a0",
    ),
    (
        "wild-port-0043__v4__neutral",
        161662,
        "d242f998a5d816ecadb63916a92ee3ef4d10efb5fab3af56adbb122f9e76afde",
    ),
    (
        "wild-port-0016__v4__neutral",
        109491,
        "3332c58659f33bc3c1c0c2ffd62de3899520d1eca087012d3299bc635a8f1a73",
    ),
    (
        "wild-port-0021__v4__neutral",
        395470,
        "c9eb69b2945ef65596f554497cdf1b111726879e9e85d4408768320b9b7e1282",
    ),
    (
        "wild-port-0000__v4__neutral",
        143904,
        "08a4614071906844a23ee77aa931fdda524aa63e112a0c277343e262aa739e23",
    ),
    (
        "wild-port-0001__v4__neutral",
        238547,
        "ad7f6d45646512cfaefde177e42a7e4e45e182358ceeb7a80b70b22e29ecae5a",
    ),
    (
        "wild-port-0002__v4__neutral",
        230773,
        "64e6f7b0f82bf4ff0ab5ca8bc544ea6da848838b86bf3156e3b83a3d23b34516",
    ),
    (
        "wild-port-0007__v4__neutral",
        682627,
        "46a0441d4a1cd85dec10050cff9dbd4c4999878ff7e68d6d0e95a4cc6bbea2c2",
    ),
];

const MOODS: [(Mood, &str); 7] = [
    (Mood::Neutral, "neutral"),
    (Mood::Working, "working"),
    (Mood::Happy, "happy"),
    (Mood::Waiting, "waiting"),
    (Mood::Blocked, "blocked"),
    (Mood::Sad, "sad"),
    (Mood::Sleepy, "sleepy"),
];

fn vectors_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn type_root() -> PathBuf {
    vectors_root().join("wild-plus")
}

fn update_golden_enabled() -> bool {
    std::env::var_os("UPDATE_GOLDEN").is_some()
}

/// One corpus row: a wild genome, the moods its trees are kept in and the
/// version they are drawn at.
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

    /// The tree this row's version draws for `genome` in `mood`, at full
    /// detail.
    fn render(&self, genome: &[u8; avatar_svg::wild::GENOME_LEN], mood: Mood) -> RenderTree {
        match self.version {
            1 => render_tree(genome, mood, None),
            2 => render_tree_v2(genome, mood, None),
            3 => render_tree_v3(genome, mood, None),
            4 => render_tree_v4(genome, mood, None),
            version => panic!("creature.wild-plus has no version {version}"),
        }
    }
}

fn corpus() -> Vec<Row> {
    CORPUS
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [project_id, moods, version] = fields[..] else {
                panic!("corpus row is not project_id, moods and version: {line:?}")
            };
            let version = match version {
                "1" => 1,
                "2" => 2,
                "3" => 3,
                "4" => 4,
                other => panic!("creature.wild-plus has versions 1 to 4, not {other:?}"),
            };
            Row {
                project_id: project_id.to_owned(),
                moods: moods.split(',').map(str::to_owned).collect(),
                version,
            }
        })
        .collect()
}

fn mood_of(name: &str) -> Mood {
    MOODS
        .iter()
        .find(|(_, n)| *n == name)
        .unwrap_or_else(|| panic!("unknown mood {name}"))
        .0
}

/// Genomes are read from the wild corpus, not copied.
fn read_genome(project_id: &str) -> [u8; avatar_svg::wild::GENOME_LEN] {
    let path = vectors_root()
        .join("wild")
        .join(format!("{project_id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert_eq!(
        hex.len(),
        2 * avatar_svg::wild::GENOME_LEN,
        "{project_id} genome length"
    );
    let mut genome = [0; avatar_svg::wild::GENOME_LEN];
    for (i, byte) in genome.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("genome hex");
    }
    genome
}

/// One golden tree: its file stem, the corpus row and mood it is drawn
/// from, and the tree drawn now.
struct Golden {
    name: String,
    project_id: String,
    version: u32,
    mood: String,
    tree: RenderTree,
}

/// Every golden tree, in corpus order.
fn golden_trees() -> Vec<Golden> {
    let mut out = Vec::new();
    for row in corpus() {
        let genome = read_genome(&row.project_id);
        for mood in &row.moods {
            out.push(Golden {
                name: row.tree_name(mood),
                project_id: row.project_id.clone(),
                version: row.version,
                mood: mood.clone(),
                tree: row.render(&genome, mood_of(mood)),
            });
        }
    }
    out
}

/// The manifest lists every golden tree. Its top-level `version` is the
/// version the type shipped with, and an entry without a `version` of its
/// own is drawn at it. Entries drawn at a later version carry that version,
/// so the entries listed before it existed keep their bytes.
fn manifest_bytes(trees: &[Golden]) -> Vec<u8> {
    let entries: Vec<Value> = trees
        .iter()
        .map(|golden| {
            let mut entry = json!({
                "name": golden.name,
                "project_id": golden.project_id,
                "mood": golden.mood,
                "json_blake3": blake3::hash(serialize_tree_json(&golden.tree).as_bytes()).to_hex().as_str(),
                "svg_blake3": blake3::hash(&serialize_tree(&golden.tree)).to_hex().as_str(),
            });
            if golden.version != 1 {
                entry["version"] = json!(golden.version);
            }
            entry
        })
        .collect();
    let mut bytes = serde_json::to_vec_pretty(&json!({
        "type": "creature.wild-plus",
        "version": 1,
        "genome_bytes": avatar_svg::wild::GENOME_LEN,
        "genomes_from": "vectors/wild/<project_id>.hex",
        "trees": entries,
    }))
    .expect("manifest JSON");
    bytes.push(b'\n');
    bytes
}

fn entry_names(path: &Path) -> BTreeSet<String> {
    fs::read_dir(path)
        .unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .into_string()
                .expect("UTF-8 name")
        })
        .collect()
}

fn assert_current(path: &Path, expected: &[u8]) {
    let actual = fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    if actual == expected {
        return;
    }
    let offset = expected
        .iter()
        .zip(&actual)
        .position(|(a, b)| a != b)
        .unwrap_or(expected.len().min(actual.len()));
    panic!(
        "golden drift in {}: first differing byte {offset}. A creature must keep drawing, \
         at each version, what it drew when that version shipped; a change to its drawing \
         is a new version (docs/design/012-version-and-type-procedure.md). Regenerate only \
         for an intended change, with UPDATE_GOLDEN=1 cargo test -p \
         cortexkit-avatar-wild-plus tests::mint -- --exact --nocapture --ignored",
        path.display()
    );
}

/// Writes `vectors/wild-plus/`: the manifest and every golden tree as JSON
/// and as SVG, and prints the pins for `TREE_PINS`.
#[test]
#[ignore = "writes the golden corpus; run with UPDATE_GOLDEN=1"]
fn mint() {
    assert!(update_golden_enabled(), "set UPDATE_GOLDEN=1 to mint");
    let root = type_root();
    for dir in ["tree", "tree-svg"] {
        let path = root.join(dir);
        if path.exists() {
            fs::remove_dir_all(&path).expect("clear old trees");
        }
        fs::create_dir_all(&path).expect("create tree directory");
    }
    let trees = golden_trees();
    println!("const TREE_PINS: &[(&str, usize, &str)] = &[");
    for Golden { name, tree, .. } in &trees {
        let json = serialize_tree_json(tree);
        fs::write(
            root.join("tree").join(format!("{name}.json")),
            json.as_bytes(),
        )
        .expect("write tree");
        fs::write(
            root.join("tree-svg").join(format!("{name}.svg")),
            serialize_tree(tree),
        )
        .expect("write SVG");
        println!(
            "    ({name:?}, {}, {:?}),",
            json.len(),
            blake3::hash(json.as_bytes()).to_hex().as_str()
        );
    }
    println!("];");
    fs::write(root.join("manifest.json"), manifest_bytes(&trees)).expect("write manifest");
}

#[test]
fn golden_directory_holds_exactly_the_corpus_trees() {
    if update_golden_enabled() {
        return;
    }
    let root = type_root();
    let trees = golden_trees();
    assert_eq!(
        trees.len(),
        72,
        "at version 1, twelve genomes in neutral plus six more moods of one; at version 2, \
         the twelve genomes and the genome derived from each, in neutral; at version 3, the \
         twelve genomes in Blocked; at version 4, what version 1 draws"
    );
    let expected_root: BTreeSet<String> = ["corpus.tsv", "manifest.json", "tree", "tree-svg"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        entry_names(&root),
        expected_root,
        "vectors/wild-plus holds other entries"
    );
    for (dir, ext) in [("tree", "json"), ("tree-svg", "svg")] {
        let expected: BTreeSet<String> = trees
            .iter()
            .map(|golden| format!("{}.{ext}", golden.name))
            .collect();
        assert_eq!(
            entry_names(&root.join(dir)),
            expected,
            "vectors/wild-plus/{dir} entries"
        );
    }
    assert_current(&root.join("manifest.json"), &manifest_bytes(&trees));
    let pinned: Vec<&str> = TREE_PINS.iter().map(|(n, _, _)| *n).collect();
    let names: Vec<&str> = trees.iter().map(|golden| golden.name.as_str()).collect();
    assert_eq!(pinned, names, "pins name every golden tree in corpus order");
    for (Golden { name, tree, .. }, (_, len, hash)) in trees.iter().zip(TREE_PINS) {
        let json = serialize_tree_json(tree);
        assert_current(
            &root.join("tree").join(format!("{name}.json")),
            json.as_bytes(),
        );
        assert_current(
            &root.join("tree-svg").join(format!("{name}.svg")),
            &serialize_tree(tree),
        );
        assert_eq!(
            (json.len(), blake3::hash(json.as_bytes()).to_hex().as_str()),
            (*len, *hash),
            "{name} pin"
        );
    }
}

/// The version 2 rows draw, in neutral, each reference genome followed by
/// its derived genome, read from their committed `.hex` files. The version
/// 1 rows draw the reference genomes only, the version 3 rows draw each of
/// them in Blocked, and the version 4 rows draw the version 1 rows' genomes
/// and moods.
#[test]
fn version_2_rows_draw_each_reference_genome_and_its_derived_genome() {
    let expected: Vec<String> = reference_and_derived_genomes()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let rows = corpus();
    let version_2: Vec<&Row> = rows.iter().filter(|row| row.version == 2).collect();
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
    let version_1: Vec<&str> = rows
        .iter()
        .filter(|row| row.version == 1)
        .map(|row| row.project_id.as_str())
        .collect();
    let references: Vec<&str> = expected.iter().step_by(2).map(String::as_str).collect();
    assert_eq!(version_1, references);
    let version_3: Vec<&Row> = rows.iter().filter(|row| row.version == 3).collect();
    assert_eq!(
        version_3
            .iter()
            .map(|row| row.project_id.as_str())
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
}

/// The primitives that carry a role, masks included, with their labels.
fn roles(tree: &RenderTree) -> Vec<(Role, String)> {
    let mut pending: Vec<&Primitive> = tree.primitives.iter().collect();
    let mut found = Vec::new();
    while let Some(p) = pending.pop() {
        if let Some(role) = p.role {
            found.push((role, p.label.clone()));
        }
        for effect in &p.effects {
            if let Effect::Masked { mask } = effect {
                pending.extend(mask);
            }
        }
    }
    found
}

/// Every corpus row, at its own version and in every mood, tags its ground
/// shadow and nothing else.
#[test]
fn only_the_ground_shadow_carries_the_ground_shadow_role() {
    let shadow = vec![(Role::GroundShadow, "wp-shadow".to_owned())];
    let mut count = 0;
    for row in corpus() {
        let genome = read_genome(&row.project_id);
        for (mood, name) in MOODS {
            let tree = row.render(&genome, mood);
            assert_eq!(roles(&tree), shadow, "{}", row.tree_name(name));
            // The shadow is the soft ellipse under the body, drawn first.
            let first = &tree.primitives[0];
            assert!(matches!(first.shape, avatar_svg::Shape::Ellipse { .. }));
            assert_eq!(first.role, Some(Role::GroundShadow));
            count += 1;
        }
    }
    // 60 rows: 12 at version 1, 24 at version 2, 12 at version 3 and 12 at
    // version 4.
    assert_eq!(count, 60 * 7);
}

#[test]
fn trees_are_drawn_on_the_wild_canvas_and_ignore_the_size() {
    let genome = read_genome("wild-port-0005");
    let tree = render_tree(&genome, Mood::Happy, None);
    assert_eq!(
        (tree.canvas, tree.background, tree.pixel_grid),
        (240, None, None)
    );
    for size in [48, 96, 256] {
        assert_eq!(render_tree(&genome, Mood::Happy, Some(size)), tree);
    }
}

#[test]
fn decode_reports_the_creature_the_tree_draws() {
    let c = decode(&read_genome("wild-port-0005"));
    assert!(PLANS.contains(&c.plan));
    assert!(COATS.contains(&c.coat));
    assert!(SURFACES.contains(&c.surface) && SURFACES.contains(&c.surface_second));
    assert!(EYE_PLANS.contains(&c.eye_plan) && EYE_STYLES.contains(&c.eye_style));
    assert!(MOUTH_PLANS.contains(&c.mouth));
    assert!([0, 2, 3, 4].contains(&c.recipe));
    assert!(c.scheme < SCHEMES.len() && c.nose <= 5);
    let tree = render_tree(&read_genome("wild-port-0005"), Mood::Neutral, None);
    let body = tree
        .primitives
        .iter()
        .find(|p| p.label == "wp-body")
        .expect("a body primitive");
    assert_eq!(body.paint, avatar_svg::Paint::Solid { color: c.body });
}

/// The byte whose bit 0 picks the colours version 2 draws in.
const SCHEME_BIT_BYTE: usize = 16_002;

/// The twelve reference genomes, the version 1 rows of
/// `vectors/wild/corpus.tsv`, each followed by its derived genome
/// `<id>-flip`, which differs from it only in bit 0 of byte 16,002. Each is
/// read from its committed `.hex` file.
fn reference_and_derived_genomes() -> Vec<(String, [u8; avatar_svg::wild::GENOME_LEN])> {
    let path = vectors_root().join("wild").join("corpus.tsv");
    let corpus =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut genomes = Vec::new();
    for line in corpus.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [id, _moods, version] = fields[..] else {
            panic!("corpus row is not project_id, moods and version: {line:?}")
        };
        if version != "1" {
            continue;
        }
        let reference = read_genome(id);
        let derived_id = format!("{id}-flip");
        let derived = read_genome(&derived_id);
        let differing: Vec<usize> = (0..reference.len())
            .filter(|&i| reference[i] != derived[i])
            .collect();
        assert_eq!(differing, [SCHEME_BIT_BYTE], "{derived_id}");
        assert_eq!(reference[SCHEME_BIT_BYTE] ^ derived[SCHEME_BIT_BYTE], 1);
        genomes.push((id.to_owned(), reference));
        genomes.push((derived_id, derived));
    }
    assert_eq!(
        genomes.len(),
        24,
        "twelve reference and twelve derived genomes"
    );
    genomes
}

/// The twelve reference genomes alone, without their derived genomes.
pub(crate) fn reference_genomes() -> Vec<(String, [u8; avatar_svg::wild::GENOME_LEN])> {
    reference_and_derived_genomes()
        .into_iter()
        .step_by(2)
        .collect()
}

/// Runs `check` on each reference and derived genome, each on a thread of
/// its own, and panics if any check panicked.
fn each_genome(check: impl Fn(&str, &[u8; avatar_svg::wild::GENOME_LEN]) + Sync) {
    let genomes = reference_and_derived_genomes();
    let check = &check;
    std::thread::scope(|scope| {
        for (id, genome) in &genomes {
            scope.spawn(move || check(id, genome));
        }
    });
}

/// A genome whose bit 0 of byte 16,002 is 0 draws the version 1 tree at
/// version 2, in every mood but Waiting, whose mouth version 2 changed
/// ([`version_2_waits_with_the_resting_mouth`]). One whose bit is 1 draws
/// another tree, so version 2 reaches its colour choice.
#[test]
fn version_2_is_version_1_when_bit_0_of_byte_16002_is_0() {
    each_genome(|id, genome| {
        let today = genome[SCHEME_BIT_BYTE] & 1 == 0;
        for (mood, name) in MOODS {
            if mood == Mood::Waiting && today {
                continue;
            }
            let v1 = serialize_tree_json(&render_tree(genome, mood, None));
            let v2 = serialize_tree_json(&render_tree_v2(genome, mood, None));
            assert_eq!(
                v1 == v2,
                today,
                "{id} {name}: byte 16,002 is {}",
                genome[SCHEME_BIT_BYTE]
            );
        }
        // Like version 1, version 2 draws the same tree at every size.
        let full = render_tree_v2(genome, Mood::Happy, None);
        for size in [16, 48, 256, 1_080] {
            assert_eq!(
                render_tree_v2(genome, Mood::Happy, Some(size)),
                full,
                "{id}"
            );
        }
    });
}

/// Only bit 0 of byte 16,002 changes what version 2 draws among bytes
/// 16,000 to 16,002, and none of the three changes version 1.
#[test]
fn version_2_reads_only_bit_0_of_bytes_16000_to_16002() {
    each_genome(|id, genome| {
        let mut changed = *genome;
        changed[16_000] ^= 0xff;
        changed[16_001] ^= 0xff;
        changed[SCHEME_BIT_BYTE] ^= 0xfe;
        let mut flipped = changed;
        flipped[SCHEME_BIT_BYTE] ^= 1;
        for (mood, name) in MOODS {
            assert_eq!(
                serialize_tree_json(&render_tree_v2(&changed, mood, None)),
                serialize_tree_json(&render_tree_v2(genome, mood, None)),
                "{id} {name}: version 2"
            );
            let v1 = serialize_tree_json(&render_tree(genome, mood, None));
            for other in [&changed, &flipped] {
                assert_eq!(
                    serialize_tree_json(&render_tree(other, mood, None)),
                    v1,
                    "{id} {name}: version 1"
                );
            }
        }
    });
}

/// Whether a primitive is part of the mouth: its line, its inside, its
/// teeth, fangs and tusks, its tongue, the philtrum line, which only some
/// mouths have above them, and a beak with the nostrils on it, which open
/// with the mouth.
fn is_mouth(primitive: &Primitive) -> bool {
    [
        "wp-mouth",
        "wp-teeth",
        "wp-tooth",
        "wp-fang",
        "wp-tusk",
        "wp-tongue",
        "wp-philtrum",
        "wp-beak",
        "wp-nostril",
    ]
    .iter()
    .any(|prefix| primitive.label.starts_with(prefix))
}

/// The mouth's primitives in `tree`, without the transform the mood's
/// posture gives each of them.
fn mouth_of(tree: &RenderTree) -> Vec<Primitive> {
    tree.primitives
        .iter()
        .filter(|primitive| is_mouth(primitive))
        .map(|primitive| Primitive {
            transform: None,
            ..primitive.clone()
        })
        .collect()
}

/// Version 2's Waiting draws the mouth the creature draws in the neutral
/// mood, where version 1's opens it in a small oval o. Everything else is
/// version 1's Waiting, so in today's colours only the mouth differs.
#[test]
fn version_2_waits_with_the_resting_mouth() {
    each_genome(|id, genome| {
        let waiting = render_tree_v2(genome, Mood::Waiting, None);
        let neutral = render_tree_v2(genome, Mood::Neutral, None);
        assert!(!mouth_of(&neutral).is_empty(), "{id}: no mouth");
        assert_eq!(mouth_of(&waiting), mouth_of(&neutral), "{id}");
        if genome[SCHEME_BIT_BYTE] & 1 == 0 {
            let rest = |tree: RenderTree| -> Vec<Primitive> {
                tree.primitives
                    .into_iter()
                    .filter(|primitive| !is_mouth(primitive))
                    .collect()
            };
            assert_eq!(
                rest(waiting),
                rest(render_tree(genome, Mood::Waiting, None)),
                "{id}"
            );
        }
    });
}

/// The unversioned `decode` describes the version 1 creature, so a genome
/// and its derived genome decode alike, and `scheme` is still an index into
/// Wild++'s own [`SCHEMES`].
#[test]
fn decode_is_the_same_for_a_genome_and_its_derived_genome() {
    let genomes = reference_and_derived_genomes();
    for pair in genomes.chunks(2) {
        let [(id, reference), (_, derived)] = pair else {
            panic!("genomes come in pairs")
        };
        let creature = decode(reference);
        assert_eq!(decode(derived), creature, "{id}");
        assert!(creature.scheme < SCHEMES.len(), "{id}");
    }
}
