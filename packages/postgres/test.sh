#!/bin/sh
# Use a caller-designated test database or a disposable loopback-only cluster.
set -eu
mode=workspace
if [ "$#" -ne 0 ]; then
    if [ "$#" -eq 1 ] && [ "$1" = "--grant-load" ]; then
        mode=load
    elif [ "$#" -eq 1 ] && [ "$1" = "--dispatch-load" ]; then
        mode=dispatch
    elif [ "$#" -eq 1 ] && [ "$1" = "--deliveries" ]; then
        mode=deliveries
    elif [ "$#" -eq 1 ] && [ "$1" = "--contention" ]; then
        mode=contention
    elif [ "$#" -eq 1 ] && [ "$1" = "--records" ]; then
        mode=records
    elif [ "$#" -eq 1 ] && [ "$1" = "--cutover" ]; then
        mode=cutover
    elif [ "$#" -eq 1 ] && [ "$1" = "--issuer-load" ]; then
        mode=issuer_load
    elif [ "$#" -eq 1 ] && [ "$1" = "--editor" ]; then
        mode=editor
        suite=web::transport::ssr::
        threads=1
    elif [ "$#" -eq 1 ] && [ "$1" = "--rows" ]; then
        mode=editor
        suite=web::transport::ssr::rows::
        threads=3
    elif [ "$#" -eq 1 ] && [ "$1" = "--publication" ]; then
        mode=publication
    elif [ "$#" -eq 4 ] && [ "$1" = "--observe" ]; then
        mode=observe
    else
        echo 'Expected --grant-load, --dispatch-load, --deliveries, --cutover, --records, --contention, --publication, --editor, --rows, --issuer-load or --observe FILE PROGRAM_SHA256 CASES_SHA256.' >&2
        exit 64
    fi
    unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL
fi
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
if [ "$mode" = editor ]; then unset ERL_FLAGS; fi
if [ -z "${AIV_TEST_DATABASE_URL:-}" ]; then
    export POSTGRES_PASSWORD="$(openssl rand -hex 24)"
    test -n "$POSTGRES_PASSWORD"
    # Only the isolated contention benchmark needs server-side statement counters.
    preload=''
    if [ "$mode" = contention ]; then preload=pg_stat_statements; fi
    container=$(docker run --rm -d -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv \
        -e POSTGRES_DB=aiv_test_kit -p 127.0.0.1::5432 postgres:19-alpine \
        -c "shared_preload_libraries=$preload")
    trap 'docker stop "$container" >/dev/null' EXIT
    port=$(docker port "$container" 5432/tcp | cut -d: -f2)
    export AIV_TEST_DATABASE_URL="postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$port/aiv_test_kit"
    unset POSTGRES_PASSWORD
    i=0
    until docker exec "$container" pg_isready -q -h 127.0.0.1 -U aiv -d aiv_test_kit; do
        i=$((i + 1))
        if [ "$i" -gt 30 ]; then echo 'PostgreSQL startup timed out.' >&2; exit 1; fi
        sleep 1
    done
fi
export AIV_DATABASE_URL="$AIV_TEST_DATABASE_URL"
export INSTA_UPDATE=no
if [ "$mode" = editor ]; then
    tests=$("${CARGO:-cargo}" test -p aivlang --locked --test access_postgres -- --list --ignored "$suite")
    echo "$tests" | grep -q "^$suite.*: test\$" || exit 1
    "${CARGO:-cargo}" test -p aivlang --locked --test access_postgres -- --ignored --test-threads="$threads" "$suite"
    exit
fi
if [ "$mode" = contention ]; then
    docker exec "$container" psql -X -v ON_ERROR_STOP=1 -U aiv -d aiv_test_kit \
        -c 'CREATE SCHEMA measurement;
            CREATE EXTENSION pg_stat_statements WITH SCHEMA measurement;
            REVOKE ALL ON ALL TABLES IN SCHEMA measurement FROM PUBLIC;
            REVOKE ALL ON ALL FUNCTIONS IN SCHEMA measurement FROM PUBLIC;' >/dev/null
    "${CARGO:-cargo}" test -p aivlang --locked --test access_postgres -- --ignored --exact web::records::contention::weighted_creates_one_project_vs_many --nocapture
    exit
fi
if [ "$mode" = records ]; then
    "${CARGO:-cargo}" test -p aivlang --locked --test access_postgres -- --ignored --exact web::records::scale::ten_thousand_records_retain_values_and_receipts_after_additive_change --nocapture
    exit
fi
if [ "$mode" = cutover ]; then
    "${CARGO:-cargo}" test -p aivlang --locked --test access_postgres -- --ignored --exact web::related::repartition::timed_cutover --nocapture
    exit
fi
if [ "$mode" = deliveries ]; then
    "${CARGO:-cargo}" test -p aivlang --locked --test delivery_postgres
    exit
fi
if [ "$mode" = dispatch ]; then
    "${CARGO:-cargo}" test --workspace --locked --test dispatch -- --ignored --exact dispatch_sustained_recovery --nocapture
    exit
fi
if [ "$mode" = load ]; then
    "${CARGO:-cargo}" test --workspace --locked --test access_postgres -- --ignored --exact grant_load::postgres_grant_measurement --nocapture
    exit
fi
if [ "$mode" = publication ] || [ "$mode" = issuer_load ]; then
    "${CARGO:-cargo}" build --locked -p aiv-postgres --bin aiv-issuer
    export AIV_TEST_ISSUER="${CARGO_TARGET_DIR:-target}/debug/aiv-issuer"
    case "$AIV_TEST_ISSUER" in
        /*) ;;
        *) AIV_TEST_ISSUER="$PWD/$AIV_TEST_ISSUER" ;;
    esac
    test -x "$AIV_TEST_ISSUER"
    if [ "$mode" = issuer_load ]; then
        suites=access_postgres:issuer::load
        set -- --ignored
    else
        suites="access_postgres:issuer access_postgres:publication dispatch:followers dispatch:followers_recovery"
        set -- --include-ignored --skip issuer::load::
    fi
    for suite in $suites; do
        binary=${suite%%:*}
        prefix=${suite#*:}::
        tests=$("${CARGO:-cargo}" test -p aivlang --locked --test "$binary" -- --list "$@" "$prefix")
        echo "$tests" | grep -q "^${prefix}.*: test$" || { echo "No tests for $suite" >&2; exit 1; }
        "${CARGO:-cargo}" test -p aivlang --locked --test "$binary" -- "$@" --test-threads=1 --nocapture "$prefix"
    done
    exit
fi
if [ "$mode" = observe ]; then
    export AIV_OBSERVER_CASES="$2"
    export AIV_OBSERVER_PROGRAM_SHA="$3"
    export AIV_OBSERVER_CASE_SHA="$4"
    "${CARGO:-cargo}" test --workspace --locked --test access_postgres -- --ignored --exact observer::run_cases --nocapture
    exit
fi
"${CARGO:-cargo}" test --workspace --locked --no-fail-fast
