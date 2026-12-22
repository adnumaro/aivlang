#!/bin/bash
# Compile identical Edition 4 sources for OTP and freestanding Linux ARM64.
set -euo pipefail
cd "$(dirname "$0")/../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
mkdir -p target
stage=$(mktemp -d "$PWD/target/aiv-portable.XXXXXX")
trap 'rm -r "$stage"' EXIT

arm64() {
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        "$1"
    else
        docker run --rm --pull=never --platform linux/arm64 --network none --read-only \
            --cpus=1 --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
            --mount "type=bind,src=$1,dst=/entry,readonly" \
            --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
    fi
}

pair() {
    local project="$stage/$1" status=0
    mkdir -p "$project/src"
    cp "bench/arm64/portable/$1.aivl" "$project/src/main.aivl"
    cat > "$project/aiv.toml" <<'END'
edition = 4
entry = "main"
[modules.main]
exports = ["main"]
grants = ["Print"]
END
    if [[ $1 == view ]]; then
        cp bench/arm64/portable/domain.aivl "$project/src/"
        cat >> "$project/aiv.toml" <<'END'
imports = ["aiv/console","aiv/json","domain"]
[modules.domain]
exports = []
END
    else
        echo 'imports = ["aiv/console"]' >> "$project/aiv.toml"
    fi
    "$kit" build "$project"
    escript "$project/build/main.escript" > "$project/otp"
    "$kit" build "$project" --target aarch64-linux --freestanding
    arm64 "$project/build/main.elf" > "$project/arm" || status=$?
    [[ $status == "$2" ]] || { echo "$1 returned $status on ARM64, expected $2" >&2; exit 1; }
}

pair view 0
printf '%s\n' 'ready 東京 🌍' 'pinned café' 'empty' 'frozen café' > "$stage/expected"
diff -u "$stage/expected" "$stage/view/otp"
diff -u "$stage/view/otp" "$stage/view/arm"
echo 'OTP and ARM64 agree on typed actions, record updates, Unicode and both error variants.'

pair overflow 123
echo 9223372036854775808 > "$stage/exact"
diff -u "$stage/exact" "$stage/overflow/otp"
test ! -s "$stage/overflow/arm"
echo 'OTP computed 9223372036854775808. ARM64 detected signed overflow and exited 123 before printing.'
