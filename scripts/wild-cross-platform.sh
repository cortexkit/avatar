#!/usr/bin/env bash
# Run separately from check.sh: both Linux architectures need a container host.
#
#   scripts/wild-cross-platform.sh
#       Mint every type's corpus trees, wild's 87, each newer type's 72, and
#       30 each for folded paper and abstract, natively on macOS and in Linux
#       arm64 and x86_64 containers, and compare them byte for byte, one type
#       at a time: each platform's trees with the macOS mint, and the macOS mint with
#       the type's committed trees. Trees must be identical everywhere.
#   scripts/wild-cross-platform.sh image [WINDOWS_HASHES [WINDOWS_DUMP]]
#       Draw every golden image in vectors/image on the same three platforms
#       with the image-hashes example, and compare the SHA-256 of each
#       image's RGBA pixels with its golden. Where a hash differs, the
#       platform's dumped image is measured against the golden, and passes
#       if no channel is more than 8/255 off on at most max(1, 0.1%) of its
#       pixels (scripts/wild-port/compare_images.py). Images, unlike trees,
#       may differ slightly between platforms, because the rasterizer calls
#       the platform's maths library. The report counts, for each platform,
#       the images identical to their golden and those only within the
#       tolerance.
#
#       Windows has no container here, so a Windows x86_64 machine runs the
#       example by hand from a checkout of the same commit:
#           cargo run --locked -p cortexkit-avatar --example image-hashes -- --dump DIR > HASHES
#       Pass HASHES, and DIR if it was written, to compare Windows in the
#       same run. Without them the run reports Windows as unmeasured.
#   scripts/wild-cross-platform.sh robots-3d
#       Run the 3D robots' pins example (crates/avatar-3d, robot_pins) on
#       the same three platforms. Each prints the labelled SHA-256 digests
#       of the robots' rest meshes and of their poses in the motion scripts,
#       then the exact bits of each robot's stage camera, then the digests
#       of their poses in the rest scripts and the bits of each settle time,
#       then the digests of their poses in the speaking script and the bits
#       of its settle times; the output must be identical on every platform
#       and equal to the committed vectors/robots-3d/digests.tsv, poses.tsv,
#       cameras.tsv, rests.tsv and speech.tsv, in that order. The digests
#       leave out texture pixels, which come from the rasterizer, so they
#       are exact everywhere.
#   scripts/wild-cross-platform.sh wild-3d
#       Run the 3D Wild pins example (crates/avatar-3d, wild_pins) on the
#       same three platforms. Each prints the grid cell size, then the
#       labelled SHA-256 digests of the inflated bodies and limb tubes of
#       the Wild corpus genomes and probe genomes 0 to 63, then for each of
#       those genomes the digests of its untextured version 3 Wild model's
#       mesh and of its skeleton and anchors, and its triangle count, then
#       the digests of the Wild corpus creatures' poses in every mood and
#       motion script; the output must be identical on every platform and
#       equal to the committed vectors/wild-3d/meshes.tsv, models.tsv and
#       poses.tsv, in that order.
#   scripts/wild-cross-platform.sh wild-plus-3d
#       Run the 3D Wild++ pins example (crates/avatar-3d, wild_plus_pins) on
#       the same three platforms. Each prints the labelled SHA-256 digests
#       of every part's rest mesh, with its triangle count, of the Wild++
#       corpus rows at their own versions and of probe genomes 0 to 63 at
#       version 1 and at version 2 with bit 0 of byte 16,002 set, all built
#       without textures, then for each of those models the digests of its
#       mesh, of its skeleton, anchors and layout parts and of its
#       materials, its triangle count and its number of parts, then the
#       digests of the corpus rows' poses at version 1 in every mood and
#       motion script; the output must be identical on every platform and
#       equal to the committed vectors/wild-plus-3d/meshes.tsv, models.tsv
#       and poses.tsv, in that order.
#
#       The mode leaves out the Wild++ reference frames in
#       vectors/wild-plus-3d-frames/. They are drawn on lavapipe, not
#       pinned, and a frame drawn elsewhere is held to the tolerance their
#       README states, so they are checked on a Linux host with lavapipe by
#       the ignored GPU test that README names:
#           cargo test -p cortexkit-avatar-3d-stage --test gpu \
#               wild_plus_frames::the_wild_plus_reference_frames_match_lavapipe \
#               -- --exact --ignored --nocapture
#   scripts/wild-cross-platform.sh pixel-critters-3d
#       Run the 3D Pixel critters pins example (crates/avatar-3d,
#       pixel_critters_pins) on the same three platforms. Each prints the
#       labelled SHA-256 digests of every part's rest mesh, with its
#       triangle count, of the Pixel critters corpus rows at their own
#       versions, of probe genomes 0 to 63 at version 1 and at version 2
#       with bit 0 of byte 16,002 set, and of the frog-eyed and stalk-eyed
#       fixtures at version 2 with the bit set, all built without textures,
#       then for each of those models the digests of its mesh, of its
#       skeleton, anchors, grounded parts and grid parts and of its
#       materials with their flat colours, its triangle count and its
#       number of parts, then the digests of the corpus rows' poses at
#       version 1 in every mood and motion script; the output must be
#       identical on every platform and equal to the committed
#       vectors/pixel-critters-3d/meshes.tsv, models.tsv and poses.tsv, in
#       that order.
#
#       The mode leaves out the Pixel critters reference frames in
#       vectors/pixel-critters-3d-frames/. They are drawn on lavapipe, not
#       pinned, and a frame drawn elsewhere is held to the tolerance their
#       README states, so they are checked on a Linux host with lavapipe by
#       the ignored GPU test that README names:
#           cargo test -p cortexkit-avatar-3d-stage --test gpu \
#               pixel_critters_frames::the_pixel_critters_reference_frames_match_lavapipe \
#               -- --exact --ignored --nocapture
#   scripts/wild-cross-platform.sh sprouts-3d
#       Run the 3D Sprouts pins example (crates/avatar-3d, sprouts_pins) on
#       the same three platforms. Each prints the labelled SHA-256 digests
#       of every part's rest mesh, with its triangle count, of the Sprouts
#       corpus rows at their own versions and of probe genomes 0 to 63 at
#       version 1 and at version 2 with bit 0 of byte 16,002 set, all built
#       without textures, then for each of those models the digests of its
#       mesh, of its skeleton, anchors and part sources and of its
#       materials, its triangle count and its number of parts, then the
#       digests of the corpus rows' poses at version 1 in every mood and
#       motion script at its pinned times; the output must be identical on
#       every platform and equal to the committed
#       vectors/sprouts-3d/meshes.tsv, models.tsv and poses.tsv, in that
#       order.
#
#       The mode leaves out the Sprouts reference frames in
#       vectors/sprouts-3d-frames/. They are drawn on lavapipe, not pinned,
#       and a frame drawn elsewhere is held to the tolerance their README
#       states, so they are checked on a Linux host with lavapipe by the
#       ignored GPU test that README names:
#           cargo test -p cortexkit-avatar-3d-stage --test gpu \
#               sprouts_frames::the_sprouts_reference_frames_match_lavapipe \
#               -- --exact --ignored --nocapture
#   scripts/wild-cross-platform.sh knitted-toys-3d
#       Run the 3D Knitted toys pins example (crates/avatar-3d,
#       knitted_toys_pins) on the same three platforms. Each prints the
#       labelled SHA-256 digests of every part's rest mesh, knit
#       coordinates included, with its triangle count, of the Knitted toys
#       corpus rows at their own versions and of probe genomes 0 to 63 at
#       version 1 and at version 2 with bit 0 of byte 16,002 set, all built
#       without textures, then for each of those models the digests of its
#       mesh, of its skeleton, anchors and part sources and of its
#       materials with their yarns, its triangle count and its number of
#       parts, then the digests of the corpus rows' poses at version 1 in
#       every mood and motion script at its pinned times; the output must be
#       identical on every platform and equal to the committed
#       vectors/knitted-toys-3d/meshes.tsv, models.tsv and poses.tsv, in
#       that order.
#
#       The mode leaves out the Knitted toys reference frames in
#       vectors/knitted-toys-3d-frames/. They are drawn on lavapipe, not
#       pinned, and a frame drawn elsewhere is held to the tolerance their
#       README states, so they are checked on a Linux host with lavapipe by
#       the ignored GPU test that README names:
#           cargo test -p cortexkit-avatar-3d-stage --test gpu \
#               knitted_toys_frames::the_knitted_toys_reference_frames_match_lavapipe \
#               -- --exact --ignored --nocapture
set -euo pipefail
usage() {
    echo "usage: $0 [image [WINDOWS_HASHES [WINDOWS_DUMP]] | robots-3d | wild-3d | wild-plus-3d | pixel-critters-3d | sprouts-3d | knitted-toys-3d]" >&2
    exit 2
}
mode=${1:-trees}
windows_hashes=
windows_dump=
case $mode:$# in
    trees:0 | image:1 | robots-3d:1 | wild-3d:1 | wild-plus-3d:1 | pixel-critters-3d:1 | sprouts-3d:1 | knitted-toys-3d:1) ;;
    image:2 | image:3)
        # Resolve the paths before changing directory, so relative ones work.
        [[ -f $2 ]] || { echo "No such file: $2" >&2; exit 2; }
        windows_hashes="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
        if [[ $# -eq 3 ]]; then
            [[ -d $3 ]] || { echo "No such directory: $3" >&2; exit 2; }
            windows_dump=$(cd "$3" && pwd)
        fi
        ;;
    *) usage ;;
esac
cd "$(dirname "$0")/.."
root=$PWD
[[ $(uname -s) == Darwin ]] || { echo "The reference run must be native macOS" >&2; exit 1; }
command -v docker >/dev/null
command -v python3 >/dev/null
# Evidence goes under the git-ignored .cortexkit/, one directory per run.
logs="$root/.cortexkit/internal-docs/cross-platform"
mkdir -p "$logs"
run=$(mktemp -d "$logs/cross-platform.XXXXXX")
exec > >(tee "$run/output.log") 2>&1
echo "Evidence directory: $run"
git rev-parse HEAD
# The containers build a snapshot of the committed tree, not the live
# checkout: a bind mount of files git has just rewritten was seen serving
# them cut short ("pub mo" for "pub mod motion;"), and the check is about
# the commit anyway. The snapshot is removed when the script exits.
src="$run/src"
mkdir "$src"
trap 'rm -rf "$src"' EXIT
git archive HEAD | tar -x -C "$src"
uname -sm
rustc --version --verbose
[[ $(rustc --version) == 'rustc 1.99.'* ]] || { echo "Use Rust 1.99 for the reference mint"; exit 1; }
docker version
# The mint links against debug/deps inside CARGO_TARGET_DIR. A Cargo build-dir
# setting moves deps elsewhere, so clear it to keep that layout.
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS RUSTC_WRAPPER CARGO_BUILD_RUSTC_WRAPPER CARGO_BUILD_BUILD_DIR
export CARGO_INCREMENTAL=0
# One build directory shared by every run: cargo rebuilds what changed. A
# directory per run left a full debug build behind on every run.
CARGO_TARGET_DIR="$root/target/wild-cross-platform"
export CARGO_TARGET_DIR

if [[ $mode == robots-3d || $mode == wild-3d || $mode == wild-plus-3d ||
    $mode == pixel-critters-3d || $mode == sprouts-3d || $mode == knitted-toys-3d ]]; then
    # Each example writes every pins file's lines to standard output and
    # its statistics to standard error: for robot_pins, rest meshes, poses,
    # cameras, then rest poses, and each robot's triangle count and texture
    # bytes; for wild_pins, the grid cell size, the mesh digests, the model
    # digests and the pose digests, and each body's and its tubes' triangle
    # counts; for wild_plus_pins, pixel_critters_pins, sprouts_pins and
    # knitted_toys_pins, the mesh digests, the model digests and the pose
    # digests, and each model's triangle and part counts.
    if [[ $mode == robots-3d ]]; then
        example=robot_pins
        pins=(vectors/robots-3d/digests.tsv vectors/robots-3d/poses.tsv vectors/robots-3d/cameras.tsv
            vectors/robots-3d/rests.tsv vectors/robots-3d/speech.tsv)
        what="3D robot"
    elif [[ $mode == wild-3d ]]; then
        example=wild_pins
        pins=(vectors/wild-3d/meshes.tsv vectors/wild-3d/models.tsv vectors/wild-3d/poses.tsv)
        what="3D Wild"
    elif [[ $mode == wild-plus-3d ]]; then
        example=wild_plus_pins
        pins=(vectors/wild-plus-3d/meshes.tsv vectors/wild-plus-3d/models.tsv
            vectors/wild-plus-3d/poses.tsv)
        what="3D Wild++"
    elif [[ $mode == pixel-critters-3d ]]; then
        example=pixel_critters_pins
        pins=(vectors/pixel-critters-3d/meshes.tsv vectors/pixel-critters-3d/models.tsv
            vectors/pixel-critters-3d/poses.tsv)
        what="3D Pixel critters"
    elif [[ $mode == sprouts-3d ]]; then
        example=sprouts_pins
        pins=(vectors/sprouts-3d/meshes.tsv vectors/sprouts-3d/models.tsv
            vectors/sprouts-3d/poses.tsv)
        what="3D Sprouts"
    else
        example=knitted_toys_pins
        pins=(vectors/knitted-toys-3d/meshes.tsv vectors/knitted-toys-3d/models.tsv
            vectors/knitted-toys-3d/poses.tsv)
        what="3D Knitted toys"
    fi
    host="macos-$(uname -m)"
    mkdir "$run/$host"
    cargo run --locked -j 4 -p cortexkit-avatar-3d --example "$example" \
        >"$run/$host/$mode.tsv" 2>"$run/$host/$mode.stats"
    for arch in arm64 amd64; do
        mkdir "$run/linux-$arch"
        # Source is read-only. Cargo artifacts live only in the container's
        # /tmp; /out is the sole writable host mount.
        docker run --rm --platform "linux/$arch" --cpus 4 --memory 14g \
            --mount "type=bind,source=$src,target=/src,readonly" \
            --mount "type=bind,source=$run/linux-$arch,target=/out" \
            -e CARGO_TARGET_DIR="/tmp/$mode-target" -e CARGO_INCREMENTAL=0 \
            rust:1.99 bash -euc '
                echo "Container architecture: $(uname -m)"
                case "$1:$(uname -m)" in arm64:aarch64|amd64:x86_64) ;; *) exit 1 ;; esac
                rustc --version --verbose
                cargo run --manifest-path /src/Cargo.toml --locked -j 4 -p cortexkit-avatar-3d \
                    --example "$2" >"/out/$3.tsv" 2>"/out/$3.stats"
            ' bash "$arch" "$example" "$mode"
    done
    cat "${pins[@]}" | grep -v '^#' >"$run/committed.tsv"
    status=0
    for platform in "$host" linux-arm64 linux-amd64; do
        if cmp -s "$run/committed.tsv" "$run/$platform/$mode.tsv"; then
            echo "$platform: $(wc -l <"$run/$platform/$mode.tsv" | tr -d ' ') lines identical to the committed pins"
        else
            echo "$platform: DIFFERS from the committed pins:"
            diff "$run/committed.tsv" "$run/$platform/$mode.tsv" || true
            status=1
        fi
    done
    if [[ $status -ne 0 ]]; then
        echo "Cross-platform $what digest comparison FAILED; full log: $run/output.log"
        exit 1
    fi
    echo "Cross-platform $what digest comparison passed; full log: $run/output.log"
    exit 0
