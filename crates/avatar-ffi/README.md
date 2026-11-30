# Embedded AvatarCore

`avatar-ffi` is a static-library C boundary around the `avatar` crate's
versioned `render_tree_for` dispatch and canonical `serialize_tree_json`,
around `render_image`, which draws the same tree as a finished RGBA image, and
around `identity_colour`, the colour that identifies a stored avatar. It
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

`include/AvatarCore.h` specifies the C pointer/ownership contract and stable
status numbers. No caller memory is retained. Each successful tree or image
call returns an independent allocation, freed **once** by
`avatar_string_free` (trees) or `avatar_image_free` with the returned length
(images) rather than a foreign allocator; the identity colour call writes
three bytes the caller owns and allocates nothing. There is no mutable
global state or thread affinity.

## Verification

`./scripts/check.sh` includes the crate through `cargo test --workspace` and
runs the Swift suite on macOS. `EmbeddedCoreTests` compares every committed
classic and wild tree against the embedded core using complete
`RenderTree` equality, exercises error mapping, and makes concurrent calls.
`EmbeddedCoreImageTests` compares the core's image for every cell of the
golden image matrix in `vectors/image/` with its PNG, byte for byte, and
`AvatarImagePublicAPITests` calls the image API without `@testable`, as an app
does. `EmbeddedCoreIdentityColourTests` checks the identity colour against
every pair in `vectors/identity-colour/pairs.json` and its error mapping.
The Linux Swift package decodes committed trees without importing AvatarCore;
the binary dependency is platform-conditional.
