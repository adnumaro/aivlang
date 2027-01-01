#!/bin/bash
# Time a list in a blog with many posts, and an activation that reads all of them. While that
# runs, a visitor asks for one post again and again, and the script counts the answers.
# It starts one disposable PostgreSQL 19 and removes it. Needs Docker, OTP, curl, jq, openssl.
# Usage: bash bench/grants/many.sh [POSTS] [REQUESTS]. AIVK names another Kit, and
# FROM the commit whose examples/blog it can read.
# It declares no private terms, because it deploys nothing but a copy of examples/blog.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
kit=${AIVK:-$PWD/bin/aivk}
posts=${1:-1000}
times=${2:-100}
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_IDENTITY_FILE AIV_TRACE
run=$(mktemp -d)
run=$(cd "$run" && pwd -P)
container='' pid=''
finish() {
    if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
    if [ -n "$container" ]; then docker stop "$container" >/dev/null || true; fi
    rm -rf "$run"
}
trap finish EXIT
random() { openssl rand -hex 32; }
sha() { printf %s "$1" | shasum -a 256 | cut -c1-64; }
now() { perl -MTime::HiRes=time -e 'printf "%.3f", time'; }

POSTGRES_PASSWORD=$(random)
login=$(random)
export POSTGRES_PASSWORD
container=$(docker run --pull=never --rm -d -e POSTGRES_PASSWORD -e POSTGRES_DB=many -p 127.0.0.1::5432 postgres:19-alpine)
port=$(docker port "$container" 5432/tcp | cut -d: -f2)
until docker exec "$container" pg_isready -q -h 127.0.0.1 -d many; do sleep 1; done
sql() { docker exec -i "$container" psql -X -q -A -t -v ON_ERROR_STOP=1 -U postgres -d many "$@"; }
sql -o /dev/null <<SQL
CREATE ROLE deployer LOGIN PASSWORD '$login';
CREATE ROLE aiv_blog LOGIN PASSWORD '$login';
GRANT CREATE ON DATABASE many TO deployer;
SQL
AIV_ADMIN_DATABASE_URL="postgresql://deployer:$login@127.0.0.1:$port/many"
AIV_DATABASE_URL="postgresql://aiv_blog:$login@127.0.0.1:$port/many"
AIV_KEY_FILE=$run/blog.key
"$kit" key new "$AIV_KEY_FILE" --postgres blog >/dev/null
owner=$(random)
# Everything here is disposable and never published.
export AIV_ADMIN_DATABASE_URL AIV_DATABASE_URL AIV_KEY_FILE AIV_PRIVATE_TERMS=none
printf 'header = "Authorization: Bearer %s"\nheader = "Content-Type: application/json"\n' "$owner" > "$run/owner"
app=$run/blog
mkdir "$app"
if [ "${FROM:-}" ]; then
    git archive "$FROM" examples/blog | tar -x -C "$app" --strip-components 2
else
    cp -R examples/blog/. "$app"
fi
"$kit" deploy "$app" --postgres blog >/dev/null
"$kit" grants "$app" --postgres blog --expect 0 >/dev/null
sha "$owner" | "$kit" people add owner "$app" --postgres blog >/dev/null
"$kit" people own owner blog=main "$app" --postgres blog >/dev/null

start() {
    # A named pipe gives the address without a wait.
    rm -f "$run/address"
    mkfifo "$run/address"
    "$kit" serve "$app" --postgres blog --port 0 > "$run/address" 2>>"$run/error" &
    pid=$!
    read -r url < "$run/address"
    url=${url%/}
}
stop() { kill "$pid"; wait "$pid" 2>/dev/null || true; pid=''; }
ask() { curl -q --noproxy '*' -sfS --max-time 12 "$@"; }
median() { sort -n | awk '{a[NR]=$1} END {printf "%.1f", 1000 * a[int((NR + 1) / 2)]}'; }
timed() { local name=$1 i; shift; for i in $(seq 1 "$times"); do ask -o "$run/made" -w '%{time_total}\n' "$@"; done | median | xargs printf '%-52s %8s ms\n' "$name"; }

