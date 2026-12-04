# Codebase Structure

A Rust workspace (`crates/`) with two consumer ports (`ports/`), a golden corpus (`vectors/`) and a review playground (`playground/`). This file is a map; to find a specific symbol, search the code rather than this document.

## Workspace

```text
crates/
  avatar-tables/     committed sine and easing tables, rounding division, table mint (--check)
  avatar-phenotype/  classic typed units, Phenotype struct, canonical phenotype JSON
  avatar-genome/     classic 1 KiB Genome, decoder, palette table, id-derived genomes at any length
  avatar-svg/        the classic and wild generators (classic at the top level, wild in src/wild/), the tree, serializers
  avatar-wild-plus/, avatar-sprouts/, avatar-pixel-critters/, avatar-knitted-toys/, avatar-small-robots/, avatar-drawn-heads/
                     one generator crate per newer type, each with its golden test and examples/fidelity_port.rs
  avatar-raster/     render tree to RGBA pixels through resvg, and the fidelity comparison example
  avatar/            the crate Rust hosts depend on: dispatch by type and version, render_image, identity and background colours, re-exports of the tree and serializers
  avatar-ffi/        the C boundary built into the Swift package's embedded core
  avatar-3d/         small robots and Wild creatures in 3D as plain data, with no GPU: the type-neutral model, meshes, textures, skeleton, camera, motion
  avatar-3d-wgpu/    draws the 3D creatures with wgpu, offscreen or onto a surface; the review_sheets example
  avatar-3d-stage/   Stage, the 3D runtime a host drives, with its scene core, fake renderer and the live, numbers, workload, wild_budget, plaza_layers and films examples
  avatar-3d-ffi/     the 3D stage's C boundary, built into the Swift package's AvatarStageCore
  avatar-export/     CLI: stored genome to PNG, SVG or tree JSON; genome manifests
  avatar-vectors/    golden corpus tests and the corpus mint
  clippy.toml        refuses maths-library calls in every crate under crates/
ports/
  swift/             AvatarKit and AvatarStage sources, AvatarKit tests, AvatarCore.xcframework and AvatarStageCore.xcframework with their hash files
  ts/                tree decoder and generic SVG serializer, with Bun tests
vectors/             golden corpus: dna/, phenotype/, svg/, tree/, tree-svg/, wild/, one directory per newer type (wild-plus/ and so on), image/, identity-colour/ (each reference genome's identity colour), background-colour/ (each corpus genome's identity and background colours at every pickable type and version), tree-features/, robots-3d/ and wild-3d/ (the 3D robots' and Wild creatures' pins), robots-3d-frames/ and wild-3d-frames/ (their reference frames on lavapipe), manifest.json, contact-sheet.html
playground/          review harness (its own Cargo workspace) and the browser lab
scripts/             the gate and its checks, the builds of both Swift frameworks, the cross-platform check
docs/                design/ notes (working notes go in the git-ignored .cortexkit/internal-docs/)
Package.swift        the Swift package, at the root so it can be consumed by git URL
LICENSE              MIT
```

`avatar-genome` builds on `avatar-phenotype` and `avatar-tables`, and so does `avatar-svg`. Each newer type's generator crate builds on `avatar-svg`, most on `avatar-tables` too, and `avatar-raster` on `avatar-svg` and resvg. `avatar` builds on `avatar-svg`, `avatar-genome` (classic decoding, in dispatch), `avatar-phenotype`, `avatar-raster` and the six generator crates. `avatar-ffi` sits on `avatar`; `avatar-export` sits on `avatar`, and on `avatar-svg` for its classic SVG.

The 3D crates sit beside the 2D ones, and no 2D crate depends on them. `avatar-3d` builds on `avatar-small-robots` (every part, colour and face of a robot comes from its 2D layout), `avatar-svg` (portable sine and cosine, and the Wild layout every part, colour and face of a Wild creature comes from) and `avatar-raster` (drawing the face and marks textures). `avatar-3d-wgpu` builds on `avatar-3d` and `avatar-small-robots`, and on wgpu behind its default `gpu` feature; `avatar-3d-stage` builds on those three and on `avatar-svg` (the Wild versions a row may name), with the same feature; `avatar-3d-ffi` sits on `avatar-3d-stage`.

