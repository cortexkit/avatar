#!/usr/bin/env bash
# Print a sorted inventory of hashes of the shipped libraries and headers.
#
# Usage: xcframework-artifact-hashes.sh [FRAMEWORK [LIBRARY HEADER [--info-plist]]]
# With no arguments it lists AvatarCore.xcframework's libavatar_ffi.a and
# AvatarCore.h. AvatarStageCore.xcframework passes its own library and
# header, and --info-plist, which adds the framework's root Info.plist, so
# a changed slice mapping counts too. HEADER is a path under each slice's
# Headers folder, and the module map must sit beside it.
set -euo pipefail
framework=${1:-"$(dirname "$0")/../ports/swift/AvatarCore.xcframework"}
library=${2:-libavatar_ffi.a}
header=${3:-AvatarCore.h}
info_plist=${4:-}
if [[ -n $info_plist && $info_plist != --info-plist ]]; then
    echo "usage: xcframework-artifact-hashes.sh [FRAMEWORK [LIBRARY HEADER [--info-plist]]]" >&2
    exit 2
fi
name=$(basename "$framework")
module_map=$(dirname "Headers/$header")/module.modulemap
cd "$framework"

if [[ -n $info_plist ]]; then
    if [[ ! -f Info.plist || -L Info.plist ]]; then
        echo "$name is missing Info.plist" >&2
        exit 1
    fi
    shasum -a 256 Info.plist
fi
for slice in ios-arm64 ios-arm64-simulator macos-arm64; do
    for file in "$library" "Headers/$header" "$module_map"; do
        if [[ ! -f "$slice/$file" || -L "$slice/$file" ]]; then
            echo "$name is missing $slice/$file" >&2
            exit 1
        fi
    done
    shasum -a 256 "$slice/$library"
    find "$slice/Headers" -type f -print | LC_ALL=C sort | while IFS= read -r file; do
        shasum -a 256 "$file" || exit 1
    done
done
