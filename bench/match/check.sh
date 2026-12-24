#!/bin/bash
# What one `matches` call can cost, through the Kit. Run it with `load`, `time`
# or `cost`. AIVK selects a Kit, OLD a second one for `cost`. Both have to
# accept the program below. On a busy machine a time under 50 ms says nothing.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
kit=${AIVK:-$root/bin/aivk}
dir=$(mktemp -d)
busy=()
trap '{ kill ${busy[@]+"${busy[@]}"}; wait; } 2>/dev/null || true; rm -rf "$dir"' EXIT

# A worker with one match for each row and one with ten.
for calls in 1 10; do
    mkdir -p "$dir/$calls/src"
    echo 'entry = "main"' > "$dir/$calls/aiv.toml"
    bin/aivk form modules/main --project "$dir/$calls" exports=main imports=aiv/json,aiv/text
    {
        printf 'main row =\n  s = row@text("")\n  pattern = row@pattern("")\n  #{'
        for i in $(seq "$calls"); do printf '%sfits%s:text.matches(s,pattern)' "${comma:-}" "$i"; comma=,; done
        printf '}\n'
    } > "$dir/$calls/src/main.aivl"
    comma=
    for name in OLD kit; do
        [[ -n "${!name:-}" ]] || continue
        "${!name}" check "$dir/$calls" > "$dir/said" 2>&1 || {
            echo "${!name} refuses the program of this check:"
            cat "$dir/said"
            exit 1
        } >&2
    done
done
worker() { (cd "$dir/$1" && ERL_FLAGS='+S 2:2' "${2:-$kit}" run); }
# row PATTERN TEXT COUNT END writes COUNT copies of TEXT and then END.
row() {
    printf '{"pattern":"%s","text":"' "$1"
    awk -v text="$2" -v count="$3" 'BEGIN { for (; count >= 1024; count -= 1024) { if (!block) for (i = 0; i < 1024; i++) block = block text; printf "%s", block } for (; count > 0; count--) printf "%s", text }'
    printf '%s"}\n' "${4:-}"
}
# Milliseconds of CPU of a worker that reads FILE, its start included.
cpu() {
    local TIMEFORMAT='%U %S'
    { time worker "$1" "$3" < "$2" > /dev/null; } 2>&1 | awk '{ printf "%d", ($1 + $2) * 1000 }'
}

load() {
    # 999,877 and 1,000,230 reductions, for a budget of 1,000,000.
    for _ in $(seq 100); do row '\\d+-|!$' 1 5651 '!'; row '\\d+-|!$' 1 5652 '!'; done > "$dir/pairs"
    echo "alone:"
    worker 1 < "$dir/pairs" | paste - - | sort | uniq -c
    for _ in 1 2 3 4 5 6 7 8; do (while :; do :; done) & busy+=($!); done
    echo "beside eight busy processes:"
    worker 1 < "$dir/pairs" | paste - - | sort | uniq -c
}

time_of() {
    local pattern=$1 text=$2 count=$3 end=${4:-} base
    for _ in 1 2 3; do row '^!' "$text" "$count" "$end"; done > "$dir/base"
    for _ in 1 2 3; do row "$pattern" "$text" "$count" "$end"; done > "$dir/rows"
    base=$(cpu 1 "$dir/base" "$kit")
    printf '%6d ms  %8d x %s  %.60s  %s\n' $((($(cpu 1 "$dir/rows" "$kit") - base) / 3)) "$count" "$text" "$pattern" \
        "$(worker 1 < "$dir/rows" | sort -u)"
}
times() {
    local fourteen letters="" letter brackets
    fourteen="$(printf '(?:a|a)%.0s' $(seq 14))[bc]"
    for letter in {a..z}; do letters="$letters\\\\d+$letter|"; done
    brackets=$(printf '(%.0s' $(seq 900))
    # A line of 1 MiB with the JSON around the text is the most that a worker reads.
    for count in 65536 200000 1047500; do
        time_of '\\d+[-,]\\d+' 1 "$count"
        time_of "$fourteen" a "$count"
        time_of "^(?:$letters\\\\d)*\$" 1 "$count"
        time_of '^(?:\\d+x|\\d)*$' 1 "$count"
        time_of "(?:\\\\w{2})*\\\\z|[$brackets]x" a "$count" !
        time_of '[\\p{L}\\p{M}]*+!' a "$count"
        time_of '[\\p{L}\\p{M}]+?[^\\x{0}-\\x{ffff}]' a "$count"
        time_of '(?i)([^b]{99})*+[^\\x{0}-\\x{ffff}]' a "$count"
    done
    # Forms whose work OTP does not count, on the 2,048 bytes that they may have.
    time_of '(?i)(a*)\\1[bc]' a 2048
    time_of '(*sr:\\w*)(?!)' a 2048
    time_of '\\X*+(?!)' "🇦" 512
}

cost() {
    local calls name one
    for _ in $(seq 20000); do echo '{"pattern":"^[a-z]+@[a-z]+$","text":"ab@cd"}'; done > "$dir/short"
    head -1 "$dir/short" > "$dir/one"
    for calls in 1 10; do
        for name in OLD kit; do
            [[ -n "${!name:-}" ]] || continue
            one=$(cpu "$calls" "$dir/one" "${!name}")
            printf '%s, %s matches for each row: %d us of CPU for each row\n' "$name" "$calls" \
                $((($(cpu "$calls" "$dir/short" "${!name}") - one) / 20))
        done
    done
}

case "${1:-}" in
    load) load ;;
    time) times ;;
    cost) cost ;;
    *) echo "Use load, time or cost." >&2; exit 2 ;;
esac