Directory names are the short crate names. The library crates' package names carry a `cortexkit-` prefix (`cortexkit-avatar`, `cortexkit-avatar-svg` and so on), which is the name `cargo -p` and a crates.io dependency use; each library keeps its short Rust name, so code imports `avatar` or `avatar_svg`. `avatar-ffi`, `avatar-export` and `avatar-vectors` keep their names and are never published. The 3D crates are never published either: `avatar-3d`, `avatar-3d-wgpu` and `avatar-3d-stage` still carry the prefix for `cargo -p` (`cortexkit-avatar-3d-stage`), and `avatar-3d-ffi` keeps its name.

## `crates/avatar-svg/src`

- `tree.rs`: `RenderTree`, `Primitive`, `Role` and the other tree types; `tree_json.rs`: canonical tree JSON.
- `tree_serialize.rs`: generic SVG for any tree. `serialize.rs`: classic's historical SVG layout, which branches on classic labels; never use it for another type.
- Classic generator: `build.rs` assembles the tree; `geometry.rs` (body spline and flattening), `face.rs`, `eyes.rs`, `brows.rs`, `mouth.rs`, `lashes.rs`, `pattern.rs`, `mood.rs`; `fixed.rs` and `format.rs` hold fixed-point and number-formatting helpers; `svg.rs` holds `RenderParams`, `Mood` and `RenderError`.
- `wild/`: `mod.rs` decodes the genome (`decode_genome` in today's colours, `decode_genome_in` in a given `Scheme`), places the face and draws the creature (`draw_full`); `wild.rs` (body silhouette), `merge.rs` (welding limbs into the body by signed distance fields and marching squares), `surface.rs` (Voronoi patterns), `face.rs`, `mood.rs`, `palette.rs` (the colours of a recipe or of the TOG table, and `background`, the background colour), `tog.rs` (the TOG colour rules and `Scheme`, which bit 0 of genome byte 16,002 picks for wild version 4 and the newer types' version 2), `body.rs` (face placement profile), `render.rs` (tree helpers), `genome.rs` (`GENOME_LEN`, probe genomes), and `math.rs`, the deterministic trigonometry.
- `experimental.rs`: an unstable preview of classic's dormant asymmetry and layer regions, used by one example. No corpus and no compatibility promise.
- `generated/voronoi.rs`: classic's committed Voronoi masks; `bin/mint_voronoi.rs` regenerates them. `generated/tog_palette.rs`: the TOG palette table the TOG colours read, a copy of `avatar-genome`'s palette table that keeps the published package self-contained; `avatar-genome`'s palette mint writes both, and a test checks they are equal.

## Other crates

