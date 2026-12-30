#!/bin/sh
# Exercise the release boundary without a remote, a token or a real release.
set -eu
# Check the release dependencies on every PR, even on runners without Docker or Chromium.
for recipe in targets-check page-check test; do
    awk -v recipe="$recipe" '
        $1 == "release-check:" {
            for (i = 2; i <= NF && $i !~ /^#/; i++) if ($i == recipe) found = 1
        }
        END { exit !found }
    ' justfile || { echo "release-check must depend on $recipe" >&2; exit 1; }
done
script="$PWD/tools/rounds.sh"
start=$PWD
work=$(mktemp -d)
cleanup() {
    cd "$start"
    # A local Git helper can finish writing after the last Git command returns.
    # Retry only cleanup of this fixture. A persistent failure still fails the test.
    if ! rm -rf "$work" 2>/dev/null; then
        sleep 1
        rm -rf "$work" || exit 1
    fi
}
trap cleanup EXIT
cd "$work"
git init -q -b main
git config user.name 'Aiv contributors'
git config user.email 'rounds@example.invalid'
mkdir bin
printf '%s\n' '#!/bin/sh' 'cat merged' > bin/gh
chmod +x bin/gh
export PATH="$PWD/bin:$PATH"

commit() { git -c commit.gpgSign=false commit -q --allow-empty -m "$1"; }
record() { printf '%s\t%s\n' "$(git rev-parse HEAD)" "$1" >> merged; }
expect() {
    result=$(sh "$script" HEAD)
    printf '%s\n' "$result" | grep -E "· $1( #|$)" >/dev/null || { echo "$result" >&2; exit 1; }
    printf '%s\n' "$result" | grep -F 'separate release PR' >/dev/null
    printf '%s\n' "$result" | grep -F 'independent audit and explicit owner approval' >/dev/null
    if printf '%s\n' "$result" | grep -F 'release due' >/dev/null; then exit 1; fi
}

commit stable
record 1
git tag v0.3.0
commit direct
expect 0
for id in 2 3 4; do
    commit "PR $id"
    record "$id"
done
record 4
git tag v0.3.1-rc.1
expect 3
git switch -q -c topic
commit topic
record 5
git switch -q main
git -c commit.gpgSign=false merge -q --no-ff -m 'Merge PR 6' topic
record 6
expect 4
commit 'PR 7'
record 7
expect 5
git tag v0.3.1-dev.1
expect 0
