#!/bin/sh
# Run this on the PR merge result in CI and on the proposed commit locally.
set -eu

candidate() {
    git diff --quiet || { echo 'Stage the intended work and isolate other changes first.' >&2; exit 1; }
    if [ -n "$(git ls-files --others --exclude-standard)" ]; then
        echo 'The working tree has untracked inputs. Isolate them before testing the commit.' >&2
        exit 1
    fi
    git write-tree
}

if [ "$#" -ne 0 ]; then
    [ "$#" -eq 2 ] && [ "$1" = --commit ] && [ -s "$2" ] || {
        echo 'Usage: just round-commit MESSAGE_FILE' >&2
        exit 1
    }
    branch=$(git symbolic-ref --short HEAD)
    [ "$branch" != main ] || { echo 'Use a work branch and a pull request.' >&2; exit 1; }
    parent=$(git rev-parse HEAD)
    tree=$(candidate)
    [ "$tree" != "$(git rev-parse 'HEAD^{tree}')" ] || { echo 'No staged changes.' >&2; exit 1; }
    git diff --cached --check
fi

export INSTA_UPDATE=no
sh tools/rounds-test.sh
node --check packages/http/page.mjs
"${CARGO:-cargo}" test --locked --workspace --exclude aivlang --lib
"${CARGO:-cargo}" test --locked -p aivlang --features javascript \
    --test lists --test beam --test target_edges --test guard_behavior \
    --test access_offline --test access_roles --test delivery --test kit_sources \
    --test web --test web_service --test dev_web --test typed_records
# Compare the values submitted by selects, radio buttons and checkboxes on every PR.
"${CARGO:-cargo}" test --locked -p aivlang --features javascript --test judge --test twice -- choice
# Check the copyable style library, including the diagnostic for each missing tone.
"${CARGO:-cargo}" test --locked -p aivlang --features javascript --test pages -- the_style_library

if [ "$#" -ne 0 ]; then
    [ "$branch" = "$(git symbolic-ref --short HEAD)" ] && [ "$parent" = "$(git rev-parse HEAD)" ] &&
        [ "$tree" = "$(candidate)" ] || {
        echo 'The branch or inputs changed during verification. Run the checks again.' >&2
        exit 1
    }
    git commit -F "$2"
    [ "$tree" = "$(git rev-parse 'HEAD^{tree}')" ] || {
        echo 'A hook changed the commit. Recheck the new tree before pushing.' >&2
        exit 1
    }
fi
