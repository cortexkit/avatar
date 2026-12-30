# cortexkit-avatar

> [!WARNING]
> **Alpha.** cortexkit-avatar is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Render a stored avatar. A stored avatar is a genome (bytes), a creature type and a generator version. `render_image` draws it as a finished square RGBA image at the size you ask for. `render_tree_for_bytes` instead routes it to the generator that draws it and returns a render tree, a flat list of shapes in painter order. `serialize_tree` writes the tree as SVG, and `serialize_tree_json` as canonical JSON.

This is the one crate a Rust host needs to render avatars:

```toml
[dependencies]
avatar = { package = "cortexkit-avatar", version = "=0.4.4" }
```

```rust
use avatar::{render_image, render_tree_for_bytes, serialize_tree, ImageOptions, Mood, WILD};

let genome = vec![0u8; 16_384]; // a stored creature.wild genome
let image = render_image(&genome, WILD, 2, Mood::Happy, 256, &ImageOptions::default())
    .expect("wild version 2 is supported");
assert_eq!(image.pixels.len(), 256 * 256 * 4); // premultiplied RGBA, top row first

let tree = render_tree_for_bytes(&genome, WILD, 2, Mood::Happy).expect("wild version 2 is supported");
let svg: Vec<u8> = serialize_tree(&tree);
```

An unknown type or version is a distinct error, so a host can draw nothing rather than a wrong creature. The same genome, type, version and mood always produce the same tree bytes on every platform.

`types()` lists the creature types a person can pick, each with the version to write for a new avatar and every version this crate draws. Wild draws versions 1 to 6, and the six newer types versions 1 to 4. Folded paper has version 1 alone; its colours and moods follow the newest rules. The crate also draws `creature.abstract` version 1, a round print with an abstract pattern and no face, which `types()` lists in a later release, once every app can draw it. Wild version 4 and the newer types' version 2 draw what wild version 3 and the newer types' version 1 draw, in the colours bit 0 of genome byte 16,002 picks: today's colours when it is 0, or the TOG colours when it is 1, whose body colour comes from the classic creature's curated palette table. They also differ in the Waiting mood: where the older version opens the mouth in a small round o (Wild, Wild++ and sprouts always, small robots and drawn heads for some genomes), the newer one keeps the creature's own resting mouth. Wild version 5 and the newer types' version 3 draw what the version before draws, except that Blocked is worried waiting rather than anger. Wild version 6 and the newer types' version 4 keep everything the version before picks and give every part a shape of its own, from genome bytes no earlier version reads; they can also make a creature lopsided.

Two calls give an avatar's colours without drawing it, checking the row as `render_tree_for_bytes` does. `identity_colour` gives the colour that identifies the avatar, for tinting what belongs to it. `background_colour` gives the colour an app draws behind it: a light tint whose hue is the identity colour's own, the opposite one or a matching one, as genome bytes 16,000 and 16,001 pick. Every type but classic has a background: `background_colour` refuses `creature.classic` at every version as `DispatchError::UnsupportedType`, and an app draws no background colour for it. `identity_colour_dark` and `background_colour_dark` give the same two colours for a dark page: the identity colour's hue at a lightness that shows on a dark page, and a very dark tint of the same hue to draw behind the creature, equally dark for every avatar.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