- `crates/avatar/src`: `lib.rs` re-exports everything a Rust host needs; `dispatch.rs` holds the type constants, `render_tree_for_bytes`, `render_tree_for_bytes_at`, `render_tree_for`, `render_image`, `identity_colour` and `background_colour`, the type and version arms, and each type's genome length. `examples/image-hashes.rs` draws every golden image in `vectors/image/` and prints the SHA-256 of its pixels, for the cross-platform image check.
- `crates/avatar-<stem>` for each newer type (`wild-plus`, `sprouts`, `pixel-critters`, `knitted-toys`, `small-robots`, `drawn-heads`): `lib.rs` exposes `render_tree` (version 1), `render_tree_v2` (version 2) and `decode`, and the generator is split into modules by area (body, face, mood, palette, render and so on), with no source file over 5,000 lines. Its golden test mints and checks `vectors/<stem>/`; `examples/fidelity_port.rs` writes the port's side of the fidelity comparison.
- `crates/avatar-raster/src`: `rasterize_svg`, `rasterize_tree` and the image types `avatar` re-exports; `examples/fidelity_compare.rs` compares a reference's drawings with a port's.
- `crates/avatar-genome`: `genome.rs`, `decode.rs`, `identity.rs`, `generated/palette.rs` with `bin/mint_palette.rs`. `examples/fleet_coverage.rs` is the classic corpus coverage check the gate runs; the other examples render sample sheets.
- `crates/avatar-vectors/src`: `lib.rs` holds the classic vector list and every boundary test; `tests/wild.rs` the wild corpus; `tests/image.rs` the golden images in `vectors/image/`, their mint and the cross-platform tolerance; `tests/identity_colour.rs` and `tests/background_colour.rs` the colour pairs in `vectors/identity-colour/` and `vectors/background-colour/`; `tree_fixture.rs` an independent strict decoder for the tree files.
- `crates/avatar-ffi`: `src/lib.rs`, the C header in `include/`, and `README.md` on how the boundary is used.
- `crates/avatar-3d/src`: `model.rs` holds `Model`, the type-neutral creature every builder makes, and `model/` its finishes (`finish.rs`), skins (`skin.rs`), stage camera with the reach box and `frame_box` (`camera.rs`), the cheap box holding the reach (`bound.rs`), and `digest.rs`, which hashes a model for the pins. `mesh/` makes the solids, among them `inflate/` (a filled `region.rs` inflated into a rounded solid), `spine.rs` (tubes along a spine), `mirror.rs` and `check.rs` (the soundness checks). `robot/` builds a robot from its genome (`build.rs`, the parts in `solids.rs`, `limbs.rs`, `gear.rs` and the rest, `textures.rs` with the face, stalk-eye and marks textures and their bindings, `skeleton.rs` and `rigging.rs`), and `robot.rs` exposes `build_at` and `face_set` with each robot version. `wild/` builds a Wild creature from `avatar-svg`'s Wild layout (`body.rs` the body and limb tubes, `ground.rs` the ground cut, `depth.rs` the depth bytes, `scale.rs` the depth scale that holds welded limbs to their width and eases the face, `materials.rs`, `textures.rs` with the face, marks and hide textures, `rig.rs` the bones, skin and anchors, and `motion/` its postures, reactions and loops), and `wild.rs` exposes `build`, `face_set` and `talking_faces`. `motion/` poses either (`actor.rs` with `Actor` and `ActorState`, `clip.rs`, `idle.rs`, `floor.rs` and `planted.rs` for the floor rules, `rig.rs`). `examples/robot_pins/` writes and checks `vectors/robots-3d/`, and `examples/wild_pins/` `vectors/wild-3d/`.
- `crates/avatar-3d-wgpu/src`: `gpu.rs` and `gpu/` hold the wgpu renderer; `shader.wgsl` and `blit.wgsl` the shaders; `frame.rs` what a frame shows, worked out on the CPU; `plaza.rs` the plaza layout; `view.rs` the camera view; `colour.rs` the colours, `layers.rs` which textures are on the GPU and at which layer, and `upload.rs` the texture upload. `examples/review_sheets/` draws the review sheets and, with `--numbers`, the first measurements.
- `crates/avatar-3d-stage/src`: `stage.rs` holds `Stage`; `scene.rs` the scene core; `renderer.rs` the `Renderer` trait, `gpu.rs` its wgpu implementation and `fake.rs` the GPU-free one; `spec.rs` the cast's rows and the types and versions the stage draws, `build.rs` the builds (`CreatureBuilder` builds each row by its type, and frames a staged creature on a worker), `faces.rs` and `held.rs` the face sets and held commands, `layout.rs` the plaza layout jobs, `clock.rs`, `camera.rs`, `screen.rs` (anchors and taps, with `screen/` holding a Wild creature's tap groups), `events.rs`, `stats.rs` and `memory.rs`. `tests/stage/` runs the scene core's rules on the fake renderer; `tests/gpu/` needs a GPU adapter, and its `frames.rs` and `wild_frames.rs` mint and check `vectors/robots-3d-frames/` and `vectors/wild-3d-frames/`. `examples/live.rs` is the desktop reference host; `examples/numbers.rs` measures memory, frame and GPU times through `Stage` for a robots-only and a mixed plaza; `examples/workload.rs` measures the phone's workloads without a window; `examples/wild_budget.rs` times one Wild creature's plaza build against its budgets, and its stage entry; `examples/plaza_layers.rs` breaks the mixed plaza's resident texture layers down by creature type and kind on the fake renderer; `examples/films.rs` films the mixed plaza and one Wild creature; `examples/shared/` holds what several examples share.
- `crates/avatar-3d-ffi`: `src/lib.rs` with `calls.rs`, `create.rs`, `outputs.rs` and `values.rs`, the C header and module map in `include/`, and `README.md`, the app owners' reference to the boundary. Its tests call every function through the C API.

