# cortexkit-avatar-drawn-heads

> [!WARNING]
> **Alpha.** cortexkit-avatar-drawn-heads is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Draws the `creature.drawn-heads` avatar type: pen-drawn heads with hair, beards and expressive faces, which draw less detail at small sizes. It turns a stored 16,384-byte genome and a mood into a render tree. The same genome, version and mood always give the same tree on every platform.

Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar's type and version to this generator and can return a finished image.

## Versions

A stored avatar names the version it was drawn at, and each version keeps drawing what it drew when it shipped.

- **Version 1** (`render_tree`) draws every head in today's colours, built from wild's colour recipes.
- **Version 2** (`render_tree_v2`) draws the head version 1 draws, at every detail size, in the colours bit 0 of genome byte 16,002 picks. When the bit is 0 they are today's colours. When it is 1 they are the TOG colours: the body colour comes from the classic creature's curated palette table, the head takes the wild colour recipe nearest it, and it wears that colour wherever version 1 wears the body colour, as skin or as hair. As in version 1, a head whose recipe is the dark one wears a fuller hair style instead of a sparse one. No other bit of bytes 16,000 to 16,002 changes the drawing. In one mood version 2 also draws differently: a head whose temper waits with a small round o keeps its own resting mouth, the one it shows in the neutral mood; the three closed waiting mouths stay as version 1 draws them. So with the bit at 0, every mood but Waiting is version 1's drawing.
- **Version 3** (`render_tree_v3`) draws exactly the head version 2 draws in every mood but Blocked. Blocked is worried waiting there instead of anger: worried brows, lids lowered about a third and a small flat mouth.
- **Version 4** (`render_tree_v4`) draws the head version 3 draws, in the same colours and moods and at every detail size, with every part grown from more of the genome. Version 3 draws its skulls, hair and beards from short lists; version 4 gives the skull, neck, ears, each lock and tuft, and the face shapes of their own, from bytes 2,048 to 3,071, which no earlier version reads. A head may also be lopsided, most a little or not at all.

`decode` describes the version 1 head. [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar)'s `types()` says which version a new avatar is written at.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
