//! The committed golden corpus in `vectors/sprouts/`.
//!
//! The corpus is the 72 trees `vectors/sprouts/corpus.tsv` names: each genome
//! is read from the committed `vectors/wild/<id>.hex` and drawn at its row's
//! version in the listed moods. Version 1 draws twelve genomes in neutral and
//! one of them in six more moods; version 2 draws, in neutral, each of those
//! twelve genomes followed by its derived genome `<id>-flip`; version 3
//! draws the twelve genomes in Blocked, the one mood it draws differently;
//! version 4, which draws every mood differently, draws the genomes and
//! moods version 1 draws. Version 1 trees are named `<id>__<mood>`, and
//! later versions add the version, as in `<id>__v2__<mood>`.
//! `manifest.json`, `tree/<name>.json` and `tree-svg/<name>.svg` are written
//! by the ignored `mint` test:
//!
//! ```sh
//! UPDATE_GOLDEN=1 cargo test -p cortexkit-avatar-sprouts --test golden mint -- --ignored --nocapture
//! ```
//!
//! It prints the `TREE_PINS` table below. With `UPDATE_GOLDEN` unset, the
//! other tests check that the generator still draws exactly the committed
//! files, that the directory holds nothing else, and that only the ground
//! shadow carries the ground-shadow role.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use avatar_sprouts::{
    render_tree, render_tree_v2, render_tree_v3, render_tree_v4, GENOME_LEN, TYPE,
};
use avatar_svg::{serialize_tree, serialize_tree_json, Effect, Mood, Primitive, Role};

const CORPUS: &str = include_str!("../../../vectors/sprouts/corpus.tsv");

