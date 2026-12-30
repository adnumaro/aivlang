#!/bin/sh
set -eu
export INSTA_UPDATE=no
. tools/test-groups.sh
profile=--offline
# These tests of the PostgreSQL package open loopback sockets. `just test` runs them.
"${CARGO:-cargo}" test --workspace --locked --offline --exclude aivlang -- --skip http::tests
set -- --lib --bins
for file in tools/cli/tests/*.rs; do
    name=$(basename "$file" .rs)
    case "$name" in
        infra_*|outbound_tls|delivery_postgres|access_postgres|embedded_postgres|dispatch|entity_storage|native_host|people_postgres|privacy_postgres|history_import|shards|shard_load|shard_moves|rebalance|move_rooms|transfer|page_script|serve_site) continue ;;
    esac
    case " $first_group $second_group " in *" $name "*) continue ;; esac
    set -- "$@" --test "$name"
done
"${CARGO:-cargo}" test -p aivlang --locked --offline "$@"
test_pair first_local second_local
sh tools/test-disconnected.sh
"${CARGO:-cargo}" test -p aivlang --locked --offline --no-default-features --features javascript --test javascript --test kit_sources --test prepare
