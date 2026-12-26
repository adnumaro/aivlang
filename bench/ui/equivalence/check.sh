#!/bin/bash
# OTP by default. Never mutate the library or application in place.
set -euo pipefail
cd "$(dirname "$0")/../../.."
here=bench/ui/equivalence
mkdir -p target
dir=$(mktemp -d "$PWD/target/equivalence.XXXXXXXX")
trap 'rm -r "$dir"' EXIT
bash "$here/stage.sh" "$dir"
case "${1:-}" in
    --pixels) bash "$here/native/check.sh" "$dir"; exit ;;
    --dom) bash "$here/dom.sh" "$dir"; exit ;;
    ""|--js|--arm64) ;;
    *) echo 'Usage: check.sh [--js|--arm64|--pixels|--dom]' >&2; exit 2 ;;
esac
cp "$here"/{checks,patch,slots}.aivl "$dir/src/"
bin/aivk form modules/slots --project "$dir" exports=none imports=design
bin/aivk form modules/patch --project "$dir" exports=update,content,handle imports=design,slots
bin/aivk form modules/checks --project "$dir" exports=main imports=journey,patch,state,layout,design calls=any
entry=checks
if [[ ${1:-} != --js ]]; then
    entry=runner
    cp bench/ui/oracle/runner.aivl "$dir/src/"
    bin/aivk form modules/runner --project "$dir" exports=main imports=checks,aiv/console calls=any grants=Print
fi
sed "s/^entry = \"selector\"/entry = \"$entry\"/" "$dir/aiv.toml" > "$dir/checked"
mv "$dir/checked" "$dir/aiv.toml"
run() {
    case "${1:-}" in
        --js)
            "${AIVK:-$PWD/bin/javascript/aivk}" build "$dir" --target javascript >&2 || return 1
            (cd "$dir/build/js" && node --input-type=module -e 'import {main} from "./checks.mjs"; console.log(main())')
            ;;
        --arm64)
            "${AIVK:-$PWD/bin/native/aivk}" build "$dir" --target aarch64-linux --freestanding >&2 || return 1
            bash bench/ui/frame/run.sh "$dir/build/runner.elf" </dev/null
            ;;
        *) "${AIVK:-$PWD/bin/aivk}" run "$dir" ;;
    esac
}
actual=$(run "$@")
echo "$actual"
test "$actual" = equivalence-ok
sed 's/a == b \&\& k == j/index == position/' "$here/patch.aivl" > "$dir/src/patch.aivl"
mutant=$(run "$@")
echo "Positional identity control: $mutant"
test "$mutant" = identity-failed
sed 's/a == b \&\& k == j/k == j/' "$here/patch.aivl" > "$dir/src/patch.aivl"
collision=$(run "$@")
echo "Key-only identity control: $collision"
test "$collision" = identity-failed
sed 's/before.item == item ->/before.handle > 0 ->/' "$here/patch.aivl" > "$dir/src/patch.aivl"
stale=$(run "$@")
echo "Skipped update control: $stale"
test "$stale" = rebuild-failed
