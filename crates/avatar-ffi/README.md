# Embedded AvatarCore

`avatar-ffi` is a static-library C boundary around the `avatar` crate's
versioned `render_tree_for` dispatch and canonical `serialize_tree_json`,
around `render_image`, which draws the same tree as a finished RGBA image,
around `identity_colour`, the colour that identifies a stored avatar,
around `background_colour`, the colour an app draws behind it, around
`identity_colour_dark` and `background_colour_dark`, their versions for a
dark page, and around `types`, the list of creature types a person can pick.
It
does not implement generation or select a default creature for unsupported
requests.

The committed `ports/swift/AvatarCore.xcframework` contains **static `.a`
archives**, not dynamic frameworks, for arm64 iOS (13+), arm64 iOS simulator,
and arm64 macOS (11+). Consumers need neither Rust nor framework embedding or
code signing. Intel Mac/simulator slices are not included.

## Rebuilding

On macOS with full Xcode and Rust installed:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin
./scripts/build-xcframework.sh
```

The script uses the committed Cargo lockfile, release optimization, fat LTO,
one codegen unit and unwinding (required by the panic boundary). It strips
debug/local symbols while preserving external symbols required by the static
linker, then assembles the archives with `xcodebuild -create-xcframework
-library ... -headers ...`. It prefers `/Applications/Xcode.app` unless
`DEVELOPER_DIR` is supplied, and clears inherited `SDKROOT` so Git hooks cannot
accidentally mix CommandLineTools and Xcode SDKs. Rebuild and commit the binary
whenever the Rust generator, boundary, headers or locked dependencies change.

## Calling from Swift

On the included Apple platforms, every type goes through the embedded generator:

```swift
let tree = try renderTreeViaCore(
    genomeBytes: genomeBytes, type: "creature.classic", version: 2, mood: .happy)
```

The wrapper releases Rust's C string after decoding it with AvatarKit's
fail-closed canonical tree decoder. `CoreRenderError` distinguishes unsupported
type, unsupported version, wrong genome length, unknown mood, invalid argument,
render failure, and contained panic. Unknown statuses and missing success
payloads also fail closed; decoder errors are propagated unchanged.

An app that displays finished images asks for one instead of a tree:

```swift
let image = try renderImageViaCore(
    genomeBytes: genomeBytes, type: "creature.wild", version: 2, mood: .happy,
    sizePx: 256, options: AvatarImageOptions(groundShadow: .drop, alpha: .straight))
// image.sizePx, image.alpha and image.pixels: sizePx × sizePx RGBA8 pixels,
// rows top first.
```

The options default to keeping the ground shadow and premultiplied alpha. A
size outside 1 to 2,048 pixels throws `invalidArgument`, after the type,
version and genome length are checked. The wrapper copies the pixels into the
returned `AvatarImage` and frees the core's allocation before returning; a
null or wrongly sized success payload throws `invalidResponse`.

An app that tints what belongs to an avatar (its quotes, bubbles or list
row) asks for its identity colour, computed from the stored genome rather
than read from a drawing:

```swift
let colour = try identityColourViaCore(
    genomeBytes: genomeBytes, type: "creature.knitted-toys", version: 1)
// colour.r, colour.g and colour.b: sRGB 8-bit channels.
```

Wild and the six newer types, which read the same 16,384-byte genome, give
wild's body colour for it, so the colour stays the same when an avatar's type
changes. Classic gives its body's base colour. The type, version and genome
length are checked, and refused with the same errors, as by
`renderTreeViaCore`. `vectors/identity-colour/pairs.json` lists the expected
colour for each corpus genome.

An app that draws a stored avatar on a tinted square asks for its
background colour, which `avatar_background_colour` writes to three bytes
the caller owns, as the identity colour call does:

```c
uint8_t r, g, b;
int32_t status = avatar_background_colour(genome, genome_len, "creature.wild",
                                          4, &r, &g, &b);
// On AVATAR_STATUS_OK, r, g and b are sRGB 8-bit channels. On any other
// status they are 0, and the app draws no background.
```

The background is a light tint whose hue follows the avatar's identity
colour, turned as genome bytes 16,000 and 16,001 pick. The
arguments, the checks and their order, and the statuses are those of
`avatar_identity_colour`: each output given is cleared first, a null
argument is refused, and then the type, version and genome length are
checked. Only the types `avatar_type_info` lists have a background.
`creature.classic` has none: the call returns
`AVATAR_STATUS_UNKNOWN_TYPE` for it at every version and genome length,
although the identity colour call accepts it, and an app draws no
background for it, as for any type it cannot draw.
`vectors/background-colour/pairs.json` lists both colours for each
corpus genome at every listed type and version, with rows that override
bytes 16,000 and 16,001 to reach every background.

AvatarKit wraps the call as `backgroundColourViaCore`, as it wraps the
identity colour call:

```swift
let background = try backgroundColourViaCore(
    genomeBytes: genomeBytes, type: "creature.wild", version: 4)
