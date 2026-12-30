# cortexkit-avatar-abstract

> [!WARNING]
> **Alpha.** cortexkit-avatar-abstract is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Abstract (`creature.abstract`) renders a round print with an abstract pattern.
It has no face, for people who don't want a creature. The generator accepts
all 16,384-byte genomes. `render_tree` makes a render tree from the genome,
the mood and the size in pixels the picture is meant for. The tree has a
240-unit canvas, solid fills and lines, and clips that cut the pattern off at
the outline of the print. It has no background or ground shadow. There is no
3D model. The same genome, version, mood and size always give the same tree on
every platform.

Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar's type and version to this generator and can return a finished image.

The genome picks one of twelve families of patterns: rays, waves, arcs, weave,
ripples, dots, plates, land, cells, nested, petals and tiles. Its other bytes
set every count, length, width, turn and ink in the pattern.

A mood changes the outline of the print, never its pattern or its inks: a disc
in Neutral, a smaller disc with a line running round it in Working, a blossom
in Happy, a speech bubble in Waiting, a disc cut in two in Blocked, a drop in
Sad and a moon in Sleepy.

Below 100 pixels a pattern has fewer and thicker elements, so that it stays
clear. A size of 0 draws full detail.

`decode` gives the family, the colour of the ground and the identity colour.

## Versions

- **Version 1** is the only version. The twelve families, their order, the
  chart of 32 inks and the meaning of every byte do not change in this version.

The identity colour is the body colour that `creature.wild` from version 4 on
gives the same genome, from bytes 160 to 162 and bit 0 of byte 16,002. It is
in every print, as the ground or as an ink on it. Bytes 1,024 to 1,026, 1,028
to 1,059 and 1,152 to 3,199 are kept for the family, the ground, the other
inks and the pattern. No other byte changes the image.

## Example and golden vectors

To make a PNG contact sheet of random genomes with one row for each family and
one column for each mood, each print 96 pixels wide:

```sh
cargo run -p cortexkit-avatar-abstract --example sheet -- sheet.png moods 1 96
```

`examples/sheet.rs` lists the other sheets it can make.

`vectors/abstract/corpus.tsv` lists 12 Wild genomes in the two colour schemes.
The golden test renders the first genome in all seven moods. It checks the
canonical tree JSON, SVG and manifest, six trees for small pictures in
`tree-small/`, and one digest for each family over the 24 genomes in
`families.blake3`. To mint the files after an intended change:

```sh
UPDATE_GOLDEN=1 cargo test -p cortexkit-avatar-abstract --test golden
```

## License

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
