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

# Use only checked plans from the trusted Kit. Do not evaluate project text or
# use project-supplied paths for packages. Ignore libraries from the build
# host. An explicit client request must never fall back to another target or
# start a driver installation.
unset ERL_LIBS
binary=bin/console/aivk
if [ "$#" -gt 0 ]; then
    plan=$("$binary" prepare "$@" --plan -- "$project")
    case "$plan" in
        *'"kit":"javascript"'*) ;;
        *) echo 'Expected a checked JavaScript Kit plan.' >&2; exit 1 ;;
    esac
fi

# Reserve the destination exclusively. Publish bin/ only after the selected
# compiler agrees with the plan and all requested dependencies pass checks.
mkdir "$dest"
stage=$(mktemp -d "$dest/.prepare.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
trap 'exit 1' HUP INT TERM

if [ "$#" -gt 0 ]; then
    profile=javascript
elif plan=$("$binary" prepare --plan -- "$project" 2>"$stage/issue"); then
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
    javascript)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk --no-default-features --features javascript
        binary=${CARGO_TARGET_DIR:-target}/release/aivk ;;
    server)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk
        binary=${CARGO_TARGET_DIR:-target}/release/aivk ;;
    native)
        "${CARGO:-cargo}" build --release --locked -p aivlang --bin aivk --no-default-features --features native
        binary=${CARGO_TARGET_DIR:-target}/release/aivk
        if [ -z "$plan" ]; then
            plan=$("$binary" prepare --plan -- "$project")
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
