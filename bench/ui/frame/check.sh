#!/bin/bash
# Transport checks only. The client owns the Aiv oracle for application behavior.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo 'Usage: bash bench/ui/frame/check.sh STAGED_PROJECT' >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd -P)
mkdir -p "$here/../../../target"
tmp=$(mktemp -d "$here/../../../target/ui-frame.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
bash "$here/build.sh" "$1" "$tmp/preview.elf"
preview() { bash "$here/run.sh" "$tmp/preview.elf" "$@"; }

bytes=1507920
preview </dev/null > "$tmp/start"
test "$(wc -c < "$tmp/start")" -eq "$bytes"
preview 1 </dev/null > "$tmp/alternate"
test "$(wc -c < "$tmp/alternate")" -eq "$bytes"
printf '9999 9999\n' | preview > "$tmp/miss"
cat "$tmp/start" "$tmp/start" | cmp - "$tmp/miss"

# Bad coordinates fail after the initial frame.
status=0
printf '1 \n' | preview > "$tmp/invalid" || status=$?
test "$status" -eq 2
cmp "$tmp/start" "$tmp/invalid"

# Initial frame plus 64 accepted lines, even if a 65th tap is buffered.
size=$(for i in {1..65}; do printf '9999 9999\n'; done | preview | wc -c)
test "$size" -eq "$((bytes*65))"
echo 'Native surface transport checks passed.'
