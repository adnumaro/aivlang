#!/bin/sh
# Measure a use of a value that a program computes once, and the first uses of 10,000 of them.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
aivk=${AIVK:-$here/../../bin/aivk}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/read/src" "$work/many/src"
echo 'entry = "main"' > "$work/read/aiv.toml"
"$aivk" form modules/main --project "$work/read" exports=main,literal,kept,table,second imports=aiv/console,aiv/dict grants=Print
cat > "$work/read/src/main.aivl" <<'END'
main!Print = print("ok")
literal = #("Board", 1)
kept = #(literal, 2)
table = fill(1000, dict.new)
second = #(table, 1)
fill n known = case n
  0 -> known
  _ -> fill(n - 1, dict.insert(known, n, n * 2))
END
names=$(seq -f 'v%.0f' -s ',' 1 10000 | sed 's/,$//')
echo 'entry = "main"' > "$work/many/aiv.toml"
"$aivk" form modules/main --project "$work/many" exports=main imports=aiv/console grants=Print
"$aivk" form modules/shelf --project "$work/many" "exports=$names"
echo 'main!Print = print("ok")' > "$work/many/src/main.aivl"
awk 'BEGIN { for (i = 1; i <= 10000; i++) printf "v%d = label(%d)\n", i, i
             print "label n = #(\"value\", n, [n, n + 1])" }' > "$work/many/src/shelf.aivl"
"$aivk" build "$work/read" > /dev/null
"$aivk" build "$work/many" > /dev/null
cd "$work"
escript "$here/measure.escript" read/build/main.escript many/build/main.escript