## Ports

- `ports/swift/Sources/AvatarKit`: `EmbeddedCore.swift` (`renderTreeViaCore`), `RenderTree.swift` (tree types and `decodeRenderTreeJson`), `RenderTreeJSON.swift` (numeric wire types and the strict parser), `RenderTreeCache.swift`, `TreeAffine.swift`, `Mood.swift` (moods and the type names), `Generated/SinQuarter.swift`.
- `ports/swift/Sources/AvatarStage`: `Stage.swift` (the `Stage` class, one method per C call, with the threading and host rules in its doc comment) and `StageValues.swift` (the values it takes and returns, and `StageError`). It is compiled only where `AvatarStageCore` exists, on iOS and macOS.
- `ports/swift/Tests/AvatarKitTests`: corpus decode and re-encode, embedded-core reproduction of every tree, cache tests.
- `ports/ts/src`: `tree.ts` (types and `decodeRenderTreeJson`), `tree-serialize.ts` (`serializeTree`), `tree-format.ts`. Tests in `ports/ts/tests`.

## `playground/`

- `src/`: the `grid` binary (`main.rs`: review sheets such as `--review`, `--moods` and `--icons`, `--check N` for the placement invariants, `--probe` for the lab comparison, `--bench`), `drawn_probe.rs` (what the lab comparison reads from Rust), `fit.rs`, and two bins (`probe`, `fixedspike`). It draws through `avatar_svg::wild`; it holds no generator of its own.
- `web/index.html`: the browser lab, a JavaScript twin of the wild generator for design review. `scripts/drift-check.sh` and `scripts/const-drift.py` keep it in step.

## `scripts/`

- `check.sh`: the gate. `test-check.py` tests its scheduling and its small leaf checks.
- `check-home-paths.py`: the gate stage that refuses an absolute home-directory path in a tracked text file.
- `drift-check.sh`, `const-drift.py`: the browser lab comparisons.
- `build-xcframework.sh`, `xcframework-source-hash.sh`: build the embedded core and record what it was built from. `build-stage-xcframework.sh` builds `AvatarStageCore.xcframework` the same way, and also localizes its symbols, checks its exports, measures its size and links it with AvatarKit. `check-xcframework.sh` and `check-stage-xcframework.sh` are the gate's freshness checks; both use `xcframework-source-hash.sh` and `xcframework-artifact-hashes.sh`, which take the framework's package, build script, library and header as arguments.
- `wild-cross-platform.sh` with `wild-port/`: the by-hand cross-platform check, run natively on macOS and in Linux arm64 and x86_64 containers. With no argument it mints every type's corpus trees with `mint.rs`, one directory per type, and `compare.py` compares them byte for byte, type by type. `wild-cross-platform.sh image` draws every golden image with the `image-hashes` example, and `compare_images.py` compares each with its golden: identical, or within the cross-platform tolerance, counted apart. `test_compare.py` and `test_compare_images.py` show that both comparisons fail when they should; the gate runs them.

## Where to add new code

