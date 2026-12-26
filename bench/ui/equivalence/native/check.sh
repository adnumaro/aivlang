#!/bin/bash
# A hit advances the trace. All selector behavior and the fresh state live in Aiv.
set -euo pipefail
if [[ $# != 1 || ! -f "$1/src/journey.aivl" || -L "$1/src" ]]; then
    echo 'Usage: bash bench/ui/equivalence/native/check.sh STAGED_PROJECT' >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd -P)
root=$(cd "$here/../../../.." && pwd -P)
host="$root/bench/ui/frame"
mkdir -p "$root/target"
tmp=$(mktemp -d "$root/target/ui-trace.XXXXXXXX")
trap 'rm -r "$tmp"' EXIT
cp -R "$1/src" "$1/contracts" "$1/aiv.toml" "$tmp/"
for name in app domain; do
    [[ ! -e "$tmp/src/$name.aivl" && ! -L "$tmp/src/$name.aivl" ]]
    cp "$here/$name.aivl" "$tmp/src/"
done
"$root/bin/aivk" form modules/domain --project "$tmp" exports=none
"$root/bin/aivk" form modules/app --project "$tmp" exports=start,draw,receive imports=domain,journey calls=any
bash "$host/build.sh" "$tmp" "$tmp/trace.elf"
for step in 1 2 3 4; do echo '50 130'; done | bash "$host/run.sh" "$tmp/trace.elf" > "$tmp/stream"
bash "$host/run.sh" "$tmp/trace.elf" 1 </dev/null > "$tmp/5"

bytes=1507920
test "$(wc -c < "$tmp/stream")" -eq "$((5*bytes))"
test "$(wc -c < "$tmp/5")" -eq "$bytes"
for i in 0 1 2 3 4; do
    dd if="$tmp/stream" of="$tmp/$i" bs=$bytes skip="$i" count=1 2>/dev/null
done
for i in 1 2 3 4 5; do
    status=0
    cmp -s "$tmp/$((i-1))" "$tmp/$i" || status=$?
    if [[ $i == 3 || $i == 5 ]]; then
        [[ $status == 0 ]] || { echo "Expected identical pixels at step $i" >&2; exit 1; }
    else
        [[ $status == 1 ]] || { echo "Expected a pixel change at step $i" >&2; exit 1; }
    fi
done
echo 'ARM64 pixels changed at steps 1, 2 and 4. Frames 2 and 3 matched, as did 4 and 5.'