/// Each golden tree's file name, its length in bytes and its BLAKE3 hash,
/// as the mint printed them.
const TREE_PINS: &[(&str, usize, &str)] = &[
    (
        "wild-port-0005__neutral.json",
        86429,
        "e168d036ecd9e8def4066e3df4ba6e468646bf14036737d34b3677a4baa07d78",
    ),
    (
        "wild-port-0005__working.json",
        100401,
        "d174f3b650c5fb465128e2126dd7269a2700de0e61ad30250498a7c7bc2186bc",
    ),
    (
        "wild-port-0005__happy.json",
        80026,
        "e61368c9ed9ed57589d4122c9ce37cd61da4179150a3a080b5909da50d114990",
    ),
    (
        "wild-port-0005__waiting.json",
        83731,
        "739e547ea0d3ac9ab0af5c6e639de10a175910e9fe1213573606fb1bbca04794",
    ),
    (
        "wild-port-0005__blocked.json",
        86004,
        "7b7bd6c94416f9e5724d1591a76bfad8d9453c9073041d2b70c0b497c2efd4ca",
    ),
    (
        "wild-port-0005__sad.json",
        94302,
        "d5095662863c4f6a4de3f50f6b9eebfd5df21eb422fb5b75b87746f20f9bfea1",
    ),
    (
        "wild-port-0005__sleepy.json",
        82621,
        "ac8409df4c602f40c4f689a982f260c783003f60eb3a17f86bd71475623417dc",
    ),
    (
        "wild-port-0031__neutral.json",
        136376,
        "5dca290b7e7d635693c7ea59230b5023becfdf76cac4b1f0cecceb00c30bcbc5",
    ),
    (
        "wild-port-0009__neutral.json",
        76346,
        "fe600de8594c7818d49dbe623b20394943add18fb4a294d0cbd200d16a9293b8",
    ),
    (
        "wild-port-0022__neutral.json",
        172827,
        "11dfcd3259a0e86cfd915bc304931301e1164c172adc9832e2c58e8f806ed2f2",
    ),
    (
        "wild-port-0077__neutral.json",
        79977,
        "2b56a267ce5a82ed7430c470566f46a57ed58d444ef02e6d8912638230d20d88",
    ),
    (
        "wild-port-0043__neutral.json",
        40443,
        "613ddfa762082101d925b9a5505eabc3b8c4c45b62a2743d4c52ffdde374abdd",
    ),
    (
        "wild-port-0016__neutral.json",
        91222,
        "e79f992f146d35878e83975b9754d333dbb4dbb70eafb6ead3c3f93ae9ebd0b7",
    ),
    (
        "wild-port-0021__neutral.json",
        31414,
        "61ba8f311654c42aae37dc1fc9b3cead63adb247009a0b70b245306609b682bf",
    ),
    (
        "wild-port-0000__neutral.json",
        91709,
        "6bb83849f4425daa68db22143ea2a0a0d98cfea20d10c90ca5a6627604e4aea3",
    ),
    (
        "wild-port-0001__neutral.json",
        99115,
        "4366de96e889f78d990bcc486171268523d04ed044c9d57797028c67663ebadb",
    ),
    (
        "wild-port-0002__neutral.json",
        80861,
        "d9c7e4732b2a7c034ceb9d9ccf74689ba9da4b4576a6574b0197b7bec3894537",
    ),
    (
        "wild-port-0007__neutral.json",
        168089,
        "7fa49a88b0d95ef7ce5a1c97d14d5b140083cdf6eb15525d031a1897452756d7",
    ),
    (
        "wild-port-0005__v2__neutral.json",
        86429,
        "e168d036ecd9e8def4066e3df4ba6e468646bf14036737d34b3677a4baa07d78",
    ),
    (
        "wild-port-0005-flip__v2__neutral.json",
        86412,
        "c03a61d6a1583b429c406f63e10678685a0dcb7cf6efbd5b5f33717a8b9bea27",
    ),
    (
        "wild-port-0031__v2__neutral.json",
        136362,
        "d8ec058ce63b99377dbaf982bd0e275b6654c03520a6c8721055fae4dc80f1cc",
    ),
    (
        "wild-port-0031-flip__v2__neutral.json",
        136376,
        "5dca290b7e7d635693c7ea59230b5023becfdf76cac4b1f0cecceb00c30bcbc5",
    ),
    (
        "wild-port-0009__v2__neutral.json",
        76346,
        "fe600de8594c7818d49dbe623b20394943add18fb4a294d0cbd200d16a9293b8",
    ),
    (
        "wild-port-0009-flip__v2__neutral.json",
        76340,
        "0853a5e424e2df75a6fb6cab35e68f3fb44d748db91ea89ddde179a371aaf465",
    ),
    (
        "wild-port-0022__v2__neutral.json",
        172827,
        "11dfcd3259a0e86cfd915bc304931301e1164c172adc9832e2c58e8f806ed2f2",
    ),
    (
        "wild-port-0022-flip__v2__neutral.json",
        172756,
        "d9843b0d10841639ae35b91b9be2932d50297019543b49faa0534177d8d179f9",
    ),
    (
        "wild-port-0077__v2__neutral.json",
        79977,
        "2b56a267ce5a82ed7430c470566f46a57ed58d444ef02e6d8912638230d20d88",
    ),
    (
        "wild-port-0077-flip__v2__neutral.json",
        79151,
        "4c21a54f8f9755f2fbb41c6e8cdb83c8d8711ec8a422131af2869f6192d50074",
    ),
    (
        "wild-port-0043__v2__neutral.json",
        40443,
        "613ddfa762082101d925b9a5505eabc3b8c4c45b62a2743d4c52ffdde374abdd",
    ),
    (
        "wild-port-0043-flip__v2__neutral.json",
        40448,
        "c3eb0b75a299f7e8fc2c3c94f66e8adb2fac4efca5f0f3f88b7a62e1850aed43",
    ),
    (
        "wild-port-0016__v2__neutral.json",
        91199,
        "4dff38fe847cd07468cf90051d0c08a2a49263c02582b6aed4311bd37cb3dfa1",
    ),
    (
        "wild-port-0016-flip__v2__neutral.json",
        91222,
        "e79f992f146d35878e83975b9754d333dbb4dbb70eafb6ead3c3f93ae9ebd0b7",
    ),
    (
        "wild-port-0021__v2__neutral.json",
        31416,
        "1bfb143ed888848b41a93fdce6ff103a749545245266e5d32938dcc9596dd360",
    ),
    (
        "wild-port-0021-flip__v2__neutral.json",
        31414,
        "61ba8f311654c42aae37dc1fc9b3cead63adb247009a0b70b245306609b682bf",
    ),
    (
        "wild-port-0000__v2__neutral.json",
        91709,
        "6bb83849f4425daa68db22143ea2a0a0d98cfea20d10c90ca5a6627604e4aea3",
    ),
    (
        "wild-port-0000-flip__v2__neutral.json",
        92481,
        "5dc8115d315505e134078bfbc5278d9f2a9ba25ce492da13d2f5b65cab63dd2f",
    ),
    (
        "wild-port-0001__v2__neutral.json",
        99099,
        "3ad348d8dbebe23c62b234cc8f3f4454726c7e1e3a1304a75767f5ecb1a47ed4",
    ),
    (
        "wild-port-0001-flip__v2__neutral.json",
        99115,
        "4366de96e889f78d990bcc486171268523d04ed044c9d57797028c67663ebadb",
    ),
    (
        "wild-port-0002__v2__neutral.json",
        80821,
        "ac91707934823fd80ad73dd9f2321e711344c51533c2198f8e511b45bf8286bc",
    ),
    (
        "wild-port-0002-flip__v2__neutral.json",
        80861,
        "d9c7e4732b2a7c034ceb9d9ccf74689ba9da4b4576a6574b0197b7bec3894537",
    ),
    (
        "wild-port-0007__v2__neutral.json",
        168089,
        "7fa49a88b0d95ef7ce5a1c97d14d5b140083cdf6eb15525d031a1897452756d7",
    ),
    (
        "wild-port-0007-flip__v2__neutral.json",
        168033,
        "c026cedea196d5a4ac980f12231fe8b075e682893bfc7215cdd5b42d2a48567a",
    ),
    (
        "wild-port-0005__v3__blocked.json",
        92899,
        "05731a0aa09ac2e7156a2c9b4e767170a2d806a7624521c2fd709e3197923cda",
    ),
    (
        "wild-port-0031__v3__blocked.json",
        141348,
        "8ab9d855a60ec5e63abc01025cc43ca85f80715a94bffa2c3b310fe2a9a6ef56",
    ),
    (
        "wild-port-0009__v3__blocked.json",
        79929,
        "a1d0dc58723c6abb653f520c6facfbd3ca9745624a81bdf891dda915e08724f1",
    ),
    (
        "wild-port-0022__v3__blocked.json",
        182688,
        "dc27bfdafa0261829d6a92e206c249ca878d67be9589a5d779b8c44f27be32ca",
    ),
    (
        "wild-port-0077__v3__blocked.json",
        86104,
        "65c2d510e8c2f57ba615ba0af0e32b061ce3b2ef339ebc36fbd23acf8ee6a6e4",
    ),
    (
        "wild-port-0043__v3__blocked.json",
        46431,
        "17b77a19fa8fd3e524f4f700488c0474386709ee73ec114809b2b2895372ca3c",
    ),
    (
        "wild-port-0016__v3__blocked.json",
        98059,
        "411d5223b85e148cc4eb85475007434ba14ae189a39d46b7725b66597d0800ff",
    ),
    (
        "wild-port-0021__v3__blocked.json",
        34461,
        "6b6fec0ac8b0021711b7c2905d5d582c3ca990e59c55d5db9ae812de2ec90b5e",
    ),
    (
        "wild-port-0000__v3__blocked.json",
        108180,
        "0733dcebff5dba4379ec9b2f2834d67cd4b5d2f80ed0ed34740536e199c4f1b1",
    ),
    (
        "wild-port-0001__v3__blocked.json",
        105463,
        "3d4b03b8dab6ad9a91b7be5b5715880f643474075c7f23b3be0c3f110c147816",
    ),
    (
        "wild-port-0002__v3__blocked.json",
        86251,
        "39780b3354ac8cbc0f495a2931b2e1cbe066b019d63b6e85baf33e03c8f20bc3",
    ),
    (
        "wild-port-0007__v3__blocked.json",
        178422,
        "33bda7bafc1c45d531157624945c719a083c31c41085ba0ff9442056fec25497",
    ),
    (
        "wild-port-0005__v4__neutral.json",
        117773,
        "d2329871b723660e350d1f8a862f1482f54f78c1ee218c89a63a4a40cef6e633",
    ),
    (
        "wild-port-0005__v4__working.json",
        131759,
        "d8919260e9975e01dd83b6102cc45549a4d64dfefa615cff6aa0b8163a97a3fd",
    ),
    (
        "wild-port-0005__v4__happy.json",
        123778,
        "06ba4dd5a6a44c43b1d1e8fa55436bbe492f62960fc32ea380ef65731ba25a22",
    ),
    (
        "wild-port-0005__v4__waiting.json",
        112100,
        "1fd5f642fa48ce4b8a322392887b030b1f242d5b1990e0f307774781277ed177",
    ),
    (
        "wild-port-0005__v4__blocked.json",
        124257,
        "3de793be88f0bf21fdd6b68830ea953c5044f1a078404e91dad2481e9189bd34",
    ),
    (
        "wild-port-0005__v4__sad.json",
        125827,
        "ee189f02697a27ba746ce84bbf78581a67c1f6e58d317fe520bfd1f57d49c90a",
    ),
    (
        "wild-port-0005__v4__sleepy.json",
        114009,
        "af1c9bbcc9ada64a50345ac94633b14108f18bbe02f4b55f79e77695dea9b4c0",
    ),
    (
        "wild-port-0031__v4__neutral.json",
        219517,
        "0b335053f394047d17a5744e8723d0af151fb166cb8d00f040106199883c15d8",
    ),
    (
        "wild-port-0009__v4__neutral.json",
        111356,
        "64345c1a937d5e1fd36f4c955e6f0a253ce2471036741b2dbc0131b9869c16b4",
    ),
    (
        "wild-port-0022__v4__neutral.json",
        242687,
        "1beef424d297069bf3b186c826a17ea5b39b32cae4b60fc5817a1ddc46fd2c35",
    ),
    (
        "wild-port-0077__v4__neutral.json",
        109052,
        "bce7122753fc3b0fdffa31195f6c02001047855a8dbae66350f1b12bb22c840d",
    ),
    (
        "wild-port-0043__v4__neutral.json",
        59784,
        "6c972ede4ea28d644db23a6ac10fde93308ae6c063bfdcedbe63e25fe5f7e5a9",
    ),
    (
        "wild-port-0016__v4__neutral.json",
        120414,
        "c6c7cb2268ad6743547415fc6faac7fa00c99c9fe6b7702c4602d04a51706988",
    ),
    (
        "wild-port-0021__v4__neutral.json",
        46803,
        "73d3fe6f576836584ba3727e8581c75620c41287c02c7d852bdaf973ae8da374",
    ),
    (
        "wild-port-0000__v4__neutral.json",
        143590,
        "af98feb01b3bda3c08b68a601cd997ab6b801f4d19cd22d2ed282d3501229fcc",
    ),
    (
        "wild-port-0001__v4__neutral.json",
        120485,
        "5b283c5ed6eb4585eb7bc409924d3a5a11fb7e0b69b354d5ce55ad190b94e6ba",
    ),
    (
        "wild-port-0002__v4__neutral.json",
        121025,
        "a195eb31db802c55bb7af7199f8d751986bb1af0e62b3122b2cddfa7d572515b",
    ),
    (
        "wild-port-0007__v4__neutral.json",
        255442,
        "c38aa3729e212661c624c56e096f0a0a527ccbc7cd44ea709a0664875e9c8865",
    ),
];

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
    fn render(&self, genome: &[u8; GENOME_LEN], mood: Mood) -> avatar_svg::RenderTree {
        match self.version {
            1 => render_tree(genome, mood),
            2 => render_tree_v2(genome, mood),
            3 => render_tree_v3(genome, mood),
            4 => render_tree_v4(genome, mood),
            version => panic!("creature.sprouts has no version {version}"),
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
                version: version.parse().expect("corpus version is a number"),
            }
        })
        .collect()
}

