# cortexkit-avatar-pixel-critters

> [!WARNING]
> **Alpha.** cortexkit-avatar-pixel-critters is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Draws the `creature.pixel-critters` avatar type: small creatures drawn as a pixel sprite on a fixed grid, snapped to whole pixels when rasterized. It turns a stored 16,384-byte genome and a mood into a render tree. The same genome, version and mood always give the same tree on every platform.

Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar's type and version to this generator and can return a finished image.

## Versions

A stored avatar names the version it was drawn at, and each version keeps drawing what it drew when it shipped.

- **Version 1** (`render_tree`) draws every creature in today's colours, built from wild's colour recipes.
- **Version 2** (`render_tree_v2`) draws exactly the creature version 1 draws, in the colours bit 0 of genome byte 16,002 picks. When the bit is 0 they are today's colours, so the drawing is version 1's. When it is 1 they are the TOG colours: the body colour comes from the classic creature's curated palette table, the cheeks are made from the body colour and mixed into the body cells they sit on, and the other colours follow from the body colour and the wild colour recipe nearest it. No other bit of bytes 16,000 to 16,002 changes the drawing.

`decode` describes the version 1 creature, and `VERSION` is the version `render_tree` draws. `cortexkit-avatar` still writes new avatars at version 1.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
