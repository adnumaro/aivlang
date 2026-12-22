#!/bin/bash
# Vendor checked Aiv sources into an existing Edition 4 project. The core types
# also fit Edition 5. The components are written in Edition 4.
set -euo pipefail
export LC_ALL=C
unset CDPATH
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
[[ ! -L "$lib/src" && ! -L "$lib/modules.toml" && -f "$lib/modules.toml" ]] || die "Invalid package."
version=$(sed -n '1s/^# Aiv UI //p' "$lib/modules.toml")
[[ -n "$version" ]] || die "Missing package version."

# The Kit uses explicit tables. Reject ambiguous declarations.
sections() {
    awk -v names="${modules[*]}" '
        function fail(reason) {
            print "Aiv UI: " reason > "/dev/stderr"
            failed = 1
            exit 1
        }
        BEGIN {
            count = split(names, order, " ")
            for (i=1; i<=count; ++i) selected[order[i]] = 1
        }
        FNR == 1 { section = ""; root = 1 }
        {
            package_file = (NR == FNR)
            sub(/^[ \t]+/, "")
            sub(/[ \t\r]+$/, "")
            if (!$0 || /^#/) next
            if (/"""|\047\047\047/) fail("Multiline strings require manual installation.")
            if (/^\[/) {
                root = 0
                section = ""
                header = $0
                sub(/[ \t]*#.*/, "", header)
                if (header !~ /^\[[a-zA-Z0-9_.\/-]+\]$/)
                    fail("Use explicit table names or install the modules manually.")
                if (header == "[modules]") fail("Use [modules.NAME] tables.")
                if (header !~ /^\[modules\./) next
                sub(/^\[modules\./, "", header)
                sub(/\]$/, "", header)
                if (header ~ /\./) fail("Use [modules.NAME] tables.")
                if (!(header in selected)) next
                section = header
                if (package_file) expected[section] = $0
                else if (seen[section]++) fail("Duplicate [modules." section "].")
                next
            }
            if (root && !package_file) {
                if (/^edition[ \t]*=[ \t]*4[ \t]*(#.*)?$/) edition++
                if (/^edition[ \t]*=[ \t]*5[ \t]*(#.*)?$/) {
                    if (count > 1) fail("Edition 5 accepts --core only. The components are written in Edition 4.")
                    edition++
                }
                if (/^entry[ \t]*=/) entry++
                if (/^["\047]?modules/) fail("Use [modules.NAME] tables.")
            }
            if (section) {
                if (package_file && !/^(imports|exports) = /) fail("Unexpected package policy.")
                sub(/^exports[ \t]*=[ \t]*\[[ \t]*\]([ \t]*#.*)?$/, "exports = []")
                if (package_file) expected[section] = expected[section] "\n" $0
                else actual[section] = actual[section] "\n" $0
            }
        }
        END {
            if (failed) exit 1
            if (edition != 1 || entry != 1) fail("Expected edition 4 or 5 and an explicit entry.")
            for (i=1; i<=count; ++i) {
                name = order[i]
                if (!(name in expected)) fail("Missing package table for " name ".")
                if (!seen[name]) print "\n" expected[name]
                else if ("[modules." name "]" actual[name] != expected[name])
                    fail("Conflicting [modules." name "]. Compare with modules.toml in the Aiv UI package.")
            }
        }
    ' "$lib/modules.toml" "$1"
}

missing=false
for name in "${modules[@]}"; do
    file=src/$name.aivl
    [[ -f "$lib/$file" && ! -L "$lib/$file" ]] || die "Invalid package source $file."
    [[ ! -L "$file" ]] || die "Symbolic link at $file."
    if [[ -e "$file" ]]; then
        [[ -f "$file" ]] && cmp -s "$lib/$file" "$file" || die "Conflicting $file. Preserve your edits."
    else
        missing=true
    fi
done
extra=$(sections aiv.toml)
if [[ "$missing" == false && -z "$extra" ]]; then
    echo "Aiv UI $version verified."
    exit 0
fi
[[ "$check" == false ]] || die "Missing module sources or manifest sections."

# Stage on the same filesystem. Link only absent sources, never replace one.
stage=$(mktemp -d .aiv-ui.XXXXXXXX)
cleanup() {
    for name in "${modules[@]}"; do
        file=src/$name.aivl
        if [[ ! -L "$file" && "$file" -ef "$stage/$name.aivl" ]] && cmp -s "$file" "$lib/$file"; then
            rm "$file"
        fi
    done
    rm -r "$stage"
}
trap cleanup EXIT
cp -p aiv.toml "$stage/original"
extra=$(sections "$stage/original")
if [[ -n "$extra" ]]; then
    cp -p "$stage/original" "$stage/new"
    printf '\n# Aiv UI %s\n%s\n' "$version" "$extra" >> "$stage/new"
fi
for name in "${modules[@]}"; do
    file=src/$name.aivl
    if [[ ! -e "$file" ]]; then
        cp "$lib/$file" "$stage/$name.aivl"
        ln "$stage/$name.aivl" "$file"
    fi
    [[ ! -L "$file" && -f "$file" ]] && cmp -s "$lib/$file" "$file" || die "Changed during install: $file."
done
[[ ! -L aiv.toml ]] && cmp -s "$stage/original" aiv.toml || die "Manifest changed during install."
if [[ -n "$extra" ]]; then mv "$stage/new" aiv.toml; fi
trap - EXIT
rm -r "$stage"
echo "Installed Aiv UI $version."
