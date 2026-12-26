#!/bin/sh
# Measure what it costs to count the calls of a program, and what each way of looking for
# repeated calls finds. Usage: run.sh [cost|hash|memory|request|repeats ...]. AIVK selects a Kit.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
aivk=${AIVK:-$root/bin/aivk}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Keep the Erlang that the Kit gives to the Erlang compiler. The Kit itself does not change.
# The Kit starts it with an environment of its own, so the folder is written in the script.
mkdir "$work/bin" "$work/kept"
cat > "$work/bin/escript" <<END
#!/bin/sh
if [ "\$1" = compile.escript ]; then cp ./aivapp@@*.erl '$work/kept'; fi
exec '$(command -v escript)' "\$@"
END
chmod +x "$work/bin/escript"
keep() {
    mkdir -p "$work/$1/erl"
    PATH="$work/bin:$PATH" "$aivk" build "$2" > "$work/$1/log" 2>&1 || true
    mv "$work/kept"/*.erl "$work/$1/erl/" 2> /dev/null || true
    ls "$work/$1/erl"/*.erl > /dev/null || { cat "$work/$1/log" >&2; exit 1; }
    # The compiled modules of Aiv itself, such as aiv@dict.
    if ls "$2"/build/*.escript > /dev/null 2>&1; then cp "$2"/build/*.escript "$work/$1/program.escript"; fi
}
for name in values savia prisma narrative; do
    mkdir -p "$work/src"
    cp -R "$root/examples/$name" "$work/src/$name"
    rm -rf "$work/src/$name/build"
    # The picture uses the interface library of this repository.
    if [ "$name" = prisma ]; then bash "$root/packages/ui/install.sh" "$work/src/$name" > /dev/null; fi
    keep "$name" "$work/src/$name"
done
for name in cost slow; do
    cp -R "$here/$name" "$work/src/$name"
    keep "$name" "$work/src/$name"
done
cd "$work"
escript "$here/measure.escript" "$@"