- **A new creature type:** its own crate, `crates/avatar-<stem>` (package `cortexkit-avatar-<stem>`), where the stem is the type name without `creature.`. It builds its tree with `avatar-svg`'s tree types. Write it once, in Rust; never in Swift or TypeScript. Keep it deterministic: basic arithmetic, `sqrt`, `round`, and `avatar-svg`'s `wild/math.rs` or `avatar-tables` for anything else. Register it in `avatar`'s dispatch (`crates/avatar/src/dispatch.rs`), checking type, then version, then genome length, as the existing types do. Give it a corpus in `vectors/<stem>/` and golden images in `vectors/image/`, add it to the cross-platform check (`TYPES` in `scripts/wild-port/mint.rs`, `STEMS` in `scripts/wild-port/compare.py`), rebuild the embedded core, and run the cross-platform check in both modes. A new type needs the maintainer's approval before agents can be switched to it.
- **A new version of a type:** a new arm in `crates/avatar/src/dispatch.rs`. Never change what an existing version draws once an agent uses that type; add its vectors beside the old ones.
- **A tree feature** (a new primitive, paint, effect or role) that classic or wild trees use: `tree.rs`, `tree_json.rs`, `tree_serialize.rs`, and both decoders and the TypeScript serializer, each failing closed on unknown values. Then rebuild the embedded core.
- **A tree feature used only by types that apps receive as finished images:** Rust only. Add it to `tree.rs`, `tree_json.rs`, `tree_serialize.rs` and the fixture reader `crates/avatar-vectors/src/tree_fixture.rs`, with fixtures in `vectors/tree-features/`. Leave the Swift and TypeScript decoders as they are, so they keep refusing any tree that uses it.
- **A numeric table:** `crates/avatar-tables/src/bin/mint.rs`, then regenerate in a worktree with `cargo run -p cortexkit-avatar-tables --bin mint`. Swift mirrors only `SIN_QUARTER`, for composing transforms; generator tables stay Rust-only.
- **A classic golden vector:** add it to the list in `crates/avatar-vectors/src/lib.rs`, then `UPDATE_GOLDEN=1 cargo test -p avatar-vectors tests::mint -- --exact --nocapture --ignored`.
- **A wild golden vector:** add a row to `vectors/wild/corpus.tsv`, whose three tab-separated columns are the id the genome derives from, the comma-separated moods to pin, and the wild version to render at. An id `<id>-flip` names a derived genome: the genome of `<id>` with bit 0 of byte 16,002 flipped, committed as `vectors/wild/<id>-flip.hex`. Then run `UPDATE_WILD_GOLDEN=1 cargo test -p avatar-vectors tests::mint -- --exact --nocapture --ignored`, which leaves classic untouched. Version 1 trees are named `<id>__<mood>.json`; later versions add the version, as in `<id>__v2__<mood>.json`.
- After either mint, paste the printed pins back into `crates/avatar-vectors`, and open `vectors/contact-sheet.html` and look at every new cell.
- **A gate stage:** `scripts/check.sh`, in the lane where it runs, plus its stub entry in `scripts/test-check.py`. Show it failing once before trusting it.
- **3D code:** what a creature is and how it moves goes in `avatar-3d`, with no GPU, where each type's builder (`robot`, `wild`) makes the type-neutral `Model`; drawing in `avatar-3d-wgpu`; what a host drives in `avatar-3d-stage`; the C boundary in `avatar-3d-ffi`, changed together with its header, its `README.md` and the Swift wrapper in `ports/swift/Sources/AvatarStage`. The robots' meshes, poses and cameras are pinned in `vectors/robots-3d/` (`cargo run -p cortexkit-avatar-3d --example robot_pins -- --check`), and the Wild creatures' meshes, models and poses in `vectors/wild-3d/` (`cargo run -p cortexkit-avatar-3d --example wild_pins -- --check`). After a change to the Rust the stage links, rebuild `AvatarStageCore.xcframework` with `scripts/build-stage-xcframework.sh`, and after a change to a 2D crate both link, rebuild both frameworks.
- **Extensions link only AvatarKit.** Never make AvatarKit, AvatarCore or `avatar-ffi` depend on a 3D crate, on AvatarStage or on AvatarStageCore: that would put 3D and wgpu into the notification and widget extensions, which link only the `AvatarKit` product. Anything an extension needs stays 2D.

## Conventions

- Rust files are `snake_case.rs`, Swift files `PascalCase.swift`, TypeScript files `kebab-case.ts`.
- Rust unit tests sit in `#[cfg(test)]` modules next to the code. Corpus tests live in `crates/avatar-vectors`.
- Corpus files and generated tables are written by their mints, never by hand.
- `docs/` holds only public documents; working reports go in the git-ignored `.cortexkit/internal-docs/`. The gate refuses any tracked file that the ignore rules cover; `.cortexkit/WORKER.md` is the one tracked file there.
