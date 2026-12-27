# cortexkit-avatar-folded-paper

> [!WARNING]
> **Alpha.** cortexkit-avatar-folded-paper is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Folded paper (`creature.folded-paper`) renders a small animal from flat colour
planes. The generator accepts all 16,384-byte genomes. `render_tree` makes a render tree
from the genome and mood. The tree has a 240-unit canvas and solid fills.
It has no background or ground shadow. There is no 3D model.
The same genome, version and mood always give the same tree on every platform.

Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar's type and version to this generator and can return a finished image.

`decode` gives the animal's name, head and body indices, marking, coat,
rare trait and identity colour.

## Versions

- **Version 1** is the only version. The list of 55 animals and its order do
  not change in this version. Waiting has a closed mouth. The animal looks
  worried and calm in Blocked.

The shared colour functions in `avatar-svg` read bytes 160 to 162 for the
body colour. Bit 0 of byte 16,002 selects the colour scheme. The colours
decide whether an eye gets a light disc, so this bit can also add or remove
that disc. Nothing else in these bytes changes the image.

## Examples and golden vectors

To print the planes before the renderer rounds them to the tree grid:

```sh
cargo run -p cortexkit-avatar-folded-paper --example planes -- vectors/wild/wild-port-0005.hex
```

The JSON gives each input file's planes in painter order for each mood.
Each plane has `scale`, `step` and `points`. The scales are `f` (fur), `m`
(mark), `p` (pale), `b` (beak), `k` (ink), `w` (light) and `t` (blush). The
points are in a 256-unit square, with the y axis down and six digits after
the decimal point.

To make a PNG contact sheet with one genome for each row and one mood for
each column:

```sh
cargo run -p cortexkit-avatar-folded-paper --example review_sheet -- \
    sheet.png vectors/wild/wild-port-0005.hex vectors/wild/wild-port-0005-flip.hex
```

`vectors/folded-paper/corpus.tsv` lists 12 Wild genomes in the two colour schemes.
The golden test renders the first genome in all seven moods.
The golden test checks the canonical tree JSON, SVG, manifest and the digest
of each animal across all head kinds, body poses, moods and colour schemes. To mint
the files after an intended change:

```sh
UPDATE_GOLDEN=1 cargo test -p cortexkit-avatar-folded-paper --test golden
```

## License

The 55 base drawings come from @iceteaSA and are under the MIT license. The
first animals follow a design concept of @iceteaSA. AI agents drew the others
for this type.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