load() { uptime | sed "s/.*averages*: /load $1 /"; }
load "at the start"

start
ask --config "$run/owner" -X PUT "$url/blogs/main" --data '{"id":"start","version":0,"value":{"name":"Notes"}}' >/dev/null
# Every post is a request of its own, eight at a time.
for part in 0 1 2 3 4 5 6 7; do
    awk -v part="$part" -v posts="$posts" -v url="$url" '
        NR == FNR { head = head $0 "\n"; next }
        END {
            for (i = part; i < posts; i += 8) {
                if (i > part) print "next"
                printf "%surl = \"%s/posts\"\noutput = \"/dev/null\"\n", head, url
                printf "data = \"{\\\"id\\\":\\\"p%d\\\",\\\"value\\\":{\\\"blog\\\":\\\"main\\\",\\\"slug\\\":\\\"p%d\\\",\\\"title\\\":\\\"Post %d\\\",\\\"body\\\":\\\"Some words of a post.\\\",\\\"status\\\":\\\"Published\\\"}}\"\n", i, i, i
            }
        }' "$run/owner" /dev/null > "$run/part$part"
done
begin=$(now)
for part in 0 1 2 3 4 5 6 7; do curl -q --noproxy '*' -sfS --config "$run/part$part" & done
wait $(jobs -p | grep -v "^$pid$")
[ "$(sql -c 'SELECT count(*) FROM aiv_tx_blog.ledger')" = "$((posts + 1))" ]
printf '%-52s %8.1f s\n' "$posts posts, eight at a time" "$(echo "$(now) - $begin" | bc)"
sql -c 'VACUUM ANALYZE'
end=$(sql -c "SELECT count(*) FROM aiv_tx_blog.records WHERE shown")
[ "$end" = "$((posts + 1))" ]

list="$url/posts?within=main&public=true"
timed "20 posts for a visitor, the first page" "$list"
timed "100 posts for a visitor, the first page" "$list&limit=100"
timed "100 posts for the owner, the first page" --config "$run/owner" "$url/posts?within=main&limit=100"
# A page from the middle of the list.
after=$(ask "$list&limit=100" | jq -r .next)
for ((i = 2; i <= posts / 200; i++)); do after=$(ask "$list&limit=100&after=$after" | jq -r .next); done
timed "100 posts for a visitor, a later page" "$list&limit=100&after=$after"
timed "the page of one post, for a visitor" "$url/post/p1/"

# Now every post becomes a draft for the forms, or not. One visitor keeps asking.
one=$(ask "$list&limit=1" | jq -r '.items[0].key')
"$kit" form access/post public.when=status.Draft --project "$app" >/dev/null
if "$kit" grants "$app" --postgres blog >"$run/foreseen" 2>&1; then cat "$run/foreseen"; fi
( while [ ! -e "$run/done" ]; do curl -q --noproxy '*' -s --max-time 12 -o /dev/null -w '%{http_code} %{time_total}\n' "$url/posts/$one" || true; sleep 0.1; done ) > "$run/answers" &
asking=$!
sleep 1
begin=$(now)
"$kit" grants "$app" --postgres blog --expect 1 >/dev/null
printf '%-52s %8.1f s\n' "aivk grants after another public.when" "$(echo "$(now) - $begin" | bc)"
sleep 1
touch "$run/done"
wait "$asking"
awk '{n[$1]++; if ($2 > most[$1]) most[$1] = $2} END {for (code in n) printf "%-52s %8d times, the longest %.1f s\n", "meanwhile a visitor got the status " code, n[code], most[code]}' "$run/answers"
"$kit" form access/post title=public --project "$app" >/dev/null
begin=$(now)
"$kit" grants "$app" --postgres blog --expect 2 >/dev/null
printf '%-52s %8.1f s\n' "aivk grants that reads no record" "$(echo "$(now) - $begin" | bc)"
stop
load "at the end"
