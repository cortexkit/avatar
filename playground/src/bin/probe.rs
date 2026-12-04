//! Symmetry probe: measures body-outline and extremity-pair asymmetry per
//! seed, in ring/cell units. Evidence tool for the grid-8 symmetry review.
use ava_playground::wild::asymmetry;
use avatar_svg::wild::{decode_genome, outline_for, probe_genome, shape as wild};

/// What `--help` prints. This tool takes no other arguments.
const USAGE: &str = "\
usage: probe [-h | --help]

Measures how far the body outline and the extremity pairs are from mirror
symmetry for probe seeds 3000 to 3005 and prints one line per seed. It takes no
options; -h or --help prints this help and exits.
";

fn main() {
    // Help wins wherever it appears; any other argument is refused by name,
    // since this tool takes none.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{USAGE}");
        return;
    }
    if let Some(arg) = args.first() {
        eprint!("probe: unknown argument {arg:?}\n\n{USAGE}");
        std::process::exit(2);
    }
    for seed in 3000u64..3006 {
        let c = decode_genome(&probe_genome(seed));
        let wb = &c.wb;
        let exts = &c.exts;
        let outline = outline_for(&c, 120.0, 120.0);
        let body_asym = asymmetry(&outline, 120.0);
        let mean_r = wb.spokes.iter().map(|s| s.r).sum::<f64>() / wb.spokes.len() as f64;
        let mut ext_asym = 0.0_f64;
        for e in exts {
            let right = wild::extremity_outline(e, mean_r, mean_r, false);
            let left = wild::extremity_outline(e, mean_r, mean_r, true);
            let mirrored: Vec<(f64, f64)> = right.iter().map(|p| (-p.0, p.1)).collect();
            let mut worst = 0.0_f64;
            for &(x, y) in &mirrored {
                let mut best = f64::MAX;
                for &(ox, oy) in &left {
                    let d = ((ox - x).powi(2) + (oy - y).powi(2)).sqrt();
                    if d < best {
                        best = d;
                    }
                }
                worst = worst.max(best);
            }
            ext_asym = ext_asym.max(worst);
        }
        println!(
            "seed {seed}: body_asym={body_asym:.3}cell ext_asym={ext_asym:.4}ring n_ext={}",
            exts.len()
        );
    }
}
