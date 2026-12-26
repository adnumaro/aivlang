#!/bin/sh
# Count the calls inside a loop whose arguments the loop never changes, from the source only.
# It looks at every project of the repository that the Kit can build, and prints each place.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
aivk=${AIVK:-$root/bin/aivk}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin" "$work/kept"
cat > "$work/bin/escript" <<END
#!/bin/sh
if [ "\$1" = compile.escript ]; then cp ./aivapp@@*.erl '$work/kept'; fi
exec '$(command -v escript)' "\$@"
END
chmod +x "$work/bin/escript"
# The programs for Linux ARM64 give no Erlang, because they need aiv/machine. A module of the
# same name takes its place here. The program never runs, and the count leaves out every
# function whose header names an effect.
machine() {
    (cd "$1/contracts/modules" && find . -name '*.aivf') | sed 's|^\./|modules/|; s|\.aivf$||' | while read -r form; do
        has=$("$aivk" form "$form" --project "$1")
        if echo "$has" | grep -q '^imports=.*aiv/machine'; then
            "$aivk" form "$form" --project "$1" imports-=aiv/machine imports+=machine calls=any > /dev/null
            cp "$here/machine.aivl" "$1/src/machine.aivl"
        fi
        if echo "$has" | grep -q '^grants=.*Machine'; then "$aivk" form "$form" --project "$1" grants-=Machine > /dev/null; fi
    done
    if [ -f "$1/src/machine.aivl" ]; then
        "$aivk" form modules/machine --project "$1" imports=aiv/json "exports=$(sed -n 's/^\([a-z][a-z0-9_]*\).*/\1/p' "$here/machine.aivl" | paste -s -d , -)" > /dev/null
    fi
}
mkdir "$work/src"
cd "$root"
git ls-files '*aiv.toml' | while read -r file; do
    folder=$(dirname "$file")
    name=$(echo "$folder" | tr '/' '-')
    if [ -d "$folder/src" ]; then cp -R "$folder" "$work/src/$name"; rm -rf "$work/src/$name/build"; fi
done
for folder in "$work"/src/*; do
    name=$(basename "$folder")
    if [ -d "$folder/contracts/modules" ]; then machine "$folder"; fi
    rm -f "$work/kept"/*
    if ! PATH="$work/bin:$PATH" "$aivk" build "$folder" > "$work/log" 2>&1; then
        # The interface library of this repository, where a project uses it.
        bash "$root/packages/ui/install.sh" "$folder" > /dev/null 2>&1 || true
        PATH="$work/bin:$PATH" "$aivk" build "$folder" > "$work/log" 2>&1 || true
    fi
    if ls "$work/kept"/*.erl > /dev/null 2>&1; then
        mkdir -p "$work/erl/$name"
        cp "$work/kept"/*.erl "$work/erl/$name/"
        "$aivk" inspect "$folder" --json > "$work/erl/$name/effects.json" 2> /dev/null || true
        cat "$folder"/src/*.aivl "$folder"/src/*/*.aivl > "$work/erl/$name/source" 2> /dev/null || true
    else
        echo "not built: $name · $(grep -oE '[A-Z][0-9]{3} · .*' "$work/log" | head -1 | cut -c1-100)"
    fi
done
escript "$here/places.escript" "$work/erl"
