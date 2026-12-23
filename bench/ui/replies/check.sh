#!/bin/bash
# Keep the expected snapshots and all state transitions in Aiv.
set -euo pipefail
cd "$(dirname "$0")/../../.."
src=bench/ui/replies
mkdir -p target
dir=$(mktemp -d "$PWD/target/replies.XXXXXXXX")
trap 'rm -r "$dir"' EXIT
cp -R "$src"/{aiv.toml,src} "$dir/"
case "${1:-}" in
    --js) ;;
    ""|--arm64)
        sed 's/^entry = "checks"/entry = "runner"/' "$src/aiv.toml" > "$dir/aiv.toml"
        cp bench/ui/oracle/runner.aivl "$dir/src/"
        cat >> "$dir/aiv.toml" <<'TOML'

[modules.runner]
imports = ["checks", "aiv/console"]
exports = ["main"]
grants = ["Print"]
TOML
        ;;
    *) echo 'Usage: check.sh [--js|--arm64]' >&2; exit 2 ;;
esac
target=${1:-}
check() {
    local actual
    sed "$2" "$src/src/client.aivl" > "$dir/src/client.aivl"
    sed "${4:-}" "$src/src/lifetime.aivl" > "$dir/src/lifetime.aivl"
    sed "${5:-}" "$src/src/mailbox.aivl" > "$dir/src/mailbox.aivl"
    case "$target" in
        --js)
            "${AIVK:-$PWD/bin/javascript/aivk}" build "$dir" --target javascript >/dev/null
            actual=$(cd "$dir/build/js" && node --input-type=module -e 'import {main} from "./checks.mjs"; console.log(main())')
            ;;
        --arm64)
            "${AIVK:-$PWD/bin/native/aivk}" build "$dir" --target aarch64-linux --freestanding >/dev/null
            actual=$(bash bench/ui/frame/run.sh "$dir/build/runner.elf" </dev/null)
            ;;
        *) actual=$("${AIVK:-$PWD/bin/aivk}" run "$dir") ;;
    esac
    printf '%s: %s\n' "$1" "$actual"
    test "$actual" = "$3"
}
check original '' replies-ok
check cross-project 's/t != m.ticket/Ticket(..t,project: m.ticket.project) != m.ticket/' scope-failed
check previous-visit 's/t != m.ticket/Ticket(..t,visit: m.ticket.visit) != m.ticket/' visit-failed
check wrong-request 's/t != m.ticket/Ticket(..t,serial: m.ticket.serial) != m.ticket/' order-failed
check restore-focus '/^receive /s/ t / t Ticket /; s/!m.pending || t != m.ticket -> m/!m.pending -> Model(..m,focus: t.key)\
  t != m.ticket -> m/' late-failed
check duplicate 's/!m.pending || //' duplicate-failed
check pending-edit '/^edit /s/,pending: False//' pending-edit-failed
check still-mounted '' closed-failed 's/!owner.mounted || //'
check reused-callback '' remount-failed 's/ || callback.generation != owner.generation//'
check crossed-reply '' route-failed '' 's/ if port == box.port//'
check retained-queue '' queue-failed '' '/^rebuild /s/queued: Empty/queued: box.queued/'
