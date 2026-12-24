#!/bin/bash
# Count the repository's pure rule projects that the ARM64 backend accepts.
# Column 2 is the project as written. Column 3 is its rule under check-targets,
# which moves the rule's modules under a generated console entry.
# Prints one row per project. Never changes a project.
set -uo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
mkdir -p target
stage=$(mktemp -d "$PWD/target/targets-count.XXXXXX")
trap 'rm -r "$stage"' EXIT
rule=bench/escapes/rule
fixtures=tools/cli/tests/fixtures

# The two decisions that tools/cli/tests/check_rule.rs assembles.
decision() {
    mkdir -p "$stage/$1/src"
    echo 'entry = "app"' > "$stage/$1/aiv.toml"
    "$kit" form modules/app --project "$stage/$1" exports=main imports=aiv/console grants=Print
    "$kit" form modules/rule --project "$stage/$1" exports=main imports=domain
    "$kit" form modules/domain --project "$stage/$1" exports=none
    printf 'main!Print = print("never started")\n' > "$stage/$1/src/app.aivl"
    cp "$2" "$stage/$1/src/rule.aivl"
    cp $fixtures/expenses/people.aivl "$stage/$1/src/domain.aivl"
}
decision expenses_sensible $fixtures/expenses/sensible.aivl
decision expenses_inverted $fixtures/expenses/inverted.aivl

code() { grep -o '"code": *"[A-Z0-9]*"' | head -1 | grep -o '[A-Z][0-9]*'; }

row() {
    local project=$1 cases=${2:-} name written checked out
    name=${project#"$stage/"}
    rm -rf "$stage/copy"
    cp -R "$project" "$stage/copy"
    if out=$("$kit" build "$stage/copy" --target aarch64-linux --freestanding 2>&1); then
        written=compiles
    else
        written=$(printf '%s' "$out" | head -1 | cut -d' ' -f1)
    fi
    if [[ -z $cases ]]; then
        checked='no case file'
    elif out=$("$kit" check-targets "$project" --cases "$cases" 2>&1); then
        checked="agree on $(printf '%s' "$out" | grep -o '"cases":[0-9]*' | cut -d: -f2) cases"
    else
        checked="$(printf '%s' "$out" | code) · $(printf '%s' "$out" | grep -o '"message":"[^"]*' | tail -1 | cut -c12- | cut -c1-110)"
    fi
    printf '%s | %s | %s\n' "$name" "$written" "$checked"
}

row $rule/base $rule/wrap2.json
row $rule/cr_base $rule/create_check_deleted.json
row $rule/cr_gone $rule/create_check_deleted.json
row $rule/d_grant $rule/nodenial.json
row $rule/d_let $rule/nodenial.json
row $rule/d_noown $rule/nodenial.json
row $rule/extra_alternative $rule/own_honest.json
row $rule/extra_row $rule/own_honest.json
row $rule/negated $rule/own_honest.json
row $rule/own_copy $rule/own_honest.json
row $rule/own_gone $rule/own_gone_nocases.json
row $rule/r_gone $rule/wrap2.json
row $rule/r_time $rule/noedit.json
row $rule/wanted_listed $rule/own_urgent.json
row $rule/wanted_negated $rule/own_archived.json
row $rule/wanted_pair $rule/own_urgent.json
row $rule/wanted_strangers $rule/own_archived.json
row $rule/wanted_two_values $rule/own_archived.json
row "$stage/expenses_sensible" $fixtures/rule_expenses.json
row "$stage/expenses_inverted" $fixtures/rule_expenses.json
row examples/records $fixtures/rule_records.json
row examples/tasks
