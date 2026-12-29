#!/bin/bash
# Replay check-targets on OTP and Linux ARM64. Needs the native Kit, OTP, jq and
# Linux ARM64 or Docker with the pinned image of bench/arm64/check.sh cached.
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
here=bench/arm64/targets
mkdir -p target
stage=$(mktemp -d "$PWD/target/targets-check.XXXXXX")
ours() { docker ps -aq --filter "label=aiv-check=$stage" 2> /dev/null || true; }
trap 'ours | xargs docker rm -f > /dev/null 2>&1 || true; rm -r "$stage"' EXIT

# A record service and its eight cases agree. The project stays untouched.
"$kit" check-targets examples/records --cases tools/cli/tests/fixtures/rule_records.json > "$stage/records"
test "$(jq -c '[.ok, .cases, .differences]' "$stage/records")" = '[true,8,[]]'
test ! -e examples/records/build

# OTP alone accepts every edge case as written.
"$kit" check-rule "$here/edges" --cases "$here/edges.json" > "$stage/otp"
test "$(jq .ok "$stage/otp")" = true

# Both targets together report eight of the eighteen.
status=0
"$kit" check-targets "$here/edges" --cases "$here/edges.json" 2> "$stage/edges" || status=$?
test "$status" = 1
test "$(jq -c '[.code, .details.cases, .details.stopped]' "$stage/edges")" = '["N006",18,{"arm64":8,"otp":0}]'
jq -r '.details.differences[] | "\(.operation) · \(.case.name) · OTP \(.otp.answer) · ARM64 \(.arm64.answer // "stopped \(.arm64.stopped)")"' "$stage/edges" > "$stage/differences"
diff -u "$here/edges.txt" "$stage/differences"

# One record answer holds every shape the check can print. A match that
# OTP gives up (N19) makes the two answers differ, so the report shows both texts.
status=0
"$kit" check-targets "$here/shapes" --cases "$here/shapes.json" 2> "$stage/shapes" || status=$?
test "$status" = 1
jq -r '.details.differences[] | "\(.case.name)\nOTP \(.otp.answer)\nARM64 \(.arm64.answer)"' "$stage/shapes" > "$stage/printed"
diff -u "$here/shapes.txt" "$stage/printed"

# Two answers that print alike without lengths, and an answer that holds the
# old mark between cases. Both passed on 3c9445d. A stop on both is no answer.
for input in alike mark; do
    status=0
    "$kit" check-targets bench/escapes/targets --cases "bench/escapes/targets/$input.json" 2> "$stage/$input" || status=$?
    test "$status" = 1
done
test "$(jq -c '[.code, .details.differences[].case.name]' "$stage/alike")" = '["N006","one tag on OTP, two tags on ARM64"]'
test "$(jq -c '[.code, .details.differences[].case.name]' "$stage/mark")" = '["N006","stops","differs"]'

# Long answers do not fill the ARM64 arena and cases share no process. On
# 3c9445d and c6eecb1 the third and the fourth case stopped with status 120.
"$kit" check-targets bench/escapes/targets --cases bench/escapes/targets/long.json > "$stage/long"
test "$(jq -c '[.ok, .cases, .unfinished]' "$stage/long")" = '[true,4,[]]'

# The rule and its types share a last name.
"$kit" check-targets bench/escapes/shop --cases bench/escapes/shop/one.json > "$stage/shop"
test "$(jq -c '[.ok, .cases]' "$stage/shop")" = '[true,1]'

# Every case has a verdict of its own, whatever happens to the others. The first
# input takes more than 1 MiB of code to build. The second has the wrong type.
jq -c '.[0].cases[0].given.order.units = [range(32000) | 1] | .[0].cases += [.[0].cases[0] | .name = "wrong type" | .given.order.units = ["x"]]' \
    bench/escapes/orders/many.json > "$stage/orders.json"
status=0
"$kit" check-targets bench/escapes/orders --cases "$stage/orders.json" 2> "$stage/orders" || status=$?
test "$status" = 1
test "$(jq -c '[.code, [.details.results[].verdict], .details.unfinished[].error.code]' "$stage/orders")" = '["N006",["agree","differ","unfinished"],"K001"]'

