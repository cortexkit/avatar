# Identity colours

`pairs.json` lists the colour that identifies the avatar of each corpus
genome, as `avatar::identity_colour` returns it. The C boundary's
`avatar_identity_colour` and AvatarKit's `identityColourViaCore` return the
same colour, and an app checks its binding against every pair.

Each pair names a genome (`genome`, and `genome_hex`, its file relative to
`vectors/`), a `type` and `version` that read it, and the expected colour as
8-bit sRGB channels, `rgb: {r, g, b}`.

- The 13 wild reference genomes in `vectors/wild/` are listed once for every
  type and version that reads a 16,384-byte genome: `creature.wild` at 1, 2
  and 3, and the six newer types at 1. The nine pairs of a genome carry the
  same colour, the colour wild fills the body with, because the identity
  colour does not depend on which of these types draws the avatar.
- The classic corpus genomes in `vectors/dna/` are listed at
  `creature.classic` 2, with the base colour of the classic body.

The mint writes this README and `pairs.json`:

    UPDATE_IDENTITY_COLOUR_GOLDEN=1 cargo test -p avatar-vectors tests::identity_colour::mint_identity_colours -- --exact --nocapture --ignored

The other tests in `crates/avatar-vectors` check both files byte for byte, so
neither is edited by hand.
