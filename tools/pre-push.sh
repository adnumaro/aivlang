#!/bin/sh
# Search what a push sends for private terms. The search itself is aivk check-private.
#
#   just push-check UPSTREAM   searches HEAD, its branch and its new tags against UPSTREAM
#   just push-hook             installs this file as the pre-push hook of this repository
#
# Git gives the hook the name of the remote and, on standard input, one line for each
# ref: LOCAL_REF LOCAL_ID REMOTE_REF REMOTE_ID. A refusal stops the push.
set -eu
umask 077
export LC_ALL=C
# Git sends an object as it is, also one that refs/replace shows as another.
export GIT_NO_REPLACE_OBJECTS=1
# Every way out but the last line refuses. The messages of Git can hold a name, so
# they are not shown.
said=
fail() { echo "$1" >&2; said=yes; exit 1; }
finish() {
    status=$?
    [ -z "${work:-}" ] || rm -rf "$work"
    [ "$status" -eq 0 ] || [ -n "$said" ] || echo 'Git could not list all that this push sends.' >&2
    [ "$status" -eq 0 ] || echo 'The push is refused.' >&2
}
trap finish EXIT
trap 'exit 1' HUP INT TERM

top=$(git rev-parse --show-toplevel)
state=$(cd "$(git rev-parse --git-dir)" && pwd -P)
common=$(cd "$(git rev-parse --git-common-dir)" && pwd -P)
# The working directory changes below, so a relative path is resolved here.
case "${AIV_PRIVATE_TERMS:-}" in
    none) fail 'A push needs a search, so AIV_PRIVATE_TERMS cannot be none. Ask the operator for the list.' ;;
    ''|/*) ;;
    *) export AIV_PRIVATE_TERMS="$PWD/$AIV_PRIVATE_TERMS" ;;
esac
cd "$top"
# A branch without the Kit's sources uses the Kit of the main checkout.
kit=$top/bin/aivk
[ -x "$kit" ] || kit=${common%/.git}/bin/aivk
[ -x "$kit" ] || fail 'Run just build first. The Kit searches a push for private terms.'

# Inside the Git directory, so that the Kit also refuses a list kept in a checkout.
work=$(mktemp -d "$state/aiv-push.XXXXXX")
mkdir "$work/sent"

# The files of a commit as Git stores them, below the directory $2. With the option
# --stdin only those that standard input names. A link becomes a file with its target.
# The empty tree has no .gitattributes, so no encoding or filter changes the bytes.
empty=$(git hash-object -t tree /dev/null)
files() {
    mkdir -p "$2"
    GIT_INDEX_FILE="$work/index" git read-tree "$1" 2>/dev/null
    GIT_INDEX_FILE="$work/index" GIT_ATTR_SOURCE="$empty" git -c core.symlinks=false \
        -c core.autocrlf=false -c core.attributesFile=/dev/null \
        checkout-index --prefix="$2/" ${3:+-z} "${3:--a}" 2>/dev/null
}

# Search one ref. $3 is what the remote has, as arguments of git rev-list.
sends() {
    id=$1 ref=$2
    shift 2
    printf '%s\n' "$ref" >> "$work/sent/refs"
    # The message of a tag, and of a tag of a tag.
    while [ "$(git cat-file -t "$id")" = tag ]; do
        git cat-file tag "$id" >> "$work/sent/tags"
        id=$(git cat-file tag "$id" | sed -n 's/^object //p;/^$/q')
    done
    [ "$(git cat-file -t "$id")" = commit ] || fail 'Push only branches and tags of commits.'
    [ -e "$work/sent/files/$id" ] || files "$id" "$work/sent/files/$id"
    git rev-list "$id" "$@" > "$work/commits"
    while read -r commit; do
        [ ! -e "$work/sent/commits/$commit" ] || continue
        mkdir -p "$work/sent/commits/$commit"
        # Author, committer, message and every other header.
        git cat-file commit "$commit" > "$work/sent/commits/$commit/commit"
        # A deleted file is not sent. Its text is in the commit that added it.
        git diff-tree -r -m --root --no-commit-id --no-renames --no-ext-diff --diff-filter=d \
            --name-only -z "$commit" > "$work/all"
        # A merge names a file once for each parent.
        sort -zu "$work/all" > "$work/names"
        files "$commit" "$work/sent/commits/$commit/files" --stdin < "$work/names"
    done < "$work/commits"
}

if [ "${1:-}" = --against ]; then
    [ "$#" -eq 2 ] || fail 'Usage: just push-check UPSTREAM'
    base=$(git rev-parse --verify --quiet "$2^{commit}") || fail 'Name a commit that the remote already has, such as origin/main.'
    sends "$(git rev-parse HEAD)" "$(git symbolic-ref --quiet HEAD || echo HEAD)" --not "$base"
    git tag --merged HEAD --no-merged "$base" > "$work/new"
    while IFS= read -r tag; do
        sends "$(git rev-parse "refs/tags/$tag")" "refs/tags/$tag" --not "$base"
    done < "$work/new"
else
    remote=${1:-}
    while read -r _ new ref old; do
        case "$new" in *[!0]*) ;; *) continue ;; esac # A deletion sends nothing.
        case "$old" in
            *[!0]*) if git cat-file -e "$old^{commit}" 2>/dev/null; then sends "$new" "$ref" --not "$old" "--remotes=$remote"; continue; fi ;;
        esac
        # A new ref, or a remote that moved. All that no branch of this remote is known to hold.
        sends "$new" "$ref" --not "--remotes=$remote"
    done
fi
[ -e "$work/sent/refs" ] || exit 0

cd "$work/sent"
answer=$("$kit" check-private -- .) || fail 'A path below commits/ID/files is a file of that commit. commits/ID/commit is its message and author.'
# Only a count of files is a search.
case "$answer" in
    'OK · '[0-9]*) echo "Push searched · $answer" ;;
    *) fail 'The Kit did not search. Run just build.' ;;
esac