// background.r, background.g and background.b: sRGB 8-bit channels.
```

It throws the errors `identityColourViaCore` throws for the same row, and
`unsupportedType` for `creature.classic` at every version, which an app
takes as no background.

On a dark page the light background glares and a dark creature's identity
colour all but vanishes, so an app on a dark page asks for the dark versions
of both. `avatar_identity_colour_dark` and `avatar_background_colour_dark`
take the arguments of the light calls and check them in the same order, with
the same statuses; `creature.classic` has a dark identity colour and no dark
background. AvatarKit takes an `appearance` that defaults to `.light`:

```swift
let bubble = try identityColourViaCore(
    genomeBytes: genomeBytes, type: "creature.wild", version: 4, appearance: .dark)
let page = try backgroundColourViaCore(
    genomeBytes: genomeBytes, type: "creature.wild", version: 4, appearance: .dark)
```

Both are made from the light colours in OKLCH. The dark identity colour
keeps the hue, with lightness held to 0.72 to 0.82 and chroma to at most
0.13. The dark background is a deep tint, at lightness 0.27 and chroma
0.045, in the light background's hue; a dark creature, whose identity
colour's lightness is below 0.56, gets a lighter card in its own hue instead.
`vectors/dark-colours/pairs.json` lists the light and dark colours for the
rows of `vectors/background-colour/pairs.json` and the classic corpus
genomes.

An app that lets a person pick a creature type for a new avatar reads the
list from the core, so every app offers the same names in the same order and
writes the same version:

```swift
for info in avatarTypes() {
    // info.wire, such as "creature.wild", is the type to store; info.label,
    // such as "Wild", is the name to show; info.currentVersion is the version
    // to store with it; info.versions lists every version the core draws.
}
```

In C, `avatar_type_count` gives the number of types and `avatar_type_info`
fills an `AvatarTypeInfo` for each index, refusing an index past the last
with `AVATAR_STATUS_INVALID_ARGUMENT`. Its strings and version array are
static: they stay valid for the life of the process and are never freed.
`current_version` moves to a newer version only in a release after every app
can draw it: a version first ships in `versions`, and becomes
`current_version` in a later release. A reader must still draw every version
in `versions`. `creature.classic` is not listed, because it is no longer
offered, but it still draws.

`include/AvatarCore.h` specifies the C pointer/ownership contract and stable
status numbers. No caller memory is retained. Each successful tree or image
call returns an independent allocation, freed **once** by
`avatar_string_free` (trees) or `avatar_image_free` with the returned length
(images) rather than a foreign allocator; the identity and background colour
calls, light and dark, write three bytes the caller owns and allocate
nothing, and the type list hands out static data. There is no mutable
global state or thread affinity.

## Verification

`./scripts/check.sh` includes the crate through `cargo test --workspace` and
runs the Swift suite on macOS. The crate's own tests check the identity and
background colour calls against every row of
`vectors/background-colour/pairs.json`, with its overrides applied, and the
background call's refusals, and the four colour calls against every row of
`vectors/dark-colours/pairs.json`, with the dark calls' refusals matching
the light calls'. `EmbeddedCoreTests` compares every committed
classic and wild tree against the embedded core using complete
`RenderTree` equality, exercises error mapping, and makes concurrent calls.
`EmbeddedCoreImageTests` compares the core's image for every cell of the
golden image matrix in `vectors/image/` with its PNG, byte for byte, and
`AvatarImagePublicAPITests` calls the image API without `@testable`, as an app
does. `EmbeddedCoreIdentityColourTests` checks the identity colour against
every pair in `vectors/identity-colour/pairs.json` and its error mapping,
and `EmbeddedCoreDarkColourTests` checks rows of
`vectors/dark-colours/pairs.json` in both appearances.
`EmbeddedCoreTypeCatalogueTests` checks that `avatarTypes()` returns the
list `avatar::types` returns, and that each listed version draws while
others are refused.
The Linux Swift package decodes committed trees without importing AvatarCore;
the binary dependency is platform-conditional.
