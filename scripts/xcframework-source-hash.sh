#!/usr/bin/env bash
# Prints one hash over everything that determines the committed
# AvatarCore.xcframework, so a stale binary can be detected without
# rebuilding it.
#
# Usage: xcframework-source-hash.sh [PACKAGE BUILD_SCRIPT]
# With no arguments it hashes AvatarCore's inputs: the avatar-ffi package
# and scripts/build-xcframework.sh. AvatarStageCore.xcframework passes its
# own, avatar-3d-ffi and scripts/build-stage-xcframework.sh.
#
# Why this exists: the binary is committed, and a phone runs whatever it
# contains. Change the Rust source and forget to rebuild, and every Rust
# and Swift test still passes, because they build the source rather than
# the binary. For a creature type only Rust can build, nothing else would
# notice. build-xcframework.sh records this hash beside the binary, and
# check.sh refuses when the two disagree.
#
# Inputs: every file of every crate the core links (source, manifests, C
# headers, and any data file a crate embeds with include_str! or
# include_bytes!), the workspace manifest and lockfile, the build script, and
# the compiler version the build scripts use, read from
# apple-libraries-rust-version, so the hash is the same whatever Rust the
# machine that checks it has. File CONTENT is hashed rather than git object ids, so
# an uncommitted edit counts too.
set -euo pipefail
cd "$(dirname "$0")/.."

package=${1:-avatar-ffi}
build_script=${2:-scripts/build-xcframework.sh}
[[ -f $build_script ]] || { echo "No build script $build_script" >&2; exit 1; }

# The crates a framework links are its package and every workspace crate it
# reaches through path dependencies of normal or build kind, read from the
# workspace manifests rather than listed here, so a crate added to a
# framework is hashed without editing this script. Dev-dependencies never reach the
# binary, and a crate outside the closure, such as avatar-export, cannot
# change it. --no-deps reads only the workspace manifests, so it needs no
# registry index or network. The crates are printed relative to the
# repository root: the hashed file names must not depend on where the
# checkout lives, or two checkouts of the same source would disagree.
linked_crates=$(cargo metadata --no-deps --locked --offline --format-version 1 | python3 -c '
import json, os, sys

root_package = sys.argv[1]
metadata = json.load(sys.stdin)
root = os.path.realpath(metadata["workspace_root"])
packages = {
    os.path.realpath(os.path.dirname(package["manifest_path"])): package
    for package in metadata["packages"]
}
pending = [path for path, package in packages.items() if package["name"] == root_package]
if len(pending) != 1:
    sys.exit("%s is not a workspace member" % root_package)
linked = set()
while pending:
    path = pending.pop()
    if path in linked:
        continue
    linked.add(path)
    for dependency in packages[path]["dependencies"]:
        if dependency["kind"] not in (None, "build") or dependency.get("path") is None:
            continue
        target = os.path.realpath(dependency["path"])
        if target not in packages:
            sys.exit("%s depends on %s, which is not a workspace member"
                     % (packages[path]["name"], dependency["name"]))
        pending.append(target)
for name in sorted(os.path.relpath(path, root) for path in linked):
    if name == ".." or name.startswith("../") or "\n" in name:
        sys.exit("unexpected crate directory: %r" % name)
    print(name)
' "$package")
[[ -n $linked_crates ]] || { echo "No linked crates found" >&2; exit 1; }

{
  cat scripts/apple-libraries-rust-version
  while IFS= read -r crate; do
    find "$crate" -type d -name target -prune -o -type f -print
  done <<< "$linked_crates" | LC_ALL=C sort -u | while IFS= read -r file; do
    digest=$(shasum -a 256 < "$file" | cut -d' ' -f1) || exit 1
    printf '%s  %s\n' "$digest" "$file"
  done
  for file in Cargo.toml Cargo.lock "$build_script"; do
    digest=$(shasum -a 256 < "$file" | cut -d' ' -f1) || exit 1
    printf '%s  %s\n' "$digest" "$file"
  done
} | shasum -a 256 | cut -d' ' -f1
