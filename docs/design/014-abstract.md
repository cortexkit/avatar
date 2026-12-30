# Design note 014 — Abstract

`creature.abstract` draws a round print with an abstract pattern. It has no
face, for people who don't want a creature. It is a flat drawing with no
background, no ground shadow and no 3D model.

## What the genome picks

The type reads the stored Wild genome. It picks one of twelve families of
patterns: rays, waves, arcs, weave, ripples, dots, plates, land, cells,
nested, petals and tiles. The family's own genes then set every count,
length, width, turn and outline. A genome draws only one family, so all
families read the same bytes (`src/genes.rs`).

## Colour

An avatar keeps its colour when it changes to this type. The identity colour,
the same as in Wild from version 4 on, is always in the print: it is either
the ground of the disc or the first ink on it, and then it leads the pattern.

The other inks come from a chart of 32 made by hand (`src/inks.rs`): light
papers, deep inks and bright ones. The genome ranks the chart. An ink is taken
only if it stands clear of the ground and of the inks taken before it, judged
in OKLab. Inks computed from the identity colour's hue were left out on
purpose, because they make all prints look alike.

## Mood

There is no face to show a mood, so the outline of the print shows it, in the
same way for every family (`src/disc.rs`):

| Mood | Outline |
|---|---|
| Neutral | a disc |
| Working | a smaller disc with an arc running round it |
| Happy | a blossom |
| Waiting | a speech bubble |
| Blocked | the disc cut in two, a little apart |
| Sad | a drop |
| Sleepy | a moon |

The pattern and its inks are the same in every mood.

## Size

Below 100 pixels a family draws fewer and thicker elements, so that no line or
gap gets much thinner than a pixel. It stays the same pattern.

## What a print must never show

- A face or an eye. So no plate has three sectors, no nested shape has two
  corners, and the core of the rays has no ring and no dot in it.
- A symbol that people read as a sign: a hooked cross, a cross, a sun wheel,
  a six-pointed star, a warning sign. So no plate has four sectors, bent
  shapes never come in fours, and three woven rings are round, not flat.

Check a change to a family on a few hundred random prints for both.

## Changing it

The order of the families, the chart of inks and the meaning of every byte are
part of version 1. A change to any of them is a new version; see
[design note 012](012-version-and-type-procedure.md).
