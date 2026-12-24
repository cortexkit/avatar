#!/usr/bin/env bash
# Builds ports/swift/AvatarStageCore.xcframework: the 3D stage's C boundary
# (crates/avatar-3d-ffi) as static libraries for ios-arm64,
# ios-arm64-simulator and macos-arm64. Only the app links it, through the
# AvatarStage Swift target; the notification extensions link only AvatarKit
# and its AvatarCore, so 3D and wgpu never reach them.
#
# It mirrors build-xcframework.sh, which builds AvatarCore: fat LTO,
# unwinding panics, remapped paths, archives stripped with a zero date, a
# sorted Info.plist, and hash files beside the framework that the gate
# compares (scripts/check-stage-xcframework.sh). It adds four steps:
#
# - Localizing. The app links this library and AvatarCore into one
#   executable. Both are Rust static libraries, and each carries its own
#   copy of the Rust standard library and runtime under the same global
#   symbol names, so linked together they would clash. Before stripping,
#   `ld -r` merges each archive into one object in which every global symbol
#   but _avatar_stage_* becomes local. AvatarCore is left as it is.
# - Checking the exports: each slice must define exactly the header's
#   avatar_stage_* functions as external symbols, nothing more or less.
# - Measuring. The growth of a minimal dead-stripped, stripped release
#   ios-arm64 executable that calls every avatar_stage_ function, over the
#   same executable without them, must stay at or under SIZE_LIMIT bytes.
#   The linker map of that executable linked against the unlocalized,
#   unstripped cargo archive gives an estimate of the shares of wgpu, its
#   core and hal crates, and naga, which is reported without a limit.
# - Linking with AvatarKit: a Swift executable importing AvatarKit and
#   AvatarStage, compiled from their sources, links against both frameworks
#   for ios-arm64 and macos-arm64 and calls into each; the macOS one runs.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD

# Above this the build fails. The design allows the stage 10 MB of an
# app's arm64 executable.
SIZE_LIMIT=10000000

[[ $(uname -s) == Darwin ]] || { echo "Xcode on macOS is required" >&2; exit 1; }
# Resolve Xcode independently of the shell: Git hooks can inherit a
# CommandLineTools SDKROOT that is incompatible with Xcode's compiler.
developer_dir=${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}
[[ -d $developer_dir ]] || developer_dir=$(xcode-select -p)
export DEVELOPER_DIR=$developer_dir
unset SDKROOT
xcodebuild -version
xcrun --sdk iphoneos --show-sdk-path
xcrun --sdk iphonesimulator --show-sdk-path

targets=(aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin)
# The version both libraries are built with, whatever this machine's default
# is. Changing it changes their source hashes.
RUSTUP_TOOLCHAIN=$(cat scripts/apple-libraries-rust-version)
export RUSTUP_TOOLCHAIN
installed=$(rustup target list --installed)
for target in "${targets[@]}"; do
    if [[ $'\n'"$installed"$'\n' != *$'\n'"$target"$'\n'* ]]; then
        echo "Missing Rust target; run: rustup target add $target" >&2
        exit 1
    fi
done

mkdir -p "$root/target"
scratch=$(mktemp -d "$root/target/stage-xcframework.XXXXXX")
# macOS /bin/bash 3.2 exits with status 0 through an EXIT trap when
# `set -eu` aborts on an unbound variable, so a build that stopped halfway
# would report success. Any exit before `finished=1` is a failure.
finished=0
cleanup() {
    local status=$?
    rm -rf "$scratch"
    if [[ $status -eq 0 && $finished -ne 1 ]]; then
        status=1
    fi
    exit "$status"
}
trap cleanup EXIT
# Keep unwinding enabled so the C boundary can turn panics into statuses.
export CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_PROFILE_RELEASE_PANIC=unwind
export IPHONEOS_DEPLOYMENT_TARGET=13.0
export MACOSX_DEPLOYMENT_TARGET=11.0
# Keep build-machine paths out of the shipped archives, exactly as
# build-xcframework.sh does; its comment explains each prefix.
cargo_home=${CARGO_HOME:-$HOME/.cargo}
rustup_home=${RUSTUP_HOME:-$(rustup show home)}
unset RUSTFLAGS
sep=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$root=/avatar$sep--remap-path-prefix=$cargo_home=/cargo$sep--remap-path-prefix=$rustup_home=/rustup"

header="$root/crates/avatar-3d-ffi/include/AvatarStage.h"
# The system libraries the stage calls into: Metal and Core Animation for
# drawing, Foundation and the Objective-C runtime that wgpu's Metal backend
# talks through, and Core Graphics for the layer's colour space. The
# AvatarStage target in Package.swift links the same list.
system_libraries=(-framework Metal -framework QuartzCore -framework CoreGraphics
    -framework Foundation -lobjc)

