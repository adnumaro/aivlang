#!/bin/sh
# Reconstruct the experimental request-local optimization outside the runtime.
set -eu
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/runtime" "$work/bench/postgres"
cp packages/server/seal.hrl "$work/runtime/"
cp bench/postgres/lookups.escript "$work/bench/postgres/"
patch_file=$PWD/bench/postgres/reuse.patch
cd "$work"
git apply --include=runtime/seal.hrl "$patch_file"
escript bench/postgres/lookups.escript "$@"
