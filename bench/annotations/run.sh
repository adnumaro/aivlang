#!/bin/sh
# Time `aivk check` on modules whose equations name the type of a parameter. On every check the
# Kit asks, for each such annotation, whether its equation needs it. Usage: run.sh [EQUATIONS [ROWS]],
# 3000 equations and a decision of 4900 rows if they are not given. The environment variable AIVK
# selects the Kit. Each time is the shortest of RUNS checks, another variable, three if it is not set.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
aivk=${AIVK:-$root/bin/aivk}
equations=${1:-3000}
rows=${2:-4900}
runs=${RUNS:-3}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# EQUATIONS equations of three rows. `first` and `others` follow the names of the parameters,
# and `pair` tells whether the body reads the parameters as pairs.
module() {
    awk -v n="$equations" -v first="$1" -v others="$2" -v pair="$3" 'BEGIN {
        print "main!Print = print(\"ok\")"
        for (i = 0; i < n; i++) {
            printf "f%d a%s b%s c%s =\n", i, first, others, others
            if (pair == 2) printf "  d = a.0 + b.0 * c.0 + %d\n  e = d * 2 + a.1\n  e - b.1\n", i
            else if (pair == 1) printf "  d = a.0 + b * c + %d\n  e = d * 2 + a.1\n  e - b\n", i
            else printf "  d = a + b * c + %d\n  e = d * 2 + a\n  e - b\n", i
        }
    }'
}
# A decision of ROWS rows. `$1` follows the name of its parameter.
decision() {
    printf 'main!Print = 1 |> f print\nf x%s =\n' "$1"
    awk -v n="$rows" 'BEGIN { for (i = 0; i < n; i++) printf "  x == %d -> \"%d\"\n", i, i; print "  _ -> \"\"" }'
}
pick='pick a #(Int, Int) b #(Int, Int) c #(Int, Int) =\n  d = a.0 + b.0 * c.0\n  d * 2 + a.1 - b.1\n'
# The shortest time of `aivk check` for the module on standard input, and whether it passed.
# `$2` names what the module exports.
checked() {
    cat > "$work/text"
    cp "$work/text" "$work/project/src/main.aivl"
    (cd "$work/project" && "$aivk" form modules/main "exports=$2" > /dev/null)
    best=
    for _ in $(seq "$runs"); do
        cp "$work/text" "$work/project/src/main.aivl"
        said=passes
        /usr/bin/time -p "$aivk" check "$work/project" > "$work/out" 2> "$work/time" || said=fails
        took=$(awk '$1 == "real" { print $2 }' "$work/time")
        best=$(printf '%s %s\n' "$took" "${best:-$took}" | awk '{ print ($1 < $2) ? $1 : $2 }')
    done
    printf '%-62s %7s  %s\n' "$1" "$best" "$said"
}
"$aivk" --version
"$aivk" new "$work/project" > /dev/null
printf '%-62s %7s\n' "module" "check s"
module '' '' 0 | checked "$equations equations, no annotation" main
module ' #(Int, Int)' '' 1 | checked "$equations equations, one annotation that each needs" main
module ' #(Int, Int)' ' #(Int, Int)' 2 | checked "$equations equations, three annotations that each needs" main
module ' Int' '' 0 | checked "$equations equations, one annotation that says nothing" main
decision '' | checked "a decision of $rows rows, no annotation" f,main
{ decision ''; printf "$pick"; } | checked "the decision and an equation with three that it needs" f,main
decision ' Int' | checked "the decision with an annotation that says nothing" f,main
