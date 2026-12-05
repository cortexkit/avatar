# Dark colours

`pairs.json` lists the identity and background colours an app uses on a dark
page, as `avatar::identity_colour_dark` and `avatar::background_colour_dark`
return them, beside the light colours, as `avatar::identity_colour` and
`avatar::background_colour` return them. The C boundary's
`avatar_identity_colour_dark` and `avatar_background_colour_dark`, and
AvatarKit's `identityColourViaCore` and `backgroundColourViaCore` with
`appearance: .dark`, return the same colours, and an app checks its bindings
against every row.

The dark colours are made from the light ones in OKLCH (OKLab lightness,
chroma and hue). The dark identity colour keeps the identity colour's hue,
holds its lightness to 0.72 to 0.82 and its chroma to at most 0.13. The dark
background is the light background's hue at lightness 0.27 and chroma 0.045,
except for a dark creature, whose identity colour's lightness is below 0.56:
its dark background is its own hue at its lightness plus 0.28, up to 0.66,
and its chroma up to 0.06. `avatar_svg::wild::palette::dark_identity` and
`avatar_svg::wild::palette::dark_background` document the rules.

Each row has these keys:

- `genome`: the corpus id of the genome.
- `genome_hex`: the genome's file, relative to `vectors/`.
- `overrides`: bytes to write into the genome before any call, as a list of
  `{"offset": <byte index>, "value": <byte>}`, or `[]` when the row reads
  the genome as committed.
- `type` and `version`: the type and version the calls read the genome as.
- `identity_rgb` and `identity_dark_rgb`: the identity colour and its dark
  version, as 8-bit sRGB channels `[r, g, b]`.
- `background_rgb` and `background_dark_rgb`: the background colour and its
  dark version, as `[r, g, b]`. Classic rows have neither key.

The rows are, in this order:

- The rows of `vectors/background-colour/pairs.json`, in its order and with
  the same keys and values, each with its two dark colours added: the 12
  wild reference genomes in `vectors/wild/`, each followed by its derived
  genome `<id>-flip`, at every type and version `avatar::types` lists, then
  the first reference genome and its derived genome again with seven pairs
  of values written into bytes 16,000 and 16,001, which pick the background.
- The classic corpus genomes in `vectors/dna/`, at `creature.classic` 2,
  with their identity colours only: classic has no background, light or
  dark, and `avatar::background_colour_dark` refuses it as an unsupported
  type.

The mint writes this README and `pairs.json`:

    UPDATE_DARK_COLOURS_GOLDEN=1 cargo test -p avatar-vectors tests::dark_colours::mint_dark_colours -- --exact --nocapture --ignored

The other tests in `crates/avatar-vectors` check both files byte for byte, so
neither is edited by hand.
