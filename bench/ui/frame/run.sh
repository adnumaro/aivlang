#!/bin/bash
set -euo pipefail
if [[ $# -lt 1 || $# -gt 2 || ! -x "$1" || ${2:-1} != 1 ]]; then
    echo 'Usage: bash bench/ui/frame/run.sh OUTPUT.elf [1]' >&2
    exit 2
fi
elf=$(cd "$(dirname "$1")" && pwd -P)/$(basename "$1")
shift
if [[ $(uname -sm) == 'Linux aarch64' ]]; then
    exec "$elf" "$@"
fi
# A snapshot with no taps must see EOF immediately, even when Docker
# keeps an attached but empty input stream open.
interactive=true
if [[ /dev/fd/0 -ef /dev/null ]]; then interactive=false; fi
exec docker run --rm --pull never --interactive="$interactive" --platform linux/arm64 --network none \
  --read-only --cpus=1 --cap-drop ALL --user 65534:65534 \
  --mount "type=bind,src=$elf,dst=/entry,readonly" \
  --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 "$@"
