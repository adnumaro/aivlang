#!/bin/sh
# Build the pinned BEAM driver from an isolated Mix project. Existing _build,
# dependencies, and stray BEAM modules must never enter a new distribution.
set -eu
mkdir -p bin
work=$(mktemp -d)
dest=$(mktemp -d bin/.driver.XXXXXXXX)
trap 'rm -rf "$work" "$dest"' EXIT
cp packages/postgres/mix.exs packages/postgres/mix.lock "$work/"
(
    cd "$work"
    export MIX_ENV=prod
    unset ERL_LIBS MIX_BUILD_PATH MIX_BUILD_ROOT MIX_DEPS_PATH
    mix deps.get --only prod --check-locked
    mix deps.compile
)
elixir_lib=$(elixir -e 'IO.write(Path.dirname(:code.lib_dir(:elixir)))')
for app in elixir logger db_connection decimal jason postgrex telemetry; do
    case "$app" in
        elixir|logger) lib="$elixir_lib" ;;
        *) lib="$work/_build/prod/lib" ;;
    esac
    mkdir -p "$dest/$app/ebin"
    cp "$lib/$app/ebin/$app.app" "$lib/$app"/ebin/*.beam "$dest/$app/ebin/"
done
if [ -e bin/aiv-libs ]; then
    mv bin/aiv-libs "$dest.old"
fi
if ! mv "$dest" bin/aiv-libs; then
    if [ -e "$dest.old" ]; then mv "$dest.old" bin/aiv-libs; fi
    exit 1
fi
rm -rf "$dest.old"