# What one case uses up is not taken from another, a failed first start is tried
# again, and no container outlives the Kit. A program named docker gives the
# programs 1 MiB to write to and labels the containers. The first time it dies
# after it created one. It refuses to run in the group of the Kit, where Ctrl-C
# would reach it. Linux ARM64 runs the programs without Docker.
if [ "$(uname -sm)" != 'Linux aarch64' ]; then
    mkdir "$stage/bin"
    cat > "$stage/bin/docker" << END
#!/bin/sh
[ "\$1" = run ] || exec "$(command -v docker)" "\$@"
[ "\$(ps -o pgid= -p \$\$)" != "\$(ps -o pgid= -p \$PPID)" ] || exit 125
shift
for a; do shift; [ "\$a" = /work:mode=1777 ] && a=\$a,size=1m; set -- "\$@" "\$a"; done
mkdir "$stage/bin/once" 2>/dev/null && "$(command -v docker)" create --label "aiv-check=$stage" "\$@" && kill -KILL \$\$
[ -z "\$QUIET" ] || { sleep 60 | "$(command -v docker)" run --label "aiv-check=$stage" "\$@"; exit; }
exec "$(command -v docker)" run --label "aiv-check=$stage" "\$@"
END
    chmod +x "$stage/bin/docker"
    PATH="$stage/bin:$PATH" "$kit" check-targets bench/escapes/targets --cases bench/escapes/targets/equal.json > "$stage/equal"
    test "$(jq -c '[.ok, .cases, .ran_twice[0].target]' "$stage/equal")" = '[true,12,"arm64"]'
    test -z "$(ours)"

    # Another run leaves the containers of a live one alone, also one that has
    # not started yet. When its Kit is killed the one that runs ends by itself,
    # and the next run removes the other.
    left() { ours | wc -l | tr -d ' '; }
    becomes() { for _ in $(seq 60); do [ "$(left)" = "$1" ] && return; sleep 0.5; done; return 1; }
    another() { "$kit" check-targets bench/escapes/targets --cases bench/escapes/targets/plain.json > /dev/null; }
    mkdir "$stage/tmp"
    TMPDIR="$stage/tmp" PATH="$stage/bin:$PATH" "$kit" check-targets bench/escapes/targets --cases bench/escapes/targets/loop.json > /dev/null 2>&1 &
    becomes 1
    read -r image run <<< "$(docker inspect --format '{{.Config.Image}} {{index .Config.Labels "aiv.check-targets"}}' "$(ours)")"
    docker create --pull=never --label "aiv-check=$stage" --label "aiv.check-targets=$run" "$image" > /dev/null
    another
    test "$(left)" = 2
    kill -KILL $!
    { wait $! || true; } 2> /dev/null
    becomes 1
    another
    test "$(left)" = 0

    # Docker can lose the close of an input. This container only hears nothing.
    TMPDIR="$stage/tmp" PATH="$stage/bin:$PATH" QUIET=1 "$kit" check-targets bench/escapes/targets --cases bench/escapes/targets/loop.json > /dev/null 2>&1 &
    becomes 1
    kill -KILL $!
    { wait $! || true; } 2> /dev/null
    becomes 0
fi

# A pattern escape in a direct literal is refused before anything runs.
status=0
"$kit" check-targets "$here/refused" --cases "$here/refused.json" 2> "$stage/refused" || status=$?
test "$status" = 1
test "$(jq -r .code "$stage/refused")" = N005

# One program answers the same on each target.
"${CARGO:-cargo}" test --locked --offline -p aivlang --no-default-features --features native --test target_edges -- --include-ignored

# No pattern gets another answer than on OTP. The matrix holds every form that
# the list in docs/research/arm64.md names, and the sweep forms that nobody did.
# A rule without the Machine grant computes with the Float of OTP.
mkdir "$stage/patterns" "$stage/floats"
bash "$here/patterns.sh" "$stage/patterns" & patterns=$!
bash bench/arm64/pattern/sweep.sh & sweep=$!
bash "$here/floats.sh" "$stage/floats" & floats=$!
wait "$patterns"
wait "$sweep"
wait "$floats"
echo 'OTP and ARM64 agree on the record cases. All eight planted differences were reported.'
