#!/bin/bash
# Compare the two pure entry checks with one Kit and the same input sequence.
set -euo pipefail
cd "$(dirname "$0")/../../../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/gate-memory.XXXXXX")
gate=bench/arm64/pattern/recovery
baseline=00098a37d64108a681727a210880745e0e09c4c1
git archive "$baseline" "$gate/aiv.toml" "$gate/src" | tar -xf - -C "$dir"
echo "Memory captures in $dir"

# Hold the guest at the end of the sequence on a full pipe. The trailer
# only writes one fixed literal repeatedly, with no request allocations.
cat > "$dir/sample.sh" <<'END'
set -eu
mkfifo /tmp/results
/entry >/tmp/results &
pid=$!
exec 3</tmp/results
read -r line <&3
test "$line" = ready
awk '/^Rss:/ {r=$2} /^Anonymous:/ {a=$2}
     END {if (!r || !a) exit 1; print r, a}' "/proc/$pid/smaps_rollup"
test "$(wc -l <&3)" -eq 32768
wait "$pid"
END

sample() {
    local method=$1 source=$2 count=$3 project="$dir/$1-$3"
    mkdir -p "$project/src"
    cp "$source"/src/*.aivl "$project/src/"
    cp "$gate/pressure.aivl" "$project/src/"
    printf '\nrounds = %s\n' "$count" >> "$project/src/pressure.aivl"
    sed 's/^entry = "gate"/entry = "pressure"/' "$source/aiv.toml" > "$project/aiv.toml"
    cat >> "$project/aiv.toml" <<'END'

[modules.pressure]
imports = ["aiv/console","aiv/json","gate"]
exports = ["main"]
grants = ["Print"]
END
    "$kit" build "$project" "${flags[@]}" >/dev/null
    printf '%s %s ' "$method" "$count"
    docker run --rm --pull=never --platform linux/arm64 --network none --read-only \
        --cpus=1 --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
        --tmpfs /tmp:rw,noexec,nosuid,size=1m \
        --mount "type=bind,src=$project/build/pressure.elf,dst=/entry,readonly" \
        --mount "type=bind,src=$dir/sample.sh,dst=/sample,readonly" \
        --entrypoint /bin/sh rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 /sample
}

echo 'method rejections resident_KiB anonymous_KiB'
for count in 1 20 64; do
    sample widths "$dir/$gate" "$count"
    sample bytes "$gate" "$count"
done