fn vectors_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors")
}

fn stem_root() -> PathBuf {
    vectors_root().join("sprouts")
}

fn genome(project_id: &str) -> Box<[u8; GENOME_LEN]> {
    let path = vectors_root()
        .join("wild")
        .join(format!("{project_id}.hex"));
    let hex = fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    assert_eq!(hex.len(), GENOME_LEN * 2, "{project_id} genome hex length");
    let mut bytes = Box::new([0_u8; GENOME_LEN]);
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
            .unwrap_or_else(|_| panic!("{project_id} genome is not lowercase hex"));
    }
    bytes
}

fn mood(name: &str) -> Mood {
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

/// Every golden tree: its name without extension and the tree.
fn trees() -> Vec<(String, avatar_svg::RenderTree)> {
    let mut out = Vec::new();
    for row in rows() {
        let bytes = genome(&row.project_id);
        for name in &row.moods {
            out.push((row.tree_name(name), row.render(&bytes, mood(name))));
        }
    }
    out
}

fn manifest_bytes(producer_sha: &str) -> Vec<u8> {
    let vectors: Vec<String> = rows()
        .iter()
        .map(|row| {
            let moods: Vec<String> = row.moods.iter().map(|m| format!("\"{m}\"")).collect();
            format!(
                "{{\"project_id\":\"{}\",\"version\":{},\"moods\":[{}]}}",
                row.project_id,
                row.version,
                moods.join(",")
            )
        })
        .collect();
    format!(
        "{{\"genome_bytes\":{GENOME_LEN},\"type\":\"{TYPE}\",\"producer_sha\":\"{producer_sha}\",\"vectors\":[{}]}}",
        vectors.join(",")
    )
    .into_bytes()
}

fn assert_git_sha(sha: &str) {
    assert!(
        sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()),
        "producer_sha must be a 40-character git SHA, not {sha:?}"
    );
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

fn assert_same(path: &Path, expected: &[u8]) {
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
        "{} differs from what the generator draws, first at byte {offset}. Changing what a \
         shipped version draws is a new version of the type (docs/design/012-version-and-type-procedure.md); \
         an intended change to an unshipped version is minted again with UPDATE_GOLDEN=1",
        path.display()
    );
}

