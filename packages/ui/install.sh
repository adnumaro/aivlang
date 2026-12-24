#!/bin/bash
# Vendor checked Aiv sources and their forms into an existing project.
set -euo pipefail
export LC_ALL=C
unset CDPATH
version=0.1.0
die() { echo "Aiv UI: $*" >&2; exit 1; }
usage() { echo "Usage: bash \"$0\" PROJECT [--core | --components] [--check]" >&2; exit 2; }
[[ $# -ge 1 && -n "$1" && "$1" != --* ]] || usage
project=$1
shift
modules=(ui design compose layout)
check=false
for option in "$@"; do
    case "$option" in
        --core) [[ ${#modules[@]} == 4 ]] || usage; modules=(ui) ;;
        --components) [[ ${#modules[@]} == 4 ]] || usage; modules=(ui design compose) ;;
        --check) [[ "$check" == false ]] || usage; check=true ;;
        *) usage ;;
    esac
done

lib=$(cd "$(dirname "$0")" && pwd -P)
while [[ "$project" != / && ( "$project" == */ || "$project" == */. ) ]]; do
    project=${project%/.}
    project=${project%/}
    [[ -n "$project" ]] || project=/
done
[[ ! -L "$project" && -d "$project" ]] || die "Expected a regular project directory."
cd -- "$project"
[[ ! -L src && -d src ]] || die "Expected a regular src/ directory."
[[ ! -L aiv.toml && -f aiv.toml ]] || die "Expected a regular aiv.toml."

# A module is its source and its form. Both are copied byte for byte.
files=()
for name in "${modules[@]}"; do
    files+=("src/$name.aivl" "contracts/modules/$name.aivf")
done
for folder in contracts contracts/modules; do
    [[ ! -L "$folder" && ( ! -e "$folder" || -d "$folder" ) ]] || die "Expected a regular $folder/ directory."
    [[ ! -L "$lib/$folder" ]] || die "Invalid package."
done
[[ ! -L "$lib/src" ]] || die "Invalid package."
missing=()
for file in "${files[@]}"; do
    [[ -f "$lib/$file" && ! -L "$lib/$file" ]] || die "Invalid package file $file."
    [[ ! -L "$file" ]] || die "Symbolic link at $file."
    if [[ -e "$file" ]]; then
        [[ -f "$file" ]] && cmp -s "$lib/$file" "$file" || die "Conflicting $file. Preserve your edits."
    else
        missing+=("$file")
    fi
done
if [[ ${#missing[@]} == 0 ]]; then
    echo "Aiv UI $version verified."
    exit 0
fi
[[ "$check" == false ]] || die "Missing ${missing[*]}."

# Stage on the same filesystem. Link only absent files, never replace one.
stage=$(mktemp -d .aiv-ui.XXXXXXXX)
folders=()
cleanup() {
    for file in "${missing[@]}"; do
        if [[ ! -L "$file" && "$file" -ef "$stage/$file" ]] && cmp -s "$file" "$lib/$file"; then
            rm "$file"
        fi
    done
    for folder in ${folders[@]+"${folders[@]}"}; do rmdir "$folder" 2>/dev/null || true; done
    rm -r "$stage"
}
trap cleanup EXIT
mkdir -p "$stage/src" "$stage/contracts/modules"
for folder in contracts contracts/modules; do
    if [[ ! -d "$folder" ]]; then
        mkdir "$folder"
        folders=("$folder" ${folders[@]+"${folders[@]}"})
    fi
done
for file in "${missing[@]}"; do
    cp "$lib/$file" "$stage/$file"
    ln "$stage/$file" "$file"
done
for file in "${files[@]}"; do
    [[ ! -L "$file" && -f "$file" ]] && cmp -s "$lib/$file" "$file" || die "Changed during install: $file."
done
trap - EXIT
rm -r "$stage"
echo "Installed Aiv UI $version."
