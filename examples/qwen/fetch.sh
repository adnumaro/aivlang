#!/bin/bash
# Fetch the official, unmodified public checkpoint on the build host, about 1 GB.
# Only with AIV_FETCH=1. Without it, check the files that are already there.
set -euo pipefail
dest=${1:?Provide a model cache directory}
revision=7ae557604adf67be50417f59c2c2f167def9a775
base="https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct/resolve/$revision"
mkdir -p "$dest"
cd "$dest"
stage=$(mktemp -d .weights.XXXXXX)
trap 'rm -r "$stage"' EXIT

verify() { printf '%s  %s\n' "$2" "$1" | shasum -a 256 -c -; }
obtain() {
    local file=$1 digest=$2
    if [[ -f "$file" ]]; then
        verify "$file" "$digest"
        return
    fi
    if [[ ${AIV_OFFLINE:-0} == 1 ]]; then echo "Missing cached $file" >&2; exit 1; fi
    if [[ ${AIV_FETCH:-0} != 1 ]]; then echo "Missing $dest/$file. Set AIV_FETCH=1 to fetch $base/$file" >&2; exit 1; fi
    curl -fsSL --retry 3 --connect-timeout 15 --proto '=https' --proto-redir '=https' \
        "$base/$file" -o "$stage/$file"
    verify "$stage/$file" "$digest"
    mv "$stage/$file" "$file"
}
obtain LICENSE 832dd9e00a68dd83b3c3fb9f5588dad7dcf337a0db50f7d9483f310cd292e92e
obtain tokenizer.json c0382117ea329cdf097041132f6d735924b697924d6f6fc3945713e96ce87539
obtain model.safetensors fdf756fa7fcbe7404d5c60e26bff1a0c8b8aa1f72ced49e7dd0210fe288fb7fe
