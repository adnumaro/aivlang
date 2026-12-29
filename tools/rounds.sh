#!/bin/sh
# Count actual PR integrations. An ordinary commit, a tag or a second push is not a PR.
set -eu
ref=${1:-origin/main}
limit=4
tip=$(git rev-parse --verify "$ref^{commit}")
# Only stable and development releases reset a batch. --match alone takes globs.
set --
tags=$(git tag --list 'v*' | sed -nE '/^v[0-9]+\.[0-9]+\.[0-9]+(-dev\.[0-9]+)?$/p')
for tag in $tags; do
    set -- "$@" --match "$tag"
done
[ "$#" -gt 0 ] || { echo 'Fetch the release tags before counting rounds.' >&2; exit 1; }
base=$(git describe --tags --first-parent --abbrev=0 "$@" "$tip")
work=$(mktemp -d)
trap 'rm -f "$work/commits" "$work/pulls"; rmdir "$work"' EXIT
git rev-list --first-parent "$base..$tip" > "$work/commits"
gh api --paginate 'repos/{owner}/{repo}/pulls?state=closed&base=main&per_page=100' \
    --jq '.[] | select(.merged_at != null) | [.merge_commit_sha, .number] | @tsv' > "$work/pulls"
awk -v limit="$limit" -v base="$base" -v tip="$tip" '
    FILENAME == ARGV[1] { commits[$1] = 1; next }
    ($1 in commits) && !seen[$2]++ { n++; ids = ids " #" $2 }
    END {
        printf "Merged PRs after %s through %.12s · %d/%d%s\n", base, tip, n, limit, ids
        if (n >= limit) print "Development release due. Run just release-check and the other publication checks in AGENTS.md."
        else printf "%d more merged PR%s until the next development release.\n", limit - n, (limit - n == 1 ? "" : "s")
    }
' "$work/commits" "$work/pulls"
