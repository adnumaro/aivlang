#!/bin/sh
# Kit build step. A user's project never runs Mix or supplies BEAM code.
set -eu
mkdir -p bin
dest=$(mktemp -d bin/.driver.XXXXXXXX)
trap 'rm -rf "$dest"' EXIT
elixir_lib=$(elixir -e 'IO.write(Path.dirname(:code.lib_dir(:elixir)))')
for app in elixir logger db_connection decimal jason postgrex telemetry; do
    case "$app" in
        elixir|logger) lib="$elixir_lib" ;;
        *) lib=runtime/postgres/_build/dev/lib ;;
    esac
    mkdir -p "$dest/$app/ebin"
    cp "$lib/$app/ebin/$app.app" "$dest/$app/ebin/"
    find "$lib/$app/ebin" -type f -name '*.beam' ! -name '* *' -exec sh -c 'dest=$1; shift; cp "$@" "$dest"' sh "$dest/$app/ebin/" {} +
done
if [ -e bin/aiv-libs ]; then
    mv bin/aiv-libs "$dest.old"
fi
mv "$dest" bin/aiv-libs
rm -rf "$dest.old"
