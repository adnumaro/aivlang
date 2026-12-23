#!/bin/bash
# Compare one process per call, including calls that cannot return a Bool.
set -euo pipefail
cd "$(dirname "$0")/../../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/pattern-limit.XXXXXX")
echo "Pattern captures in $dir"
failed=0
probe() {
    local name=$1 expression=$2 expected=$3 reason= project="$dir/$1" status=0
    mkdir -p "$project/src"
    cat > "$project/aiv.toml" <<'END'
edition = 4
entry = "main"
[modules.main]
imports = ["aiv/console","aiv/json","aiv/text"]
exports = ["main"]
grants = ["Print"]
END
    printf 'main!Print =\n  let result = %s\n  emit(result)\n\n' "$expression" > "$project/src/main.aivl"
    cat bench/arm64/pattern/probe.aivl >> "$project/src/main.aivl"
    "$kit" build "$project" >/dev/null
    escript "$project/build/main.escript" > "$project/otp" 2> "$project/otp.err"
    printf '%s\n' "$expected" | cmp - "$project/otp"
    test ! -s "$project/otp.err"
    "$kit" build "$project" "${flags[@]}" >/dev/null
    run_arm "$project/build/main.elf" > "$project/arm" 2> "$project/arm.err" || status=$?
    printf '%s\n' "$status" > "$project/arm.status"
    if [[ $# == 4 ]]; then
        case "$4" in
            form) reason='ARM64 R118 · Unsupported pattern form in matches().' ;;
            escape) reason='ARM64 R118 · Unsupported pattern escape in matches().' ;;
            unicode-range) reason='ARM64 R118 · matches() supports only ASCII ranges.' ;;
            group) reason='ARM64 R118 · Unsupported group prefix in matches().' ;;
            *) reason="ARM64 R118 · matches() supports at most $4." ;;
        esac
        printf '%s\n' "$reason" > "$project/diagnostic"
        if [[ $status != 118 || -s "$project/arm" ]] || ! cmp -s "$project/diagnostic" "$project/arm.err"; then
            failed=1
            echo "$name expected exit 118, empty stdout and '$reason'" >&2
        fi
    elif [[ $status != 0 || -s "$project/arm.err" ]] || ! cmp -s "$project/otp" "$project/arm"; then
        failed=1
        echo "$name expected normal return matching OTP" >&2
    fi
    printf '%-22s OTP=%-4s ARM64=%-4s status=%s %s\n' "$name" "$expected" "$(cat "$project/arm")" "$status" "$(cat "$project/arm.err")"
}

# Aiv string decoding precedes pattern decoding. A quoted backslash consumes
# the escape, so a following d or w is just text.
probe digit-hit 'json.matches("1","^\\d$")' hit
probe digit-miss 'json.matches("d","^\\d$")' miss
probe digit-width 'json.matches("１","^\\d$")' miss
probe digit-class 'text.matches("x09","^[x\\d]{3}$")' hit
probe digit-negated 'json.matches("7","^[^\\d]$")' miss
probe digit-dash 'json.matches("-","^[\\d-]$")' hit
probe digit-invalid-start 'dynamic("1","^[\\d-A]$")' miss form
probe digit-invalid-end 'dynamic("A","^[A-\\d]$")' miss escape
probe digit-unicode-end 'dynamic("1","^[é-\\d]$")' miss escape
probe digit-unicode-start 'dynamic("1","^[\\d-é]$")' miss form
probe digit-escaped-dash 'json.matches("1","^[é\\-\\d]$")' hit
probe unicode-final-dash 'json.matches("-","^[é-]$")' hit
probe negated-leading-dash 'json.matches("1","^[^-é]$")' hit
probe mixed-range 'json.matches("éB1","^[éA-C\\d]{3}$")' hit
probe mixed-range-miss 'dynamic("D","^[éA-C\\d]$")' miss
probe unicode-descending 'dynamic("a","^[é-a]$")' miss form
probe unicode-range 'dynamic("ê","^[é-ë]$")' hit unicode-range
probe mixed-endpoints 'dynamic("b","^[a-é]$")' hit unicode-range
probe digit-json-dynamic 'json.matches("1","^" <> repeat("\\d",1) <> "$")' hit
probe digit-json-miss 'json.matches("d","^" <> repeat("\\d",1) <> "$")' miss
probe escaped-range-start 'json.matches("1","^[\\n-A]$")' hit
probe escaped-range-end 'json.matches("]","^[A-\\]]$")' hit
probe escaped-range-invalid 'dynamic("A","^[A-\\n]$")' miss form
probe escaped-range-short 'dynamic("A","^[A-\\")' miss escape
probe digit-dynamic 'dynamic("09","^\\d+$")' hit
probe digit-dynamic-miss 'dynamic("١","^\\d$")' miss
probe digit-scalar 'text.matches("1","^\u{5c}d$")' hit
probe quoted-escape 'json.matches("\\d\\w","^\\\\d\\\\w$")' hit
probe quoted-miss 'dynamic("1","^\\\\d$")' miss
probe unsupported-dynamic 'dynamic("x","^\\w$")' hit escape
probe unsupported-set 'dynamic("x","^[\\w]$")' hit escape
probe unsupported-skipped 'False && dynamic("x","^\\w$")' miss
probe digit-repeat-limit 'dynamic("1","^\\d{129}$")' miss '128 repetitions'
printf -v padding '%01023d' 0
probe oversized-escape 'json.matches("x","'"$padding"'\\w")' miss

