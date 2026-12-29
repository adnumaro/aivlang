#!/bin/sh
# Exercise the release boundary without a remote, a token or a real release.
set -eu
script="$PWD/tools/rounds.sh"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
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
    printf '%s\n' "$result" | grep -F "· $1/5" >/dev/null || { echo "$result" >&2; exit 1; }
    if [ "$1" -eq 5 ]; then
        printf '%s\n' "$result" | grep -F 'Development release due.' >/dev/null
    fi
}

commit stable
record 1
git tag v0.3.0
commit direct
expect 0
for id in 2 3 4 5; do
    commit "PR $id"
    record "$id"
done
record 5
git tag v0.3.1-rc.1
expect 4
git switch -q -c topic
commit topic
record 6
git switch -q main
git -c commit.gpgSign=false merge -q --no-ff -m 'Merge PR 7' topic
record 7
expect 5
git tag v0.3.1-dev.1
expect 0