fi

if [[ $mode == image ]]; then
    # The producer draws each case in vectors/image/manifest.json with
    # avatar::render_image and prints the SHA-256 of its RGBA pixels. --dump
    # also writes every image as a PNG, so a differing hash can be measured
    # against its golden.
    host="macos-$(uname -m)"
    mkdir "$run/$host"
    cargo run --locked -j 4 -p cortexkit-avatar --example image-hashes -- \
        --dump "$run/$host/dump" >"$run/$host/image.sha256"
    for arch in arm64 x86_64; do
        mkdir "$run/linux-$arch"
        # Source is read-only. Cargo artifacts live only in the container's
        # /tmp; /out is the sole writable host mount.
        docker run --rm --platform "linux/${arch/x86_64/amd64}" --cpus 4 --memory 14g \
            --mount "type=bind,source=$src,target=/src,readonly" \
            --mount "type=bind,source=$run/linux-$arch,target=/out" \
            -e CARGO_TARGET_DIR=/tmp/image-target -e CARGO_INCREMENTAL=0 \
            rust:1.99 bash -euc '
                echo "Container architecture: $(uname -m)"
                case "$1:$(uname -m)" in arm64:aarch64|x86_64:x86_64) ;; *) exit 1 ;; esac
                rustc --version --verbose
                cargo run --manifest-path /src/Cargo.toml --locked -j 4 -p cortexkit-avatar \
                    --example image-hashes -- --dump /out/dump >/out/image.sha256
            ' bash "$arch"
    done
    runs=("$host" "$run/$host/image.sha256" "$run/$host/dump")
    for arch in arm64 x86_64; do
        runs+=("linux-$arch" "$run/linux-$arch/image.sha256" "$run/linux-$arch/dump")
    done
    if [[ -n $windows_hashes ]]; then
        # compare_images.py takes - for a producer run without --dump.
        runs+=(windows-x86_64 "$windows_hashes" "${windows_dump:--}")
    fi
    status=0
    python3 scripts/wild-port/compare_images.py "$root" "${runs[@]}" || status=$?
    echo "Platforms compared: $host, linux-arm64, linux-x86_64${windows_hashes:+, windows-x86_64}"
    [[ -n $windows_hashes ]] || echo "windows-x86_64: unmeasured (no Windows producer output was given)"
    if [[ $status -ne 0 ]]; then
        echo "Cross-platform image comparison FAILED; dumps kept as evidence; full log: $run/output.log"
        exit "$status"
    fi
    # Each dump holds tens of megabytes of uncompressed PNGs. Once every
    # platform passes, the report above already gives each image that
    # differs from its golden, with its largest channel difference and the
    # number of pixels that differ.
    rm -r "$run/$host/dump" "$run/linux-arm64/dump" "$run/linux-x86_64/dump"
    echo "Cross-platform image comparison passed; full log: $run/output.log"
    exit 0
