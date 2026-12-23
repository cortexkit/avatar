# cortexkit-avatar-small-robots

> [!WARNING]
> **Alpha.** cortexkit-avatar-small-robots is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

Draws the `creature.small-robots` avatar type: small modular robots with screen and lens faces, which draw less detail at small sizes. It turns a stored 16,384-byte genome and a mood into a render tree. The same genome, version and mood always give the same tree on every platform.

Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar's type and version to this generator and can return a finished image.

## Versions

A stored avatar names the version it was drawn at, and each version keeps drawing what it drew when it shipped.

- **Version 1** (`render_tree`) paints every robot in today's colours, built from wild's colour recipes.
- **Version 2** (`render_tree_v2`) draws the robot version 1 draws, at every detail size, in the colours bit 0 of genome byte 16,002 picks. When the bit is 0 they are today's colours. When it is 1 they are the TOG colours: the hull is painted the body colour from the classic creature's curated palette table, the paint's shades and the colours made from it follow that colour and the wild colour recipe nearest it, and the cheeks are made from the body colour. No other bit of bytes 16,000 to 16,002 changes the drawing. In one mood version 2 also draws differently: a waiting robot that version 1 draws with a small o mouth keeps its own resting mouth, the one it shows in the neutral mood; a robot whose temper waits with a closed arc keeps the arc. So with the bit at 0, every mood but Waiting is version 1's drawing.
- **Version 3** (`render_tree_v3`) draws exactly the robot version 2 draws in every mood but Blocked. Blocked is worried waiting there instead of anger: worried brows, lids lowered about a third and a small flat mouth.
- **Version 4** (`render_tree_v4`) draws the robot version 3 draws, in the same colours and moods and at every detail size, with every part grown from more of the genome. Version 3 fits its robots with the same hands, wheels and masts; version 4 gives the hulls, neck, arms, hands, running gear, masts and side fittings shapes of their own, from bytes 2,048 to 3,071, which no earlier version reads, and adds panels and seams. A robot may also be lopsided, most a little or not at all.

`decode`, and the `layout::Layout` built from what it returns, describe the version 1 robot. [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar)'s `types()` says which version a new avatar is written at.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
