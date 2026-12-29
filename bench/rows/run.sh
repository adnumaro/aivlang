#!/bin/sh
# Time the check and the build of one decision by its number of rows, give the size of the
# JavaScript for the same decision and say whether Node can call it. Usage: run.sh [ROWS ...].
# AIVK selects the Kit for the Erlang VM and AIVK_JS the one that writes JavaScript.
# ROW=above gives each row another condition, `x > N`, in place of `x == N`.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
aivk=${AIVK:-$root/bin/aivk}
js=${AIVK_JS:-$root/bin/javascript/aivk}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
[ $# -gt 0 ] || set -- 100 500 1000 2000 3000 4900
rows() {
    case ${ROW:-equal} in
    equal) awk -v n="$1" 'BEGIN { for (i = 0; i < n; i++) printf "  x == %d -> \"%d\"\n", i, i; print "  _ -> \"\"" }' ;;
    above) awk -v n="$1" 'BEGIN { for (i = n - 1; i >= 0; i--) printf "  x > %d -> \"%d\"\n", i, i; print "  _ -> \"\"" }' ;;
    *) echo "ROW is equal or above" >&2; exit 2 ;;
    esac
}
# The seconds that a command takes, or "failed".
seconds() {
    if /usr/bin/time -p "$@" > "$work/out" 2> "$work/time"; then
        awk '$1 == "real" { print $2 }' "$work/time"
    else
        echo failed
    fi
}
rows 1 > /dev/null
"$aivk" --version
printf '%6s %9s %9s %12s %6s\n' rows 'check s' 'build s' 'main.mjs' node
cd "$work"
for n; do
    # Another module may call f, so the compiler cannot know its argument.
    "$aivk" new "server$n" > /dev/null
    { printf 'main!Print = print(f(1))\nf x Int =\n'; rows "$n"; } > "server$n/src/main.aivl"
    (cd "server$n" && "$aivk" form modules/main exports=f,main > /dev/null)
    check=$(seconds "$aivk" check "server$n")
    build=$(seconds "$aivk" build "server$n")
    size=-
    node=-
    if [ -x "$js" ]; then
        # A client is pure: no grants and no module of Aiv.
        "$js" new "client$n" > /dev/null
        { printf 'main = Nil\nf x Int =\n'; rows "$n"; } > "client$n/src/main.aivl"
        (cd "client$n" && "$js" form modules/main exports=f,main imports=none grants=none > /dev/null)
        if "$js" build "client$n" --target javascript > "$work/out" 2>&1; then
            size=$(wc -c < "client$n/build/js/main.mjs" | tr -d ' ')
            # Node reads a function when a program first calls it.
            if command -v node > /dev/null; then
                node=fails
                (cd "client$n/build/js" && node --input-type=module -e "import { f } from './main.mjs'; f(1)") > "$work/out" 2>&1 && node=runs
            fi
        else
            size=failed
        fi
    fi
    printf '%6s %9s %9s %12s %6s\n' "$n" "$check" "$build" "$size" "$node"
    rm -rf "server$n" "client$n"
done
