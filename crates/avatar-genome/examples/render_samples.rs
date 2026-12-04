//! Throwaway visual smoke check: derive genomes for fleet seat names,
//! decode, render complete avatars, and write SVGs for eyeballing.
use avatar_genome::{decode, derive_genome, SeatIdentity};
use avatar_phenotype::Q32;
use avatar_svg::{render_svg, Mood, RenderParams};

/// What `--help` prints. This example takes no other arguments.
const USAGE: &str = "\
usage: render_samples [-h | --help]

Derives the genomes of eight sample seats, draws each as a classic avatar in
the neutral mood and writes the SVGs into /tmp/ava-samples/ for a quick look. It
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
        eprint!("render_samples: unknown argument {arg:?}\n\n{USAGE}");
        std::process::exit(2);
    }
    for seat in [
        "amber", "basil", "cedar", "dune", "ember", "fern", "gale", "heath",
    ] {
        let genome = derive_genome(&SeatIdentity::Registered {
            project_id: format!("pj-sample-{seat}"),
        });
        let phenotype = decode(&genome);
        let svg = render_svg(
            &phenotype,
            &RenderParams {
                mood: Mood::Neutral,
                growth: Q32::ONE,
                canvas: 10_000,
            },
        )
        .expect("render");
        std::fs::write(format!("/tmp/ava-samples/{seat}.svg"), svg).expect("write");
        println!(
            "{seat}: points={} pattern={}",
            phenotype.body.point_count, phenotype.pattern.r#class
        );
    }
}