fi

# The mint renders through the avatar crate, the one a Rust host depends on.
# Its library is named avatar, so cargo writes libavatar.rlib. It writes one
# directory per type, because the corpora share file names.
cargo build --locked -j 4 -p cortexkit-avatar --lib
rustc --edition=2021 scripts/wild-port/mint.rs \
    --extern "avatar=$CARGO_TARGET_DIR/debug/libavatar.rlib" \
    -L "dependency=$CARGO_TARGET_DIR/debug/deps" -o "$CARGO_TARGET_DIR/wild-mint"
"$CARGO_TARGET_DIR/wild-mint" "$root" "$run/macos"
for arch in arm64 amd64; do
    mkdir "$run/linux-$arch"
    # Source is read-only. Cargo artifacts live only in the container's /tmp;
    # /out is the sole writable host mount and contains only this run's output.
    docker run --rm --platform "linux/$arch" --cpus 4 --memory 14g \
        --mount "type=bind,source=$src,target=/src,readonly" \
        --mount "type=bind,source=$run/linux-$arch,target=/out" \
        -e CARGO_TARGET_DIR=/tmp/wild-target -e CARGO_INCREMENTAL=0 \
        rust:1.99 bash -euc '
            echo "Container architecture: $(uname -m)"
            case "$1:$(uname -m)" in arm64:aarch64|amd64:x86_64) ;; *) exit 1 ;; esac
            rustc --version --verbose
            cargo build --manifest-path /src/Cargo.toml --locked -j 4 -p cortexkit-avatar --lib
            rustc --edition=2021 /src/scripts/wild-port/mint.rs \
                --extern avatar=/tmp/wild-target/debug/libavatar.rlib \
                -L dependency=/tmp/wild-target/debug/deps -o /tmp/wild-mint
            /tmp/wild-mint /src /out/trees
        ' bash "$arch"
done
python3 scripts/wild-port/compare.py platforms "$root" \
    "$run/macos" "$run/linux-arm64/trees" "$run/linux-amd64/trees"
echo "Cross-platform tree comparison passed; full log: $run/output.log"
