#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
dest=${1:?Expected an empty staging directory}
mkdir -p "$dest"
[[ -z $(ls -A "$dest") ]] || { echo "Expected an empty staging directory" >&2; exit 1; }
cp -R examples/prisma/{src,contracts,aiv.toml} "$dest/"
bash packages/ui/install.sh "$dest"