# The functions the header declares, and their Mach-O symbols, which are
# exactly the symbols the library may export.
grep -oE '\bavatar_stage_[a-z0-9_]+\(' "$header" | tr -d '(' | LC_ALL=C sort -u \
    > "$scratch/header-functions"
[[ -s $scratch/header-functions ]] || { echo "No avatar_stage_ functions in $header" >&2; exit 1; }
sed 's/^/_/' "$scratch/header-functions" > "$scratch/header-symbols"
# Everything else becomes local. The wildcard, rather than the header's
# list, keeps a stray exported function visible to the check below.
printf '_avatar_stage_*\n' > "$scratch/exported-symbols"

# The headers ship in a folder named after the module, not at the top of
# Headers as AvatarCore's do. Xcode copies every static library
# framework's headers into one include folder of the app's build, so two
# frameworks with a top-level module.modulemap fail the build with
# "Multiple commands produce .../include/module.modulemap".
headers="$scratch/headers"
mkdir -p "$headers/AvatarStageCore"
cp "$root/crates/avatar-3d-ffi/include/AvatarStage.h" \
    "$root/crates/avatar-3d-ffi/include/module.modulemap" "$headers/AvatarStageCore/"

# ld -r needs the platform of each slice and the minimum version its objects
# were built for: the deployment targets above, except on the arm64
# simulator, where rustc builds for iOS 14, the first with arm64 simulators.
platform_version() {
    case $1 in
        aarch64-apple-ios) echo "ios $IPHONEOS_DEPLOYMENT_TARGET $(xcrun --sdk iphoneos --show-sdk-version)" ;;
        aarch64-apple-ios-sim) echo "ios-simulator 14.0 $(xcrun --sdk iphonesimulator --show-sdk-version)" ;;
        aarch64-apple-darwin) echo "macos $MACOSX_DEPLOYMENT_TARGET $(xcrun --sdk macosx --show-sdk-version)" ;;
    esac
}

args=()
for target in "${targets[@]}"; do
    cargo build --locked --release -p avatar-3d-ffi --target "$target" \
        --target-dir "$root/target/avatar-stage-core"
    built="$root/target/avatar-stage-core/$target/release/libavatar_3d_ffi.a"
    mkdir -p "$scratch/$target"
    # One relocatable object holding every member, with only the
    # _avatar_stage_* symbols left global (see Localizing above).
    # shellcheck disable=SC2046
    xcrun ld -r -arch arm64 -platform_version $(platform_version "$target") \
        -exported_symbols_list "$scratch/exported-symbols" \
        -force_load "$built" -o "$scratch/$target/avatar_3d_ffi.o"
    # libtool and strip both write the time into the archive unless
    # ZERO_AR_DATE is set; with it, two builds of the same source match.
    ZERO_AR_DATE=1 xcrun libtool -static -o "$scratch/$target/localized.a" \
        "$scratch/$target/avatar_3d_ffi.o"
    archive="$scratch/$target/libavatar_3d_ffi.a"
    # As for AvatarCore: keep the external symbols the static linker needs
    # and drop debug and local symbols.
    ZERO_AR_DATE=1 xcrun strip -S -x -o "$archive" "$scratch/$target/localized.a"
    rm "$scratch/$target/avatar_3d_ffi.o" "$scratch/$target/localized.a"

    # Every defined external symbol, less the archive member headings and
    # blank lines nm prints between members.
    xcrun nm -gUj "$archive" | sed -e '/^$/d' -e '/:$/d' | LC_ALL=C sort -u \
        > "$scratch/$target/exports"
    if ! cmp -s "$scratch/header-symbols" "$scratch/$target/exports"; then
        echo "The $target library's external symbols differ from the header's functions" \
            "(< header only, > library only):" >&2
        diff "$scratch/header-symbols" "$scratch/$target/exports" >&2 || true
        exit 1
    fi
    echo "$target exports exactly the header's $(wc -l < "$scratch/header-functions" | tr -d ' ') avatar_stage_ functions"
    args+=(-library "$archive" -headers "$headers")
done
xcodebuild -create-xcframework "${args[@]}" -output "$scratch/AvatarStageCore.xcframework"
# xcodebuild lists the slices in Info.plist in a different order on each
# run; sort them, as build-xcframework.sh does, so an unchanged build
# leaves no diff.
python3 - "$scratch/AvatarStageCore.xcframework/Info.plist" <<'PY'
import plistlib, sys
path = sys.argv[1]
with open(path, "rb") as handle:
    plist = plistlib.load(handle)
