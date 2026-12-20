#!/bin/sh
# Run from the trusted workspace via "just kit-for PROJECT DESTINATION [javascript]".
set -eu
umask 077
project=${1:?expected a project}
dest=${2:?expected a new directory}
if [ "$#" -gt 3 ]; then
    echo 'Expected a project, a new directory and an optional target.' >&2
    exit 1
fi
# A pure project can also run on OTP. Only an explicit target requests JS.
case ${3:-} in
    '') set -- ;;
    javascript) set -- --target javascript ;;
    *) echo 'Unknown Kit target.' >&2; exit 1 ;;
esac
case "$dest" in
    /*) ;;
    *) dest=$PWD/$dest ;;
esac
if [ -e "$dest" ] || [ -L "$dest" ]; then
    echo 'Choose a new directory for the project Kit.' >&2
    exit 1
fi

# Use the compiler's checked plan. Do not evaluate project text or use
# project-supplied paths for packages. Keep the driver local to this Kit.
unset ERL_LIBS
binary=bin/console/aivk
plan=$("$binary" prepare "$@" --plan -- "$project")
case "$plan" in
    *'"kit":"console"'*) ;;
    *'"kit":"javascript"'*)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk --no-default-features --features javascript
        binary=${CARGO_TARGET_DIR:-target}/release/aivk ;;
    *'"kit":"server"'*)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk
        binary=${CARGO_TARGET_DIR:-target}/release/aivk ;;
    *) echo 'Unrecognized Kit profile.' >&2; exit 1 ;;
esac

# Reserve the destination exclusively. Publish bin/ only after the selected
# compiler agrees with the plan and all requested dependencies pass checks.
mkdir "$dest"
stage=$(mktemp -d "$dest/.prepare.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$stage/bin" "$stage/notices/core"
install -m 755 "$binary" "$stage/bin/aivk"
cp compiler/LICENCE compiler/README.md "$stage/notices/core/"
cp -R compiler/licences "$stage/notices/core/"
kit=$stage/bin/aivk
if [ "$("$kit" prepare "$@" --plan -- "$project")" != "$plan" ]; then
    echo 'The project plan changed during Kit selection.' >&2
    exit 1
fi
result=$("$kit" prepare "$@" -- "$project")
if [ "$("$kit" prepare "$@" --plan -- "$project")" != "$plan" ]; then
    echo 'The project plan changed during installation.' >&2
    exit 1
fi
mv "$stage/notices" "$dest/"
mv "$stage/bin" "$dest/"
printf '%s\n' "$result"
