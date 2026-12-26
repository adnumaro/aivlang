#!/bin/bash
# Local filesystem tests only. Never install into a tracked project.
set -euo pipefail
cd "$(dirname "$0")/../.."
work=$(mktemp -d "${TMPDIR:-/tmp}/aiv-ui.XXXXXXXX")
trap 'rm -r "$work"' EXIT
base="$work/initial project"
mkdir -p "$base/src"
printf 'entry = "main"\n' > "$base/aiv.toml"
printf 'main = 42\n' > "$base/src/main.aivl"
install_ui() { bash packages/ui/install.sh "$@"; }
refuse() {
    if install_ui "$@" > "$work/log" 2>&1; then
        echo "Unexpected success: $*" >&2
        exit 1
    fi
    grep -q '^Aiv UI:' "$work/log" || { cat "$work/log" >&2; exit 1; }
}

client="$work/fresh copy"
cp -R "$base" "$client"
refuse "$client" --check
diff -r "$base" "$client"
install_ui "$client"
for name in ui design compose layout; do
    cmp "packages/ui/src/$name.aivl" "$client/src/$name.aivl"
    cmp "packages/ui/contracts/modules/$name.aivf" "$client/contracts/modules/$name.aivf"
done
cmp "$base/src/main.aivl" "$client/src/main.aivl"
cmp "$base/aiv.toml" "$client/aiv.toml"
cp -R "$client" "$work/snapshot"
install_ui "$client" --check
install_ui "$client"
diff -r "$work/snapshot" "$client"

# A copied package works from an unrelated directory with only standard tools.
mkdir "$work/Aiv UI" "$work/tools"
cp -R packages/ui/{install.sh,contracts,src} "$work/Aiv UI/"
cp -R "$base" "$work/detached"
for tool in cmp cp dirname ln mkdir mktemp rm rmdir; do
    ln -s "$(type -P "$tool")" "$work/tools/$tool"
done
(
    cd "$work"
    export PATH="$PWD/tools"
    /bin/bash "./Aiv UI/install.sh" detached
    /bin/bash "./Aiv UI/install.sh" detached --check
)
diff -r "$client" "$work/detached"

# Each selection can be extended in place without touching existing modules.
cp -R "$base" "$work/subset"
install_ui "$work/subset" --core
install_ui "$work/subset" --core --check
test ! -e "$work/subset/src/design.aivl"
refuse "$work/subset" --components --check
install_ui "$work/subset" --components
install_ui "$work/subset" --components --check
test ! -e "$work/subset/src/layout.aivl"
refuse "$work/subset" --check
install_ui "$work/subset"
install_ui "$work/subset" --check
diff -r "$client/src" "$work/subset/src"
diff -r "$client/contracts" "$work/subset/contracts"

# Check the actual example read-only, then upgrade a scratch copy.
cmp packages/ui/src/ui.aivl examples/savia/src/ui.aivl
install_ui examples/savia --core --check
mkdir "$work/example"
cp -R examples/savia/{aiv.toml,contracts,src} "$work/example/"
install_ui "$work/example"
install_ui "$work/example" --check

# Test conflicts both before installation and after an intentional local edit.
for fixture in source policy edited; do
    project="$work/$fixture"
    if [[ $fixture == edited ]]; then cp -R "$client" "$project"; else cp -R "$base" "$project"; fi
    case "$fixture" in
        source|edited) printf '// Local edits\n' >> "$project/src/layout.aivl" ;;
        # Another contract for the same module.
        policy)
            mkdir -p "$project/contracts/modules"
            cp packages/ui/contracts/modules/compose.aivf "$project/contracts/modules/layout.aivf" ;;
    esac
    cp -R "$project" "$work/before-$fixture"
    refuse "$project"
    refuse "$project" --check
    diff -r "$work/before-$fixture" "$project"
done

cp -R "$base" "$work/links"
ln -s "$work/links" "$work/alias"
refuse "$work/alias/"
refuse "$work/alias/."
diff -r "$base" "$work/links"
mkdir "$work/links/contracts"
cp -R "$work/links" "$work/linked"
for item in aiv.toml contracts src; do
    mv "$work/links/$item" "$work/original"
    ln -s "$work/original" "$work/links/$item"
    refuse "$work/links"
    test -L "$work/links/$item"
    rm "$work/links/$item"
    mv "$work/original" "$work/links/$item"
    diff -r "$work/linked" "$work/links"
done
ln -s "$work/missing" "$work/links/src/layout.aivl"
refuse "$work/links"
test ! -e "$work/missing"
test -L "$work/links/src/layout.aivl"
rm "$work/links/src/layout.aivl"
diff -r "$work/linked" "$work/links"
echo "Aiv UI installation checks passed."