plist["AvailableLibraries"].sort(key=lambda library: library["LibraryIdentifier"])
with open(path, "wb") as handle:
    plistlib.dump(plist, handle, sort_keys=True)
PY
framework="$scratch/AvatarStageCore.xcframework"

# Size: a minimal ios-arm64 executable calling every function, against the
# same executable without them. Both are dead-stripped and stripped as a
# release app is. The calls sit behind a test the compiler cannot decide,
# so the linker keeps everything they reach; the executable never runs.
measure="$scratch/size"
mkdir -p "$measure"
cat > "$measure/with.c" <<'C'
#include <stddef.h>
#include <stdint.h>
#include "AvatarStage.h"

static void call_every_function(void) {
    AvatarStageHandle *stage = NULL;
    AvatarCreatureSpec spec = {"key", NULL, 0, "creature.small-robots", 1};
    AvatarAnchor *anchors = NULL;
    AvatarEvent *events = NULL;
    AvatarFrameStats stats;
    AvatarMemoryReport report;
    AvatarPictureSquare square = {0.0, 0.0, 1.0};
    AvatarPictureMargins margins;
    uint8_t ready = 0;
    AvatarLayerSettings settings;
    char *key = NULL;
    uint8_t *pixels = NULL;
    size_t count = 0, len = 0;
    uint32_t width = 0, height = 0;
    avatar_stage_create_metal(NULL, 1, 1, 1.0, AVATAR_BACKGROUND_TRANSPARENT,
                              0, 0, 0, &stage);
    avatar_stage_create_offscreen(1, 1, 1.0, AVATAR_BACKGROUND_TRANSPARENT, 0,
                                  0, 0, AVATAR_ALPHA_STRAIGHT, &stage);
    avatar_stage_string_free(avatar_stage_last_error());
    avatar_stage_set_creatures(stage, &spec, 1);
    avatar_stage_set_state(stage, "key", "happy", NULL);
    avatar_stage_play(stage, "key", "hello");
    avatar_stage_settle(stage, "key", AVATAR_REST_ASLEEP, 0);
    avatar_stage_set_speaking(stage, "key", 0.5f);
    avatar_stage_set_view(stage, AVATAR_VIEW_PLAZA, NULL);
    avatar_stage_orbit(stage, 0.0, 0.0);
    avatar_stage_zoom(stage, 1.0);
    avatar_stage_set_picture(stage, &square);
    avatar_stage_picture_margins(stage, "key", &margins, &ready);
    avatar_stage_resize(stage, 1, 1, 1.0);
    avatar_stage_set_max_fps(stage, 0);
    avatar_stage_pause(stage);
    avatar_stage_resume(stage);
    avatar_stage_tap(stage, 0.0, 0.0, &key);
    avatar_stage_string_free(key);
    avatar_stage_anchors(stage, &anchors, &count);
    avatar_stage_anchors_free(anchors, count);
    avatar_stage_events(stage, &events, &count);
    avatar_stage_events_free(events, count);
    avatar_stage_frame_stats(stage, &stats);
    avatar_stage_memory_report(stage, &report);
    avatar_stage_layer_settings(stage, &settings);
    avatar_stage_render(stage, 0.0);
    avatar_stage_render_image(stage, 0.0, &pixels, &len, &width, &height);
    avatar_stage_image_free(pixels, len);
    avatar_stage_destroy(stage);
}

int main(int argc, char **argv) {
    (void)argv;
    if (argc > 1000) {
        call_every_function();
    }
    return 0;
}
C
cat > "$measure/without.c" <<'C'
int main(int argc, char **argv) {
    (void)argc;
    (void)argv;
    return 0;
}
C
# The measured executable must call every function the header declares,
# also after the header gains one.
grep -oE '\bavatar_stage_[a-z0-9_]+\(' "$measure/with.c" | tr -d '(' | LC_ALL=C sort -u \
    > "$measure/called"
if ! cmp -s "$scratch/header-functions" "$measure/called"; then
    echo "The size executable does not call every header function (< header only, > called only):" >&2
    diff "$scratch/header-functions" "$measure/called" >&2 || true
    exit 1
fi
ios_cc=(xcrun --sdk iphoneos clang -arch arm64 "-mios-version-min=$IPHONEOS_DEPLOYMENT_TARGET" -Os)
"${ios_cc[@]}" -I "$headers/AvatarStageCore" "$measure/with.c" "$framework/ios-arm64/libavatar_3d_ffi.a" \
    "${system_libraries[@]}" -Wl,-dead_strip -o "$measure/with"
