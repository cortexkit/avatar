//! Mints the committed Voronoi pattern table from the historical TOG source.
//!
//! The TOG renderer ships five pre-baked SVG path strings used as body-pattern
//! masks (`voronoiPatterns.ts`). This crate vendors those strings verbatim as
//! spec data rather than depending on the TS checkout at runtime: the
//! committed bytes, not the local source checkout, are the specification. This
//! program exists only to make that committed data reproducible when the
//! vendored table is intentionally refreshed.

use std::{env, ffi::OsString, fmt::Write as _, fs, path::PathBuf};

fn main() {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let source = match parse_args(&args) {
        Ok(Command::Mint(source)) => source,
        Ok(Command::Help) => {
            print!("{USAGE}");
            return;
        }
        Err(error) => {
            eprint!("mint_voronoi: {error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    let output = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/generated/voronoi.rs");
    let text = fs::read_to_string(&source)
        .unwrap_or_else(|error| panic!("read {}: {error}", source.display()));
    let patterns =
        extract_patterns(&text).unwrap_or_else(|error| panic!("{}: {error}", source.display()));

    fs::create_dir_all(output.parent().expect("voronoi output has a parent"))
        .unwrap_or_else(|error| panic!("create {}: {error}", output.display()));
    fs::write(&output, mint_source(&patterns))
        .unwrap_or_else(|error| panic!("write {}: {error}", output.display()));
    println!(
        "wrote {} ({} patterns) from {}",
        output.display(),
        patterns.len(),
        source.display()
    );
}

/// The source lives in the TOG repository, which is not part of this one, so
/// its location is always given rather than assumed.
const USAGE: &str = "\
usage: mint_voronoi <voronoiPatterns.ts>
       mint_voronoi --help

Reads the voronoiPatterns array from TOG's
packages/playground/src/components/SsbdSvg/voronoiPatterns.ts and rewrites
src/generated/voronoi.rs.

arguments:
  <voronoiPatterns.ts>  the path to TOG's packages/playground/src/components/SsbdSvg/voronoiPatterns.ts
options:
  -h, --help            print this help and exit
";

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Command {
    Help,
    Mint(PathBuf),
}

/// Reads the command line. Help wins wherever it appears, and anything else
/// that starts with `-` is refused by name rather than read as a path.
fn parse_args(args: &[OsString]) -> Result<Command, String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Command::Help);
    }
    if let Some(option) = args
        .iter()
        .find(|arg| arg.to_string_lossy().starts_with('-'))
    {
        return Err(format!("unknown option {:?}", option.to_string_lossy()));
    }
    match args {
        [source] => Ok(Command::Mint(PathBuf::from(source))),
        [] => Err("missing the path to voronoiPatterns.ts".to_owned()),
        [_, extra, ..] => Err(format!(
            "unexpected argument {:?}",
            extra.to_string_lossy()
        )),
    }
}

/// Extracts every single-quoted path string from the `voronoiPatterns` array.
///
/// The vendored strings are raw SVG path data; they embed into Rust string
/// literals unescaped, so anything outside the path-data alphabet is rejected
/// here rather than silently carried into the committed table.
fn extract_patterns(source: &str) -> Result<Vec<String>, String> {
    let marker = "export const voronoiPatterns";
    let declaration = source
        .find(marker)
        .ok_or("missing voronoiPatterns declaration")?;
    let tail = &source[declaration..];
    let array_start = tail.find('[').ok_or("missing array open bracket")?;
    let array_end = tail.find("];").ok_or("missing array close bracket")?;
    if array_end <= array_start {
        return Err("array close precedes array open".to_owned());
    }
    let body = &tail[array_start + 1..array_end];

    let mut patterns = Vec::new();
    let mut rest = body;
    while let Some(open) = rest.find('\'') {
        let after_open = &rest[open + 1..];
        let close = after_open.find('\'').ok_or("unterminated pattern string")?;
        let pattern = &after_open[..close];
        validate_path_data(pattern)?;
        patterns.push(pattern.to_owned());
        rest = &after_open[close + 1..];
    }
    if patterns.is_empty() {
        return Err("no pattern strings found".to_owned());
    }
    Ok(patterns)
}

fn validate_path_data(pattern: &str) -> Result<(), String> {
    for character in pattern.chars() {
        let allowed = character.is_ascii_alphanumeric()
            || matches!(character, ' ' | '.' | ',' | '-' | '\n' | '\r' | '\t');
        if !allowed {
            return Err(format!(
                "unexpected character {character:?} in pattern data"
            ));
        }
    }
    Ok(())
}

fn mint_source(patterns: &[String]) -> String {
    let mut source = String::from(
        "// @generated by src/bin/mint_voronoi.rs — do not edit\n\n\
         // Voronoi body-pattern path data vendored from the historical TOG renderer\n\
         // (`voronoiPatterns.ts`). The committed strings are spec data: a blake3 pin\n\
         // in the crate tests fails on any edit that does not come from the mint\n\
         // binary.\n\n",
    );
    writeln!(
        source,
        "pub const VORONOI_PATTERNS: [&str; {}] = [",
        patterns.len()
    )
    .expect("writing to a String cannot fail");
    for pattern in patterns {
        // validate_path_data restricts the alphabet to characters that need no
        // Rust escaping, so a plain quoted literal is exact.
        writeln!(source, "    \"{pattern}\",").expect("writing to a String cannot fail");
    }
    source.push_str("];\n");
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_each_pattern_string() {
        let source = "export const voronoiPatterns: readonly string[] = [\n\
                      'm10 10c1 1 2 2',\n\
                      'm20 20s-3-3 0 0',\n\
                      ];\n";
        let patterns = extract_patterns(source).expect("valid source");
        assert_eq!(patterns, vec!["m10 10c1 1 2 2", "m20 20s-3-3 0 0"]);
    }

    #[test]
    fn rejects_sources_without_the_array() {
        assert!(extract_patterns("export const other = [];").is_err());
        assert!(extract_patterns("export const voronoiPatterns = 'unterminated;").is_err());
    }

    #[test]
    fn rejects_non_path_characters() {
        assert!(extract_patterns("export const voronoiPatterns = ['ab\"cd'];").is_err());
    }

    #[test]
    fn help_wins_anywhere_and_unknown_options_are_named() {
        let parse = |words: &[&str]| {
            parse_args(&words.iter().map(OsString::from).collect::<Vec<_>>())
        };
        assert_eq!(parse(&["--help"]), Ok(Command::Help));
        assert_eq!(parse(&["-h"]), Ok(Command::Help));
        assert_eq!(parse(&["voronoiPatterns.ts", "-h"]), Ok(Command::Help));
        assert_eq!(parse(&["--bogus", "--help"]), Ok(Command::Help));
        assert_eq!(
            parse(&["voronoiPatterns.ts"]),
            Ok(Command::Mint(PathBuf::from("voronoiPatterns.ts")))
        );
        assert!(parse(&["--bogus"]).unwrap_err().contains("\"--bogus\""));
        assert!(parse(&["voronoiPatterns.ts", "--bogus"])
            .unwrap_err()
            .contains("\"--bogus\""));
        assert!(parse(&[]).is_err());
        assert!(parse(&["a.ts", "b.ts"])
            .unwrap_err()
            .contains("\"b.ts\""));
    }
}
