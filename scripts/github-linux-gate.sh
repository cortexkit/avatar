#!/usr/bin/env bash
# Looks for a GitHub run in which the gate's Linux half (check.sh --linux)
# has already passed on the sources this checkout is about to push, and
# writes that run's output to a file.
#
#   scripts/github-linux-gate.sh OUTPUT_FILE
#
# The "Linux gate" job of .github/workflows/candidate.yml runs that half for
# every candidate/ branch. Exits 0 with the output written when one passed on
# the same sources, and 1 with the reason when none did, so that the caller
# runs the half itself.
#
# The same sources means that the run's commit and HEAD differ at most in the
# two committed Apple libraries and their hashes. Those are built by the same
# run and committed after it, so a candidate commit never holds them; the
# Linux half doesn't build or test with them, and check.sh compares them with
# the sources on the machine that pushes.
set -euo pipefail
[[ $# -eq 1 ]] || { echo "usage: $0 OUTPUT_FILE" >&2; exit 2; }
output=$1
cd "$(dirname "$0")/.."

none() {
    echo "no Linux half from GitHub: $1"
    exit 1
}
command -v gh >/dev/null 2>&1 || none "gh is not on PATH"
git diff --quiet HEAD -- || none "tracked files differ from HEAD"
runs=$(gh run list --workflow candidate.yml --limit 15 --json databaseId,headSha \
    --jq '.[] | "\(.databaseId) \(.headSha)"') || none "gh could not list the runs"

reason="no candidate run had these sources"
while read -r run commit; do
    # A commit this checkout doesn't know can't be compared.
    git cat-file -e "$commit^{commit}" 2>/dev/null || continue
    git diff --quiet "$commit" HEAD -- . \
        ':!ports/swift/AvatarCore.*' ':!ports/swift/AvatarStageCore.*' || continue
    conclusion=$(gh run view "$run" --json jobs \
        --jq '.jobs[] | select(.name == "Linux gate") | .conclusion') || none "gh could not read run $run"
    if [[ $conclusion != success ]]; then
        reason="run $run has these sources, but its Linux gate is: ${conclusion:-not finished}"
        continue
    fi
    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    gh run download "$run" --name linux-gate --dir "$folder" || none "the output of run $run is gone"
    grep -qF 'all gates green' "$folder/linux-gate.log" || none "the output of run $run has no verdict"
    cp "$folder/linux-gate.log" "$output"
    echo "the Linux half passed in GitHub run $run on commit ${commit:0:12}, the same sources"
    exit 0
done <<< "$runs"
none "$reason"