"${ios_cc[@]}" "$measure/without.c" -Wl,-dead_strip -o "$measure/without"
xcrun strip "$measure/with"
xcrun strip "$measure/without"
with_bytes=$(stat -f %z "$measure/with")
without_bytes=$(stat -f %z "$measure/without")
growth=$((with_bytes - without_bytes))
for slice in ios-arm64 ios-arm64-simulator macos-arm64; do
    echo "Shipped $slice archive: $(stat -f %z "$framework/$slice/libavatar_3d_ffi.a") bytes"
done
echo "ios-arm64 executable growth: $growth bytes ($with_bytes with the stage, $without_bytes without; limit $SIZE_LIMIT)"

# The attribution estimate: the same executable linked against the cargo
# archive as built (same LTO, nothing localized or stripped), whose linker
# map names every symbol it kept with its size and the file it came from.
"${ios_cc[@]}" -I "$headers/AvatarStageCore" "$measure/with.c" \
    "$root/target/avatar-stage-core/aarch64-apple-ios/release/libavatar_3d_ffi.a" \
    "${system_libraries[@]}" -Wl,-dead_strip "-Wl,-map,$measure/map.txt" -o "$measure/with-map"
python3 - "$measure/map.txt" "$growth" <<'PY'
import collections, re, sys

map_path, growth = sys.argv[1], int(sys.argv[2])
NAMED = ("wgpu", "wgpu_core", "wgpu_hal", "naga")
LEGACY_ESCAPES = {"$LT$": "<", "$GT$": ">", "$RF$": "&", "$BP$": "*", "$C$": ",",
                  "$u20$": " ", "$u5b$": "[", "$u5d$": "]", "$u7b$": "{", "$u7d$": "}",
                  "$u3b$": ";", "$u7e$": "~", "$u27$": "'", "$u22$": '"', "$SP$": "@"}


def crate_of(name):
    """The crate a Rust symbol's demangled path starts with, or None."""
    if name.startswith("FDE for: "):
        name = name[len("FDE for: "):]
    # Mach-O adds one underscore to every C-level name.
    if name.startswith("_"):
        name = name[1:]
    if name.startswith("_ZN"):
        # Legacy mangling: the first length-prefixed identifier is the
        # crate, or an impl's "<Type as Trait>", led by the type's path.
        match = re.match(r"_ZN(\d+)", name)
        if not match:
            return None
        ident = name[match.end():match.end() + int(match.group(1))]
        if ident.startswith("_$"):
            ident = ident[1:]
        for escape, text in LEGACY_ESCAPES.items():
            ident = ident.replace(escape, text)
        ident = re.sub(r"^(?:[<&*\[( ]|const |mut |dyn )+", "", ident.replace("..", "::"))
        crate = re.match(r"[A-Za-z_][A-Za-z0-9_]*", ident)
        return crate.group(0) if crate else None
    if name.startswith("_R"):
        # v0 mangling: the first crate root, C[s<disambiguator>_]<len><name>.
        for match in re.finditer(r"C(?:s[0-9A-Za-z]*_)?(\d+)", name):
            ident = name[match.end():match.end() + int(match.group(1))]
            if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", ident):
                return ident
    return None


# The map lists the object files, then the sections, then each symbol kept
# with its address, size and the index of the file it came from.
section, from_stage, by_crate = None, set(), collections.Counter()
with open(map_path, errors="replace") as handle:
    for line in handle:
        header = re.match(r"# (Object files|Sections|Symbols|Dead Stripped Symbols):", line)
        if header:
            section = header.group(1)
        elif section == "Object files":
            match = re.match(r"\[\s*(\d+)\]\s+(.*)$", line)
            if match and "libavatar_3d_ffi.a(" in match.group(2):
                from_stage.add(int(match.group(1)))
        elif section == "Symbols":
            match = re.match(r"0x[0-9A-Fa-f]+\s+0x([0-9A-Fa-f]+)\s+\[\s*(\d+)\]\s+(.*)$", line)
            if match and int(match.group(2)) in from_stage:
                by_crate[crate_of(match.group(3))] += int(match.group(1), 16)
counted = sum(by_crate.values())
if not counted:
    sys.exit("the linker map holds no bytes from libavatar_3d_ffi.a")
others = [(crate, size) for crate, size in by_crate.most_common()
          if crate is not None and crate not in NAMED]
