# cortexkit-avatar-sprouts

> [!WARNING]
> **Alpha.** cortexkit-avatar-sprouts is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Draws the `creature.sprouts` avatar type: plant creatures grown from the genome: stems, leaves, flowers and roots that walk. It turns a stored 16,384-byte genome and a mood into a render tree. The same genome, version and mood always give the same tree on every platform.

Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar's type and version to this generator and can return a finished image.

## Versions

A stored avatar names the version it was drawn at, and each version keeps drawing what it drew when it shipped.

- **Version 1** (`render_tree`) draws every creature in today's colours, built from wild's colour recipes.
- **Version 2** (`render_tree_v2`) draws the creature version 1 draws, in the colours bit 0 of genome byte 16,002 picks. When the bit is 0 they are today's colours. When it is 1 they are the TOG colours: the body colour comes from the classic creature's curated palette table, the cheeks are made from the body colour, and the other colours follow from the body colour's hue and the wild colour recipe nearest it. No other bit of bytes 16,000 to 16,002 changes the drawing. In one mood version 2 also draws differently: Waiting keeps the sprout's own resting mouth, the one it shows in the neutral mood, where version 1 opens it in a small o. So with the bit at 0, every mood but Waiting is version 1's drawing.
- **Version 3** (`render_tree_v3`) draws exactly the sprout version 2 draws in every mood but Blocked. Blocked is worried waiting there instead of anger: worried brows, lids lowered about a third and a small flat mouth.
- **Version 4** (`render_tree_v4`) draws the sprout version 3 draws, in the same colours and moods, with every part grown from more of the genome. Version 3 draws every leaf of a plant alike; version 4 gives each leaf, stem, root, petal and thorn, and the body's outline, a shape of its own, from bytes 2,048 to 3,071, which no earlier version reads. A sprout may also be lopsided: it leans, swells to one side or rises on one side, most a little or not at all.

`decode` describes the version 1 creature. [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar)'s `types()` says which version a new avatar is written at.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
