//! Throwaway visual smoke check: one seat rendered at every mood.
use avatar_genome::{decode, derive_genome, SeatIdentity};
use avatar_phenotype::Q32;
use avatar_svg::{render_svg, Mood, RenderParams};

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: render_moods [-h | --help]

Derives the genome of one sample seat, draws it as a classic avatar in each of
the seven moods and writes the SVGs into /tmp/ava-samples/ for a quick look. It
takes no options; -h or --help prints this help and exits.
";

fn main() {
    // Help wins wherever it appears; any other argument is refused by name,
    // since this example takes none.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return;
    }
    if let Some(arg) = args.first() {
        eprint!("render_moods: unknown argument {arg:?}\n\n{USAGE}");
        std::process::exit(2);
    }
    let genome = derive_genome(&SeatIdentity::Registered {
        project_id: "pj-sample-cedar".to_owned(),
    });
    let phenotype = decode(&genome);
    for (name, mood) in [
        ("neutral", Mood::Neutral),
        ("working", Mood::Working),
        ("happy", Mood::Happy),
        ("waiting", Mood::Waiting),
        ("blocked", Mood::Blocked),
        ("sad", Mood::Sad),
        ("sleepy", Mood::Sleepy),
    ] {
        let svg = render_svg(
            &phenotype,
            &RenderParams {
                mood,
                growth: Q32::ONE,
                canvas: 10_000,
            },
        )
        .expect("render");
        std::fs::write(format!("/tmp/ava-samples/mood-{name}.svg"), svg).expect("write");
    }
    println!("ok");
}
