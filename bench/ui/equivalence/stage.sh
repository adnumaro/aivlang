#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
dir=${1:?Expected an empty directory}
mkdir -p "$dir"
[[ -z $(ls -A "$dir") ]] || exit 2
cp -R examples/selector/{src,contracts,aiv.toml} "$dir/"
bash packages/ui/install.sh "$dir"
cp bench/ui/equivalence/journey.aivl "$dir/src/"
bin/aivk form modules/journey --project "$dir" exports=press,advance,at,view,draw,project imports=state,selector,compose,design,layout,ui calls=any
