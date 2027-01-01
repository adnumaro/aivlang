#!/bin/bash
# A dedicated cluster, synthetic data and throwaway keys. No user URL is used.
set -euo pipefail
export AIV_PRIVATE_TERMS=none
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_KEY_FILE
export POSTGRES_PASSWORD="$(openssl rand -hex 24)"
export BOOKING_PASSWORD="$(openssl rand -hex 24)"
test "${#POSTGRES_PASSWORD}" -eq 48 && test "${#BOOKING_PASSWORD}" -eq 48 || exit 1
cluster=$(docker run --rm -d -e POSTGRES_PASSWORD -e POSTGRES_USER=owner \
    -e POSTGRES_DB=original -p 127.0.0.1::5432 postgres:19-alpine)
keys=$(mktemp -d)
trap 'docker stop "$cluster" >/dev/null; rm -rf "$keys"' EXIT
port=$(docker port "$cluster" 5432/tcp | cut -d: -f2)
for _ in {1..100}; do
    if docker exec "$cluster" pg_isready -qh 127.0.0.1 -U owner -d original; then break; fi
    sleep .2
done
docker exec -i -e BOOKING_PASSWORD "$cluster" psql -X -v ON_ERROR_STOP=1 -U owner -d original <<'SQL'
\getenv pass BOOKING_PASSWORD
CREATE ROLE aiv_booking LOGIN NOINHERIT PASSWORD :'pass';
CREATE DATABASE restored;
SQL
owner_url="postgresql://owner:$POSTGRES_PASSWORD@127.0.0.1:$port/original"
app_url="postgresql://aiv_booking:$BOOKING_PASSWORD@127.0.0.1:$port"
unset POSTGRES_PASSWORD BOOKING_PASSWORD
project=examples/booking
bin/aivk build "$project"
for name in root other; do bin/aivk key new "$keys/$name" --postgres restore_trial >/dev/null; done
AIV_ADMIN_DATABASE_URL="$owner_url" AIV_KEY_FILE="$keys/root" \
    bin/aivk deploy "$project" --postgres restore_trial
unset owner_url
request='{"id":"test-request","key":"test-booking","version":0,"value":{"stage":"Held","items":[{"sku":"private-item","units":3}]}}'
probe() {
    printf '%s\n' "$request" '{"key":"test-booking"}' |
        AIV_DATABASE_URL="$app_url/$1" AIV_KEY_FILE="$keys/root" \
        escript "$project/build/reserve.escript" --postgres restore_trial
}
before=$(probe original)
jq -se 'length == 2 and .[0].commit and .[1].version == 1 and
        .[1].value.items[0].sku == "private-item"' <<<"$before" >/dev/null
# Stream the logical backup into a second database. The root stays on the client.
docker exec "$cluster" pg_dump -U owner -d original |
    docker exec -i "$cluster" psql -X -q -v ON_ERROR_STOP=1 -U owner -d restored >/dev/null
check_history() {
    AIV_DATABASE_URL="$app_url/restored" bin/aivk audit "$project" --postgres restore_trial --deep --json
}
expect_error() {
    local report
    if report=$(check_history 2>&1); then exit 1; fi
    jq -e --arg part "$1" '.code == "P403" and (.message | contains($part))' <<<"$report" >/dev/null
}
expect_error 'Set AIV_KEY_FILE to the absolute path'
AIV_KEY_FILE="$keys/other" expect_error 'is not the one that wraps the keys'
AIV_KEY_FILE="$keys/root" check_history | jq -e '.ok and .history_rows == 1' >/dev/null
test "$(probe restored)" = "$before"
AIV_KEY_FILE="$keys/root" check_history | jq -e '.ok and .history_rows == 1' >/dev/null
echo 'Restore passed. Missing and wrong keys rejected. Original key recovered value and receipt with one row.'
