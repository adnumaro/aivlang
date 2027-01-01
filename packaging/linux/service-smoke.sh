#!/bin/sh
# Integration check with sockets and a fresh local PostgreSQL container.
set +x
set -eu
umask 077
fail() { echo "$1" >&2; exit 1; }
if [ "$#" -ne 1 ]; then
    echo 'Usage: packaging/linux/service-smoke.sh AIV_IMAGE' >&2
    exit 64
fi
postgres=postgres:19-alpine@sha256:c11abae8b93955fd349fc6aa13cb13b950b8dd7a9317ed11d48f87446a2e641b
engine=$(docker context inspect --format '{{.Endpoints.docker.Host}}')
case "$engine" in unix://*) ;; *) fail 'Select a local Docker context.' ;; esac
case "${DOCKER_HOST:-}" in ''|unix://*) ;; *) fail 'Use a local Docker socket.' ;; esac
platform=$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$1")
case "$platform" in linux/arm64|linux/amd64) ;; *) fail 'Expected a Linux Kit image.' ;; esac

work=$(mktemp -d "${TMPDIR:-/tmp}/aiv-linux.XXXXXXXX")
cleanup() {
    result=$?
    trap - EXIT
    trap '' HUP INT TERM
    for file in "$work/app" "$work/db"; do
        if [ -s "$file" ]; then
            docker rm -fv "$(cat "$file")" >/dev/null || result=1
        fi
        if [ -f "$file" ]; then rm "$file" || result=1; fi
    done
    rmdir "$work" || result=1
    exit "$result"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# No host ports, data mounts or credentials in Docker run arguments.
docker run -d --platform "$platform" --cidfile "$work/db" --network none --tmpfs /var/lib/postgresql \
    --entrypoint sh "$postgres" -ec '
        password=$(od -An -N32 -tx1 /dev/urandom | tr -d " \n")
        test "${#password}" -eq 64
        export POSTGRES_PASSWORD="$password"
        exec docker-entrypoint.sh postgres -c listen_addresses=127.0.0.1
    ' >/dev/null
db=$(cat "$work/db")
i=0
until docker exec "$db" pg_isready -q -h 127.0.0.1 -U postgres; do
    i=$((i + 1))
    [ "$i" -le 60 ] || fail 'PostgreSQL startup timed out.'
    sleep 1
done
psql() {
    docker exec -i "$db" psql -XqAt -v ON_ERROR_STOP=1 -U postgres "$@"
}
[ "$(psql -c "SELECT current_setting('server_version_num')::int / 10000")" = 19 ] ||
    fail 'Expected PostgreSQL 19.'
owner=$(openssl rand -hex 24)
service=$(openssl rand -hex 24)
if ! psql >/dev/null 2>&1 <<SQL
CREATE ROLE deploy LOGIN NOINHERIT PASSWORD '$owner';
CREATE ROLE aiv_tasks LOGIN NOINHERIT PASSWORD '$service';
CREATE DATABASE tasks OWNER deploy;
SQL
then
    fail 'Could not provision the disposable database.'
fi

# Pass only generated hex passwords through stdin. Keep the directory, key
# and HTTP token inside the non-root Kit container.
{
    printf 'owner=%s\nservice=%s\n' "$owner" "$service"
    cat <<'APP'
# Parse the whole script before any subprocess can read from stdin.
{
set -eu
umask 077
export AIV_PRIVATE_TERMS=none
test "$(id -u)" -ne 0
cd /work
aivk new tasks --web
aivk prepare tasks
aivk bundle tasks --out service
env -u ERL_LIBS escript service/app.escript --check
aivk inspect tasks --json > inspect.json
export AIV_IDENTITY_FILE=/work/identity.json
export ERL_CRASH_DUMP_SECONDS=0
export AIV_KEY_FILE=/work/root.key
aivk key new "$AIV_KEY_FILE" --postgres tasks
erl -noshell -eval '
    {ok, Bytes} = file:read_file("inspect.json"),
    #{<<"access">> := #{<<"policy">> := Policy}} = json:decode(Bytes),
    Random = fun() -> binary:encode_hex(crypto:strong_rand_bytes(32), lowercase) end,
    Token = Random(),
    Digest = binary:encode_hex(crypto:hash(sha256, Token), lowercase),
    Record = #{owner => <<"alice">>, members => [], editors => [], revision => 0, approvals => []},
    Grants = #{namespace => <<"tasks">>, policy => Policy, tokens => #{Digest => <<"alice">>},
               records => #{demo => Record}},
    ok = file:write_file("identity.json", json:encode(Grants)),
    ok = file:write_file("token", Token),
    halt().'
export AIV_ADMIN_DATABASE_URL="postgresql://deploy:${owner:?}@127.0.0.1:5432/tasks"
aivk deploy tasks --postgres tasks
aivk grants tasks --postgres tasks --expect 0
unset owner AIV_ADMIN_DATABASE_URL
export AIV_DATABASE_URL="postgresql://aiv_tasks:${service:?}@127.0.0.1:5432/tasks"
unset service
env -u ERL_LIBS escript service/app.escript --postgres tasks --port 9186 >address &
pid=$!
i=0
until [ -s address ]; do
    i=$((i + 1))
    if ! kill -0 "$pid" 2>/dev/null || [ "$i" -gt 60 ]; then
        echo 'Aiv task service failed to start.' >&2
        exit 1
    fi
    sleep 1
done
test "$(head -n 1 address)" = http://127.0.0.1:9186/

# OTP supplies the HTTP client. Match the entire receipt for both calls.
(
    unset AIV_DATABASE_URL AIV_KEY_FILE AIV_IDENTITY_FILE
    erl -noshell -eval '
        ok = logger:set_primary_config(level, none),
        {ok, _} = application:ensure_all_started(inets),
        {ok, Token} = file:read_file("token"),
        Headers = [{"authorization", "Bearer " ++ binary_to_list(Token)}],
        Task = #{title => <<"Shelves">>, status => <<"Open">>, effort => 9, notes => <<"Private">>},
        Body = iolist_to_binary(json:encode(#{id => <<"create">>, version => 0, value => Task})),
        Put = {"http://127.0.0.1:9186/tasks/demo", Headers, "application/json", Body},
        Receipt = #{<<"commit">> => true, <<"key">> => <<"demo">>,
                    <<"id">> => <<"create">>, <<"version">> => 1},
        try lists:foreach(fun(_) ->
            {ok, {{_, 200, _}, _, Reply}} =
                httpc:request(put, Put, [{timeout, 10000}], [{body_format, binary}]),
            Receipt = json:decode(Reply)
        end, [1, 2])
        catch _:_ -> io:put_chars(standard_error, "Task write or retry failed.\n"), halt(1) end,
        halt().'
)
aivk audit tasks --postgres tasks --deep --active
} </dev/null
APP
} | docker run --pull never --platform "$platform" --cidfile "$work/app" --init -i \
    --network "container:$db" --read-only --tmpfs /tmp \
    --tmpfs /work:uid=10001,gid=10001,mode=0700 --entrypoint sh "$1" -s

rows=$(psql -d tasks -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')
[ "$rows" = 1 ] || fail 'Expected one stored revision after the retry.'
echo 'PostgreSQL 19 and Aiv on Linux passed. Two HTTP writes produced one verified revision.'
