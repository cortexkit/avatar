# Design note 013 — Folded paper

`creature.folded-paper` renders an animal as flat planes of colour. The planes
overlap in order. Small tabs below adjacent planes limit how much of the page
shows through the seams at icon size. The image has no ground shadow or
background. There is no 3D model.

## What the genome selects

The type reads the stored Wild genome. It selects a species, then selects
the animal's body, head, and other parts. Two animals of the same species can
have different proportions, shapes, markings, and colours. The folds give
the planes light and dark faces.

The identity colour and the colour scheme follow Wild version 4. For very
light or very dark body colours, the fur scale can move so you can see the
folds. This does not change the identity colour. The page colour does not
change the animal's palette.

The mood changes the face or the pose, not the species or its colours.
Blocked keeps the Neutral body pose and gives the animal a worried face.

## Adding an animal

The list of 55 animals and their order do not change in version 1. The genome
selects a position in this list. An entry at the end can move a stored genome
to a different animal. Do not edit the version 1 list to add an animal.

Add a version with its own list and keep the version 1 generator and vectors.
Mint a new set of vectors for the new version. Review the new drawings
at icon size and run the version 1 golden test. See
[design note 012](012-version-and-type-procedure.md) for version changes.
