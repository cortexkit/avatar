#!/usr/bin/env bash
# Runs a mint command where tracked files are read-only, as in a build
# server's job: it copies the checkout to a writable temporary directory,
# runs the command there, and packs every file under the MINTED folders that
# the command changed or added into mint-out.tgz in this checkout.
#
#   scripts/mint-in-copy.sh cargo run --release -p cortexkit-avatar-3d --example wild_pins -- --write
#   tar xzf mint-out.tgz      # where tracked files are writable
#
# Set environment variables with env: scripts/mint-in-copy.sh env UPDATE_GOLDEN=1 cargo test ...
set -euo pipefail
# The folders whose files a mint command writes: the golden corpus, and the
# browser build with its reads.bin.
MINTED=(vectors playground/browser/src)
[[ $# -gt 0 ]] || { echo "usage: $0 COMMAND [ARGUMENT...]" >&2; exit 2; }
cd "$(dirname "$0")/.."
here=$PWD
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
copy="$work/copy"
mkdir "$copy"
tar cf - --exclude=./.git --exclude=./target --exclude=./.build --exclude=./playground/target \
    --exclude=./mint-out.tgz . | tar xf - -C "$copy"
chmod -R u+w "$copy"
# The same build directory as the checkout's own, so the build stays warm.
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$here/target}
(cd "$copy" && "$@")
cd "$copy"
changed=()
while IFS= read -r file; do
    cmp -s "$file" "$here/$file" || changed+=("$file")
done < <(find "${MINTED[@]}" -type f | LC_ALL=C sort)
if [[ ${#changed[@]} -eq 0 ]]; then
    echo "The command changed nothing under ${MINTED[*]}"
    rm -f "$here/mint-out.tgz"
    exit 0
fi
printf 'changed: %s\n' "${changed[@]}"
tar czf "$here/mint-out.tgz" "${changed[@]}"
