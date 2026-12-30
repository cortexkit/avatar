# Background colours

`pairs.json` lists the colour an app draws behind each corpus avatar, as
`avatar::background_colour` returns it, beside the avatar's identity colour,
as `avatar::identity_colour` returns it. The background is a light tint whose
hue follows the identity colour, turned as genome bytes 16,000 and 16,001
pick; `avatar_svg::wild::palette::background` documents the rule. The C
boundary's `avatar_background_colour` and `avatar_identity_colour`, and
AvatarKit's `backgroundColourViaCore` and `identityColourViaCore`, return
the same colours, and an app checks its bindings against every row.

Each row has these keys:

- `genome`: the corpus id of the genome.
- `genome_hex`: the genome's file, relative to `vectors/`.
- `overrides`: bytes to write into the genome before either call, as a list
  of `{"offset": <byte index>, "value": <byte>}`, or `[]` when the row
  reads the genome as committed.
- `type` and `version`: the type and version the calls read the genome as.
- `identity_rgb`: the identity colour, as 8-bit sRGB channels `[r, g, b]`.
- `background_rgb`: the background colour, as `[r, g, b]`.

The rows are, in this order:

- The 12 wild reference genomes in `vectors/wild/`, each followed by its
  derived genome `<id>-flip`. A derived genome differs from its reference
  genome only in bit 0 of byte 16,002, the bit that picks the colours of
  `creature.wild` at 4 to 6, the six newer types at 2 to 4,
  `creature.folded-paper` and `creature.abstract`. Each genome is listed,
  with no overrides, once for every type and version `avatar::types` lists:
  `creature.wild` at 1 to 6, the six newer types at 1 to 4, and
  `creature.folded-paper` and `creature.abstract` at 1.
- The first reference genome and its derived genome again, at every type and
  version, each with seven pairs of values written into bytes 16,000 and
  16,001. Between them the pairs pick each background: the identity colour's
  own hue (byte 16,001 modulo 3 is 0), the opposite hue (1), and a matching
  hue (2) at each of the five turns byte 16,000 modulo 5 picks. Most of the
  values are 128 or above.

The identity colour, and so the background, of a genome with the same bytes
16,000 and 16,001 is the same for every type and version within one of two
groups: `creature.wild` at 1 to 3 with the six newer types at 1, and
`creature.wild` at 4 to 6 with the six newer types at 2 to 4 and
`creature.folded-paper` and `creature.abstract` at 1. The two groups share the
colour when bit 0 of byte 16,002 is 0, and may differ when it is 1.

Classic has no background, so no row names `creature.classic`:
`avatar::background_colour` refuses it as an unsupported type.

The mint writes this README and `pairs.json`:

    UPDATE_BACKGROUND_COLOUR_GOLDEN=1 cargo test -p avatar-vectors tests::background_colour::mint_background_colours -- --exact --nocapture --ignored

The other tests in `crates/avatar-vectors` check both files byte for byte, so
neither is edited by hand.
