#!/bin/sh
# Run from the trusted workspace via "just kit-for PROJECT DESTINATION".
set -eu
umask 077
project=${1:?expected a project}
dest=${2:?expected a new directory}
case "$dest" in
    /*) ;;
    *) dest=$PWD/$dest ;;
esac
if [ -e "$dest" ] || [ -L "$dest" ]; then
    echo 'Choose a new directory for the project Kit.' >&2
    exit 1
fi

# Reserve the destination exclusively. Publish bin/ only after the selected
# compiler agrees with the plan and all requested dependencies pass checks.
mkdir "$dest"
stage=$(mktemp -d "$dest/.prepare.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM

# Use the compiler's checked plan. Do not evaluate project text or use
# project-supplied paths for packages. Keep the driver local to this Kit.
unset ERL_LIBS
binary=bin/console/aivk
if plan=$("$binary" prepare "$project" --plan 2>"$stage/issue"); then
    cat "$stage/issue" >&2
    case "$plan" in
        *'"kit":"console"'*) profile=console ;;
        *'"kit":"server"'*) profile=server ;;
        *'"kit":"native"'*) profile=native ;;
        *) echo 'Unrecognized Kit profile.' >&2; exit 1 ;;
    esac
elif grep -Fq '"code":"N001"' "$stage/issue"; then
    # The console Kit cannot type-check Machine. Retry only with the
    # trusted native compiler and require its checked plan before preparing.
    profile=native
    plan=
else
    cat "$stage/issue" >&2
    exit 1
fi
case "$profile" in
    server)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk
        binary=${CARGO_TARGET_DIR:-target}/release/aivk ;;
    native)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk --no-default-features --features native
        binary=${CARGO_TARGET_DIR:-target}/release/aivk
        if [ -z "$plan" ]; then
            plan=$("$binary" prepare "$project" --plan)
            case "$plan" in
                *'"kit":"native"'*) ;;
                *) echo 'Expected a checked native Kit plan.' >&2; exit 1 ;;
            esac
        fi
        mkdir -p "$stage/notices/native"
        cp runtime/native/UNICODE-LICENSE.txt "$stage/notices/native/" ;;
esac
mkdir -p "$stage/bin" "$stage/notices/core"
install -m 755 "$binary" "$stage/bin/aivk"
cp compiler/LICENCE compiler/README.md "$stage/notices/core/"
cp -R compiler/licences "$stage/notices/core/"
kit=$stage/bin/aivk
if [ "$("$kit" prepare "$project" --plan)" != "$plan" ]; then
    echo 'The project plan changed during Kit selection.' >&2
    exit 1
fi
result=$("$kit" prepare "$project")
if [ "$("$kit" prepare "$project" --plan)" != "$plan" ]; then
    echo 'The project plan changed during installation.' >&2
    exit 1
fi
mv "$stage/notices" "$dest/"
mv "$stage/bin" "$dest/"
printf '%s\n' "$result"