rows = [(crate, by_crate[crate]) for crate in NAMED]
rows.append(("other Rust crates", sum(size for _, size in others)))
rows.append(("no attributable symbol", by_crate[None]))
print("Estimated shares of the stage's bytes, by the crate each symbol's demangled")
print("path starts with, from the linker map of an unstripped build (%d bytes of" % counted)
print("sections from the library; the measured growth above is %d bytes):" % growth)
for label, size in rows:
    print("  %-24s %10d bytes  %5.1f%%" % (label, size, 100.0 * size / counted))
print("Largest other crates: " + ", ".join("%s %d" % row for row in others[:6]))
PY
if [[ $growth -gt $SIZE_LIMIT ]]; then
    echo "The stage adds $growth bytes to an ios-arm64 executable, over the limit of $SIZE_LIMIT" >&2
    exit 1
fi

# Linking with AvatarKit: the app links both libraries into one executable,
# so build one the way SwiftPM would, from AvatarKit's and AvatarStage's
# sources, for the phone and for macOS. Duplicate symbols would fail here.
cat > "$scratch/main.swift" <<'SWIFT'
import AvatarKit
import AvatarStage

// One call into each library. Drawing a 2D tree needs no GPU; making a
// stage does, so where there is none the error is printed instead.
let tree = try renderTreeViaCore(
    genomeBytes: [UInt8](repeating: 0, count: 1024), type: classicAvatarType, version: 2,
    mood: .neutral)
print("AvatarKit: drew a tree of \(tree.primitives.count) primitives")
do {
    let stage = try Stage(
        offscreenWidthPx: 64, heightPx: 64, scale: 1, background: .transparent,
        alpha: .straight)
    _ = stage
    print("AvatarStage: made an offscreen stage")
} catch {
    print("AvatarStage: no stage: \(error)")
}
SWIFT
kit_sources=()
while IFS= read -r file; do kit_sources+=("$file"); done \
    < <(find "$root/ports/swift/Sources/AvatarKit" -name '*.swift' | LC_ALL=C sort)
stage_sources=()
while IFS= read -r file; do stage_sources+=("$file"); done \
    < <(find "$root/ports/swift/Sources/AvatarStage" -name '*.swift' | LC_ALL=C sort)
link_check() {
    local sdk=$1 triple=$2 slice=$3
    local out="$scratch/link-$slice"
    local core="$root/ports/swift/AvatarCore.xcframework/$slice"
    local stage="$framework/$slice"
    local swiftc=(xcrun --sdk "$sdk" swiftc -target "$triple")
    mkdir -p "$out"
    "${swiftc[@]}" -parse-as-library -wmo -module-name AvatarKit -I "$core/Headers" \
        -emit-module -emit-module-path "$out/AvatarKit.swiftmodule" -c -o "$out/AvatarKit.o" \
        "${kit_sources[@]}"
    "${swiftc[@]}" -parse-as-library -wmo -module-name AvatarStage -I "$out" -I "$core/Headers" \
        -I "$stage/Headers" \
        -emit-module -emit-module-path "$out/AvatarStage.swiftmodule" -c -o "$out/AvatarStage.o" \
        "${stage_sources[@]}"
    "${swiftc[@]}" -I "$out" -I "$core/Headers" -I "$stage/Headers" "$scratch/main.swift" \
        "$out/AvatarKit.o" "$out/AvatarStage.o" "$core/libavatar_ffi.a" \
        "$stage/libavatar_3d_ffi.a" "${system_libraries[@]}" -o "$out/link-check"
    echo "AvatarKit and AvatarStage link together for $slice"
}
link_check iphoneos "arm64-apple-ios$IPHONEOS_DEPLOYMENT_TARGET" ios-arm64
link_check macosx "arm64-apple-macosx$MACOSX_DEPLOYMENT_TARGET" macos-arm64
"$scratch/link-macos-arm64/link-check"

# Record the build inputs and the resulting libraries, headers and
# Info.plist so the gate can spot a changed source or a stale slice without
# rebuilding the framework.
bash "$root/scripts/xcframework-source-hash.sh" avatar-3d-ffi scripts/build-stage-xcframework.sh \
    > "$scratch/source-hash"
bash "$root/scripts/xcframework-artifact-hashes.sh" "$framework" libavatar_3d_ffi.a \
    AvatarStageCore/AvatarStage.h --info-plist > "$scratch/artifact-hashes"
output="$root/ports/swift/AvatarStageCore.xcframework"
rm -rf "$output"
mv "$framework" "$output"
mv "$scratch/source-hash" "$root/ports/swift/AvatarStageCore.source-hash"
mv "$scratch/artifact-hashes" "$root/ports/swift/AvatarStageCore.artifact-hashes"
echo "Built static-library xcframework: $output"
du -sh "$output"
finished=1
