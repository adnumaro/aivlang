#!/bin/bash
# Ask every supported and refused pattern form of patterns.json on OTP and ARM64,
# as a literal, computed and through a helper. A row is [pattern, a text that it
# matches, a text that it does not]. null means that no such text exists.
# Usage: patterns.sh [EMPTY_DIRECTORY]
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
rows=bench/arm64/targets/patterns.json
if [ $# = 1 ]; then stage=$1; else
    mkdir -p target
    stage=$(mktemp -d "$PWD/target/patterns.XXXXXX")
    trap 'rm -r "$stage"' EXIT
fi
mkdir -p "$stage/rule/src" "$stage/literal/src"

# One project holds every form through a helper and the supported ones as a
# literal. A computed pattern arrives with the case.
sed 's/"affordable".*"nested"/"computed", "helped", "literal"/' bench/arm64/targets/edges/aiv.toml > "$stage/rule/aiv.toml"
cp bench/arm64/targets/edges/src/app.aivl "$stage/rule/src/"
echo 'pub type Order { Order(buyer: String, row: Int, text: String, pattern: String) }' > "$stage/rule/src/domain.aivl"
jq -r '
  def rows(name; call): "\(name) order:domain.Order = case order.row",
    (to_entries[] | "  \(.key) -> \(name)_\(.key)(order.text)"), "  _ -> False", "",
    (to_entries[] | "\(name)_\(.key) text:String = \(call)(text, \(.value[0] | @json))", "");
  "computed order:domain.Order = json.matches(order.text, order.pattern)", "",
  "fits text:String pattern:String = json.matches(text, pattern)", "",
  (.supported | rows("literal"; "json.matches")),
  (.supported + .refused | rows("helped"; "fits"))' "$rows" > "$stage/rule/src/rule.aivl"
jq '
  def cases(name; rows): {operation: "rule.\(name)", actor: "order.buyer", cases: [rows | to_entries[] | .key as $row | .value as $r
    | (select($r[1] != null) | [$r[1], true]), (select($r[2] != null) | [$r[2], false])
    | {name: "\($r[0]) · \(.[1])", actor: "ana", given: {order: {row: $row, text: .[0], pattern: $r[0]}}, expect: .[1]}]};
  (.supported + .refused) as $all | [cases("computed"; $all), cases("helped"; $all), cases("literal"; .supported)]' "$rows" > "$stage/cases.json"

# OTP gives the answer that each row states.
"$kit" check-rule "$stage/rule" --cases "$stage/cases.json" > "$stage/otp" || { cat "$stage/otp"; exit 1; }
test "$(jq .ok "$stage/otp")" = true

# ARM64 agrees on every supported row and stops with R118 on every other one.
status=0
"$kit" check-targets "$stage/rule" --cases "$stage/cases.json" 2> "$stage/both" || status=$?
test "$status" = 1
jq -r '.refused as $r | ("computed", "helped") as $way | $r[] | . as $row
  | (select(.[1] != null) | true), (select(.[2] != null) | false) | "rule.\($way) · \($row[0]) · \(.) · 118"' "$rows" > "$stage/expected"
jq -r '.details | (.unfinished[] | "\(.operation) · \(.case.name) · unfinished"),
  (.differences[] | "\(.operation) · \(.case.name) · \(.arm64.stopped // "answered \(.arm64.answer)")")' "$stage/both" > "$stage/seen"
diff -u "$stage/expected" "$stage/seen"

# A literal is refused at its line before anything runs, and only then.
printf "edition = 4\nentry = 'main'\n[modules.main]\nexports = ['main']\nimports = ['aiv/console','aiv/json']\ngrants = ['Print']\n" > "$stage/literal/aiv.toml"
while IFS= read -r pattern; do
    printf 'main!Print =\n  let ok = json.matches("a", %s)\n  ok -> ~p"hit"\n  _ -> ~p"miss"\n' "$pattern" > "$stage/literal/src/main.aivl"
    out=$("$kit" build "$stage/literal" --target aarch64-linux --freestanding 2>&1) && { echo "$pattern was accepted as a literal"; exit 1; }
    case "$out" in N005*"src/main.aivl:2:30"*) ;; *) echo "$pattern: $out"; exit 1 ;; esac
done < <(jq -c '.refused[][0]' "$rows")
jq -r '"\(.supported | length) pattern forms agree and \(.refused | length) are refused, as a literal, computed and through a helper."' "$rows"
