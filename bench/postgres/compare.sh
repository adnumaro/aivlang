#!/bin/sh
# Compare the current workspace with dev.12 from the repository root.
# Use the original script in the dev.13 checkout to replay that comparison.
# sh bench/postgres/compare.sh DEV12_TREE NEW_DIRECTORY
# Use a disposable database. Prepare the historical checkout and source its
# runtime environment first. Only the dev.12 arm uses its library path.
set -eu
: "${AIV_TEST_DATABASE_URL:?Set an isolated test database URL}"
base=$(cd "${1:?Supply a clean dev.12 tree at 5f25510}" && pwd)
grep -qx 'version = "0.2.0-dev.12"' "$base/Cargo.toml"
mkdir "${2:?Supply a fresh result directory}"
out=$(cd "$2" && pwd)
export AIV_DATABASE_URL="$AIV_TEST_DATABASE_URL"
export CARGO_TERM_COLOR=never
# Compile first so that the timed cells never include compilation.
for tree in "$base" .; do
    (cd "$tree" && cargo test --locked --test native_host --no-run)
done
measure() {
    name="$1"
    shift
    for arm do
        tree=.
        case "$arm" in
            dev12) tree="$base"; unset AIV_BENCH_CIPHER ;;
            aes) export AIV_BENCH_CIPHER=aes-256-gcm ;;
            chacha) export AIV_BENCH_CIPHER=chacha20-poly1305 ;;
        esac
        log="$out/$name-$arm.log"
        echo "$name $arm"
        (
            cd "$tree" || exit 1
            if [ "$arm" != dev12 ]; then unset ERL_LIBS; fi
            cargo test --locked --test native_host postgres_http_measurement -- --ignored --nocapture
        ) >"$log" 2>&1 || {
            tail -15 "$log" >&2
            exit 1
        }
        grep -q '^test result: ok. 1 passed' "$log"
        test "$(grep -c '^{' "$log")" -eq 6
    done
}
# All six orders, twice in each position.
measure 1 dev12 aes chacha
measure 2 aes chacha dev12
measure 3 chacha dev12 aes
measure 4 chacha aes dev12
measure 5 dev12 chacha aes
measure 6 aes dev12 chacha
