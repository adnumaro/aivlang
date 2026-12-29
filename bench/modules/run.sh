#!/bin/sh
# Time the check, the build and the run of a project by its number of modules. Module k calls
# module k-1 and module k/2, so the modules form layers and no circle. Usage: run.sh [MODULES ...],
# with 30, 100 and 300 if none is given. Each module has FUNCTIONS equations, an environment
# variable, 100 if it is not set. The variable AIVK selects the Kit. Each time is the shortest of
# RUNS runs, another variable, three if it is not set.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
aivk=${AIVK:-$root/bin/aivk}
functions=${FUNCTIONS:-100}
runs=${RUNS:-3}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
[ $# -gt 0 ] || set -- 30 100 300
# A project of $1 modules in $work/project.
project() {
    rm -rf "$work/project"
    "$aivk" new "$work/project" > /dev/null
    exports=$(awk -v n="$functions" 'BEGIN { for (i = 0; i < n; i++) printf "%sf%d", (i ? "," : ""), i }')
    k=0
    while [ "$k" -lt "$1" ]; do
        near=$((k - 1))
        far=$((k / 2))
        awk -v k="$k" -v near="$near" -v far="$far" -v n="$functions" 'BEGIN {
            for (i = 0; i < n; i++) {
                printf "f%d a b c =\n  d = a + b * c + %d\n", i, i
                if (k > 0) printf "  e = m%d.f%d(d,b,c) + m%d.f%d(a,d,c)\n", near, i, far, (i + 1) % n
                else printf "  e = d * 2 + a\n"
                printf "  e - b\n"
            }
        }' > "$work/project/src/m$k.aivl"
        case $k in
        0) imports=none ;;
        1) imports=m0 ;;
        *) imports=$(printf 'm%s\nm%s\n' "$near" "$far" | sort -u | paste -s -d , -) ;;
        esac
        (cd "$work/project" && "$aivk" form "modules/m$k" "exports=$exports" "imports=$imports" calls=any grants=none > /dev/null)
        k=$((k + 1))
    done
    printf 'main!Print = print(m%d.f0(1,2,3))\n' "$((k - 1))" > "$work/project/src/main.aivl"
    (cd "$work/project" && "$aivk" form modules/main exports=main "imports=m$((k - 1)),aiv/console" calls=any > /dev/null)
}
# The shortest time in seconds of a command of the Kit for the project, or "failed".
seconds() {
    best=
    for _ in $(seq "$runs"); do
        if ! /usr/bin/time -p "$aivk" "$1" "$work/project" > "$work/out" 2> "$work/time"; then
            best=failed
            break
        fi
        took=$(awk '$1 == "real" { print $2 }' "$work/time")
        best=$(printf '%s %s\n' "$took" "${best:-$took}" | awk '{ print ($1 < $2) ? $1 : $2 }')
    done
    echo "$best"
}
"$aivk" --version
printf '%8s %9s %9s %9s\n' modules 'check s' 'build s' 'run s'
for n; do
    project "$n"
    # The first build writes the corrections that the Kit knows into the source.
    "$aivk" build "$work/project" > "$work/out" 2>&1 || { cat "$work/out" >&2; exit 1; }
    printf '%8s %9s %9s %9s\n' "$n" "$(seconds check)" "$(seconds build)" "$(seconds run)"
done