# Unsupported dynamic groups must never collapse an OTP hit or miss into a Bool.
probe lookahead-hit 'dynamic("ab","^a(?=b)")' hit group
probe lookahead-miss 'dynamic("ac","^a(?=b)")' miss group
probe negative-hit 'dynamic("ac","^a(?!b)")' hit group
probe negative-miss 'dynamic("ab","^a(?!b)")' miss group
probe scoped-flag 'dynamic("A","^(?i:a)$")' hit group
probe group-verb 'dynamic("ab","(*FAIL)")' miss group
probe skipped-group 'False && dynamic("ab","^a(?=b)")' miss
probe ordinary-group 'json.matches("ab","^a(b)$")' hit
probe noncapturing-hit 'json.matches("ab","^a(?:b|d)$")' hit
probe noncapturing-miss 'dynamic("ac","^a(?:b|d)$")' miss
probe caseless-group 'text.matches("AB","(?i)^a(?:b)$")' hit
probe quoted-group 'json.matches("(?=b)","^\\(\\?=b\\)$")' hit
probe quoted-open 'json.matches("(=b)","^\\(?=b\\)$")' hit
probe bracketed-group 'json.matches("?","^[(?=)]$")' hit

for bytes in 4095 4096 4097; do
    for method in subject wide; do
        if [[ $bytes == 4097 ]]; then
            probe "$method-$bytes-hit" "$method($bytes,\"a\$\")" hit '4096 input bytes'
            probe "$method-$bytes-miss" "$method($bytes,\"b\$\")" miss '4096 input bytes'
        else
            probe "$method-$bytes-hit" "$method($bytes,\"a\$\")" hit
            probe "$method-$bytes-miss" "$method($bytes,\"b\$\")" miss
        fi
    done
done
# OTP itself rejects oversized patterns before inspecting the subject.
probe pattern-1023 'pattern(1023)' hit
probe pattern-1024 'pattern(1024)' hit
probe pattern-1025 'pattern(1025)' miss
probe both-limit 'both()' miss
probe short-circuit 'skip()' miss
probe depth-32 'depth(32)' hit
probe depth-33 'depth(33)' hit '32 nested groups'
probe repeat-128 'subject(128,"a{128}")' hit
probe repeat-129 'subject(129,"a{129}")' hit '128 repetitions'
probe range-129 'subject(129,"a{1,129}")' hit '128 repetitions'
probe invalid-range 'subject(129,"a{129,1}")' miss form
probe invalid-pattern 'subject(4,"[")' miss form
probe states-2048 'states("a{127}")' hit
probe states-2049 'states("a{128}")' hit '2048 pattern states'
probe states-2048-anchor 'states("a{126}$")' hit
probe states-2049-anchor 'states("a{127}$")' hit '2048 pattern states'
probe states-2049-escape 'states("a{127}\\z")' hit '2048 pattern states'
exit "$failed"
