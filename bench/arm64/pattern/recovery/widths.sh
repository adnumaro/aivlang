#!/bin/bash
# Emit each scalar up to U+07FF once, separated by the first three-byte scalar.
set -euo pipefail
alphabet() {
    local point
    printf '%s = "' "$1"
    for ((point=$2; point<=$3; point++)); do
        if ((point > $2)); then printf '\\u{800}'; fi
        printf '\\u{%x}' "$point"
    done
    printf '"\n'
}
alphabet one 0 127
alphabet two 128 2047
