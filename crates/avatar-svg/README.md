# cortexkit-avatar-svg

> [!WARNING]
> **Alpha.** cortexkit-avatar-svg is in early development and is not yet released for general use.
> Breaking changes will happen between versions, including changes to its settings,
> stored data and interfaces. Pin an exact version if you depend on it.

The creature generators, the render tree they produce, and its JSON and SVG serializers. Most hosts should depend on [`cortexkit-avatar`](https://crates.io/crates/cortexkit-avatar) instead, which routes a stored avatar to the right generator and re-exports the tree types.

## Wild versions

A stored `creature.wild` avatar names the version it was drawn at, and each version keeps drawing what it drew when it shipped. `wild::render_tree` takes the version as a `wild::Generation`.

- **Versions 1 to 3** draw every creature in today's colours, built from wild's colour recipes. `wild::decode_genome` decodes a genome the way these versions do.
- **Version 4** draws the creature version 3 draws, in the colours bit 0 of genome byte 16,002 picks (`wild::Scheme::of_genome`). When the bit is 0 they are today's colours. When it is 1 they are the TOG colours (`wild::Scheme::Tog`): the body colour comes from the classic creature's curated palette table, the cheeks are made from the body colour, and the other colours follow from the body colour's hue and the wild colour recipe nearest it. No other bit of bytes 16,000 to 16,002 changes the drawing. `wild::decode_genome_in` decodes a genome in the `wild::Scheme` you pass. In one mood version 4 also draws differently: Waiting keeps the creature's own resting mouth, the one it shows in the neutral mood, where version 3 opens it in a small o (`wild::mood::spec_at`). So with the bit at 0, every mood but Waiting is version 3's drawing.
- **Version 5** draws exactly the creature version 4 draws in every mood but Blocked. Blocked is worried waiting there instead of anger: worried brows, lids lowered about a third and a small flat mouth.
- **Version 6** draws the creature version 5 draws, in the same colours and moods, with every part grown from more of the genome. The spokes still make the big shape; the outline between them, the limbs, belly, cheeks, hide pattern and face get shapes of their own, from bytes 2,048 to 3,071, which no earlier version reads. A creature may also be lopsided: it leans, swells to one side or rises on one side, most a little or not at all (`wild::lopsided::strength`).

No version draws a background: every wild tree leaves the canvas clear behind the creature.

## Background

`wild::palette::background` gives the colour an app draws behind a creature, from the colour that identifies the creature and genome bytes 16,000 and 16,001. Take H, the creature's identity colour's hue (0 for a grey). Byte 16,001 modulo 3 picks the background's hue:

- 0, its own colour: H;
- 1, the opposite colour: H + 180 degrees;
- 2, a matching colour: H turned by 120, 150, 180, 210 or 240 degrees, which byte 16,000 modulo 5 picks in that order.

The background is that hue at 65% saturation and 92% lightness, a light tint, with the hue rounded to whole degrees. These bytes change only the background, never the creature. `cortexkit-avatar`'s `background_colour` applies this rule to a stored avatar's identity colour. The classic creature has no background.

This crate is part of [avatar](https://github.com/cortexkit/avatar), which draws deterministic creatures from a stored genome. Licensed under MIT.
