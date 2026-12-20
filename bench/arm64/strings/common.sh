# Shared by the portable checks and the separate, opt-in NFC control.
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
mkdir -p target
fixture=bench/arm64/strings
flags=(--target aarch64-linux --freestanding)
run_arm() {
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        "$1"
    else
        docker run --rm --pull=never --platform linux/arm64 --network none --read-only \
            --cpus=1 --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
            --mount "type=bind,src=$1,dst=/entry,readonly" \
            --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
    fi
}

# Independent UTF-8 bytes. Never put output containing NUL into shell variables.
expected() {
    printf '\xc3\xa9\n'
    if [[ $1 == nfc ]]; then printf '\xc3\xa9\n\xc3\xa9\n'
    else printf 'e\xcc\x81\ne\xcc\x81\n'; fi
    printf '\xe6\x9d\xb1\xe4\xba\xac\n\xf0\x9f\x98\x80\n'
    printf '\xf0\x9f\x91\xa9\xe2\x80\x8d\xf0\x9f\x92\xbb\n'
    if [[ $1 == nfc ]]; then printf '\xea\xb0\x80\n'
    else printf '\xe1\x84\x80\xe1\x85\xa1\n'; fi
    printf '1234567\x00\xf0\x9f\x8c\x8dabcd\n\xef\xbf\xbd\n\xf4\x8f\xbf\xbf\n'
}