#[test]
fn corpus_matches_committed_files() {
    if update_golden() {
        return;
    }
    let root = stem_root();
    let manifest = fs::read_to_string(root.join("manifest.json")).expect("read manifest.json");
    let sha = manifest
        .split("\"producer_sha\":\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("manifest names its producer");
    assert_git_sha(sha);
    assert_same(&root.join("manifest.json"), &manifest_bytes(sha));

    let trees = trees();
    assert_eq!(
        trees.len(),
        72,
        "at version 1, twelve genomes in neutral plus six more moods of one; at version 2, \
         the twelve genomes and the genome derived from each, in neutral; at version 3, the \
         twelve genomes in Blocked; at version 4, what version 1 draws"
    );
    let names: BTreeSet<String> = trees.iter().map(|(name, _)| name.clone()).collect();
    let pinned: BTreeSet<String> = TREE_PINS
        .iter()
        .map(|(name, _, _)| name.trim_end_matches(".json").to_owned())
        .collect();
    assert_eq!(pinned, names, "the pins name exactly the corpus trees");
    for (name, tree) in &trees {
        let json = serialize_tree_json(tree);
        let &(_, size, hash) = TREE_PINS
            .iter()
            .find(|(pin, _, _)| *pin == format!("{name}.json"))
            .expect("every tree is pinned");
        assert_eq!(json.len(), size, "{name}: pinned size");
        assert_eq!(
            blake3::hash(json.as_bytes()).to_hex().as_str(),
            hash,
            "{name}: pinned hash"
        );
        assert_same(
            &root.join("tree").join(format!("{name}.json")),
            json.as_bytes(),
        );
        assert_same(
            &root.join("tree-svg").join(format!("{name}.svg")),
            &serialize_tree(tree),
        );
    }

    // The directory holds exactly the corpus and nothing else.
    let expected_root: BTreeSet<String> = ["corpus.tsv", "manifest.json", "tree", "tree-svg"]
        .map(str::to_owned)
        .into();
    assert_eq!(entry_names(&root), expected_root, "vectors/sprouts entries");
    let json_names: BTreeSet<String> = names.iter().map(|n| format!("{n}.json")).collect();
    assert_eq!(
        entry_names(&root.join("tree")),
        json_names,
        "vectors/sprouts/tree entries"
    );
    let svg_names: BTreeSet<String> = names.iter().map(|n| format!("{n}.svg")).collect();
    assert_eq!(
        entry_names(&root.join("tree-svg")),
        svg_names,
        "vectors/sprouts/tree-svg entries"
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
    let path = vectors_root().join("wild").join("corpus.tsv");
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

#[test]
fn only_the_ground_shadow_carries_its_role() {
    fn roles(primitives: &[Primitive], out: &mut Vec<(Role, String)>) {
        for primitive in primitives {
            if let Some(role) = primitive.role {
                out.push((role, primitive.label.clone()));
            }
            for effect in &primitive.effects {
                if let Effect::Masked { mask } = effect {
                    roles(mask, out);
                }
            }
        }
    }
    // The reference draws one ground shadow in every tree, and this is it.
    for (name, tree) in trees() {
        let mut found = Vec::new();
        roles(&tree.primitives, &mut found);
        assert_eq!(
            found,
            [(Role::GroundShadow, "sp-shadow".to_owned())],
            "{name}: exactly the shadow carries the ground-shadow role"
        );
        let shadows = tree
            .primitives
            .iter()
            .filter(|p| p.label == "sp-shadow")
            .count();
        assert_eq!(shadows, 1, "{name}: one shadow primitive");
        assert_eq!(
            tree.primitives[0].role,
            Some(Role::GroundShadow),
            "{name}: the shadow is drawn first, under everything"
        );
    }
}

/// Writes the golden corpus and prints the pins. Run with `UPDATE_GOLDEN=1`;
/// `PRODUCER_SHA` names the commit the trees were drawn from, or the current
/// `HEAD` is used.
#[test]
#[ignore = "rewrites vectors/sprouts; run with UPDATE_GOLDEN=1 to mint"]
fn mint() {
    assert!(
        update_golden(),
        "minting rewrites vectors/sprouts: set UPDATE_GOLDEN=1"
    );
    let root = stem_root();
    let sha = std::env::var("PRODUCER_SHA").unwrap_or_else(|_| {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&root)
            .output()
            .expect("run git rev-parse HEAD");
        String::from_utf8(output.stdout)
            .expect("git prints UTF-8")
            .trim()
            .to_owned()
    });
    assert_git_sha(&sha);
    for directory in ["tree", "tree-svg"] {
        let path = root.join(directory);
        if path.exists() {
            fs::remove_dir_all(&path).expect("clear an old corpus directory");
        }
        fs::create_dir_all(&path).expect("create a corpus directory");
    }
    fs::write(root.join("manifest.json"), manifest_bytes(&sha)).expect("write manifest.json");
    println!("const TREE_PINS: &[(&str, usize, &str)] = &[");
    for (name, tree) in trees() {
        let json = serialize_tree_json(&tree);
        fs::write(root.join("tree").join(format!("{name}.json")), &json).expect("write tree");
        fs::write(
            root.join("tree-svg").join(format!("{name}.svg")),
            serialize_tree(&tree),
        )
        .expect("write tree SVG");
        println!(
            "    ({:?}, {}, {:?}),",
            format!("{name}.json"),
            json.len(),
            blake3::hash(json.as_bytes()).to_hex().as_str()
        );
    }
    println!("];");
}
