#!/usr/bin/env bash
# Check both the source revision and the actual embedded artifacts of the
# 3D stage's library, as check-xcframework.sh does for AvatarCore.
set -euo pipefail
cd "$(dirname "$0")/.."

expected_source=$(cat ports/swift/AvatarStageCore.source-hash)
actual_source=$(bash scripts/xcframework-source-hash.sh avatar-3d-ffi scripts/build-stage-xcframework.sh)
expected_artifacts=$(cat ports/swift/AvatarStageCore.artifact-hashes)
actual_artifacts=$(bash scripts/xcframework-artifact-hashes.sh ports/swift/AvatarStageCore.xcframework \
    libavatar_3d_ffi.a AvatarStageCore/AvatarStage.h --info-plist)
if [[ -z $actual_source || $expected_source != "$actual_source" ||
      -z $actual_artifacts || $expected_artifacts != "$actual_artifacts" ]]; then
    echo "AvatarStageCore.xcframework is stale: rebuild with scripts/build-stage-xcframework.sh" >&2
    exit 1
fi
