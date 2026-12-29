#!/bin/sh
# Load the builder's archive under Linux OTP with no Kit or application mount.
set -eu
umask 077
cd "$(dirname "$0")/../.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
kit=${AIVK:-bin/aivk}
"$kit" new "$work/app" --web
AIV_PRIVATE_TERMS=none "$kit" bundle "$work/app" --out "$work/service"
image=erlang:29-slim@sha256:bef861ec135904f9e0e3db5544764ae70e2b537c0ca2eb6cab24f19365497288
docker run --rm --network none --read-only --tmpfs /tmp:rw,nosuid,nodev \
    --cap-drop ALL --security-opt no-new-privileges --user 10001:10001 \
    -e LANG=C.UTF-8 -e HOME=/tmp -i --entrypoint sh "$image" -ec '
    cd /tmp
    unset ERL_LIBS
    for name in aivk elixir mix cargo; do
        if command -v "$name"; then exit 1; fi
    done
    cat >app.escript
    test "$(escript app.escript --check)" = OK
    echo "Bundle passed on Linux $(uname -m) with OTP only."
' < "$work/service/app.escript"
