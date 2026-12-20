export PATH := justfile_directory() / '.tools/bin' + ':' + env_var('PATH')
export CARGO := env_var_or_default('CARGO', 'cargo')

# Build the release compiler and install it in bin/.
build:
    {{ CARGO }} build --release --locked -p aivlang -p aiv-transition
    mkdir -p bin
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/aivk
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivc" bin/aivc

# Build a console and worker Kit without the service dependencies.
console-kit:
    {{ CARGO }} build --release --locked -p aivlang --bin aivk --no-default-features
    mkdir -p bin/console
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/console/aivk

# Cross-compile standalone programs without the database client or server templates.
native-kit:
    {{ CARGO }} build --release --locked -p aivlang --bin aivk --no-default-features --features native
    mkdir -p bin/native
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/native/aivk

# Cross-build and execute the isolated Linux ARM64 fixtures.
arm64-check: console-kit native-kit
    sh tests/native-kit.sh
    {{ CARGO }} test --locked -p aiv-native
    {{ CARGO }} test --locked -p aivlang --no-default-features --features native --test arm64 --test kit_sources --test prepare
    {{ CARGO }} test --locked -p aivlang --no-default-features --test prepare --test kit_sources
    bash bench/arm64/check.sh
    bash bench/qwen/numeric.sh

# Compare portable Aiv strings on OTP and Linux ARM64. NFC stays opt-in.
arm64-strings: native-kit
    bash bench/arm64/strings.sh
    bash bench/arm64/bytes/check.sh
    bash bench/arm64/pattern/check.sh
    {{ CARGO }} test --locked -p aivlang --no-default-features --features native --test arm64_recovery
    bash bench/arm64/pattern/recovery/check.sh
    bash bench/arm64/unicode/trim/check.sh
    bash bench/arm64/unicode/fold/check.sh

# Fetch the pinned checkpoint once, then run the native engine without a network.
qwen-check: native-kit
    bash bench/qwen/check.sh

# Unicode NFC conformance on the native tokenizer, without model weights.
qwen-nfc-check: native-kit
    bash bench/qwen/nfc/check.sh

# Full local 60-case differential test using a separate Rust/Candle workspace.
qwen-parity: native-kit
    bash bench/qwen/parity/check.sh

# Run the same untraced ARM64 workload on a saved ELF and the current build.
qwen-bench baseline: native-kit
    bash bench/qwen/performance.sh "{{baseline}}"

# Select a Kit for a checked project and prepare it outside the source tree.
kit-for project destination: console-kit
    sh packaging/kit.sh {{quote(project)}} {{quote(destination)}}

# Check distribution boundaries without sockets or downloads.
workspace-check: build console-kit
    sh tests/workspace.sh

# Run console tests without replacing the server binary in target/debug.
console-test:
    CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/console" {{ CARGO }} test -p aivlang --locked --offline --no-default-features

# Install a service-capable Kit without the separate transition CLI.
kit:
    {{ CARGO }} build --release --locked -p aivlang --bin aivk
    mkdir -p bin
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/aivk

# Install the pinned BEAM driver for typed PostgreSQL services.
driver:
    sh packages/postgres/install-driver.sh

# Install the optional, pinned Gleam and Elixir adapter libraries next to aivk.
beam-libs:
    sh packages/adapters/install.sh
    sh packages/adapters/install.sh --check

# Check exact Hex releases, then run offline boundary and packaged-program tests.
external-check: beam-libs
    {{ CARGO }} test -p aivlang --locked --bin aivk hex_policy::tests::live_hex_metadata -- --ignored --exact
    env -u ERL_LIBS -u ERL_FLAGS escript bench/beam/boundary.escript bin/aiv-beam
    {{ CARGO }} test -p aivlang --locked --test external -- --include-ignored

# Set AIV_TEST_DATABASE_URL or let Docker allocate a disposable database.
test: driver docs-check
    sh packages/postgres/test.sh

# Run the task service on a disposable PostgreSQL 19 cluster until interrupted.
tasks: build driver
    sh packages/postgres/tasks.sh

# Verify three bundled listeners through a proxy and a database address change.
remote-check: build driver
    sh packages/postgres/remote.sh

# Exercise the same temporary service and remove the test cluster.
tasks-check: build driver
    sh packages/postgres/tasks.sh --check

# Test a generated application outside the checkout with a disposable database.
dev-check: driver
    {{ CARGO }} test --locked -p aivlang --test dev_web -- --ignored --nocapture

# Test moving one service to an empty directory with no external library path.
bundle-check: driver
    {{ CARGO }} test --locked -p aivlang --test bundle -- --include-ignored

# Pipe the locally built service into a clean Linux OTP container.
portable-check: build driver
    sh packaging/linux/portable.sh

# Check shared values and the restrictions on untrusted imports.
beam-check: build
    sh bench/beam/run.sh

# Test an independent Aiv service through the same HTTP and database setup.
parcels-check: build driver
    sh bench/web/replay.sh

# Test a fresh author's inventory vote, projection and price confidentiality.
stock-check: build driver
    sh bench/web/stock.sh
    sh bench/web/stock.sh --first-pass

# Evaluate the public guarded profile or a revealed JSONL file on a fresh PostgreSQL 19 cluster.
observe cases="bench/observer/public.jsonl" program_sha="" case_sha="": driver
    env -u AIV_TEST_DATABASE_URL -u AIV_DATABASE_URL -u AIV_ADMIN_DATABASE_URL sh packages/postgres/test.sh --observe {{quote(cases)}} {{quote(program_sha)}} {{quote(case_sha)}}

core-test:
    INSTA_UPDATE=no {{ CARGO }} test --workspace --locked --exclude aivlang

# Substitute a stock Gleam predicate while preserving the other package entries.
vote-host: build
    cd bench/vote_host && sh run.sh

aiv-check:
    {{ CARGO }} test --locked --test discovery_policy --test discovery_types --test typed_records --test text_bytes --test guard_behavior --test teaching --test repair_catalog --test sigils --test error_forms --test error_values --test entity_contract --test privacy --test visibility_tokens --test advice --test review_delta --test impact --test protocol

# Verify string decisions and require six deliberately wrong programs to be detected.
guard-check:
    {{ CARGO }} test --locked --offline --test guard_behavior -- --nocapture

# Local behavior checks for public fixtures. Requires cached crates and OTP.
acceptance:
    {{ CARGO }} test --locked --offline --test record_authority --test records_compiler --test related --test documents --test document_api --test collaboration --test collection_roles --test access_roles
    {{ CARGO }} test --locked --offline --test starter --test web --test web_service --test projections --test projection_grants --test task_update --test typed_records --test pipes --test canonical --test chains --test chain_failures
    {{ CARGO }} test --locked --offline --bin aivk web::
    {{ CARGO }} test --locked --offline --bin aivk advice::comparison
    {{ CARGO }} test --locked --offline --bin aivk decision::
    {{ CARGO }} test --locked --offline --test decision --test decision_scale --test review_cover --test seal_lookup -- --nocapture
    {{ CARGO }} test --locked --offline --test kit_revision --test kit_sources --test review_delta --test role_filter --test derived_text --test vote_delta --test priority --test access_offline --test assurance --test witness --test witness_cost --test witness_synthesis -- --nocapture

# Run the compiler and local-only Kit suites with cached crates and no database or sockets.
offline:
    #!/bin/sh
    set -eu
    export INSTA_UPDATE=no
    {{ CARGO }} test --workspace --locked --offline --exclude aivlang
    set -- --lib --bins
    for file in tools/cli/tests/*.rs; do
        name=$(basename "$file" .rs)
        case "$name" in
            infra_*|access_postgres|grant_upgrade|dispatch|entity_storage|native_host|privacy_postgres|history_import|shards|shard_load|shard_moves|rebalance|move_rooms|transfer) continue ;;
        esac
        set -- "$@" --test "$name"
    done
    {{ CARGO }} test -p aivlang --locked --offline "$@"

# Replay the gallery decision trial, including the first failed answer.
decision-check: build
    sh bench/decisions/replay.sh

# Replay one unguided answer and two independently guided answers.
chain-check: build
    sh bench/pipes/replay.sh

# Repeat both cold authoring tasks with their published answers.
cold-check: build
    sh bench/cold/replay.sh

# Replay immutable answers. Requires stock Gleam, Go and OTP.
bench-check:
    cd bench/discovery && shasum -a 256 -c frozen.sha256 controls.sha256 matched.sha256 oracle.sha256
    cd bench/absence && shasum -a 256 -c frozen.sha256 oracle.sha256
    cd bench/errors && shasum -a 256 -c frozen.sha256 positional.sha256
    {{ CARGO }} test --locked --test discovery_trials -- --ignored --nocapture
    {{ CARGO }} test --locked --test sigils --test error_forms --test error_values -- --nocapture

# Verify online record evolution and measure single-edit work at two sizes.
records-bench: driver
    sh packages/postgres/test.sh --records

# Compare weighted creates in one project and eight projects on a single primary.
records-contention: driver
    sh packages/postgres/test.sh --contention

# Measure authorized reads and disable the directory while two hosts are active.
postgres-grants-bench: driver
    sh packages/postgres/test.sh --grant-load

# Exercise authorization, routing, placement and recovery on fresh primaries.
shards-check: driver
    sh packages/postgres/shards.sh check

# Test interrupted handoffs and automatic ownership changes.
moves-check: driver
    sh packages/postgres/shards.sh moves

# Substitute a synchronized physical standby for an owner and check refusal.
standby-check: build driver
    sh packages/postgres/standby.sh

# Alternate one and two PostgreSQL primaries on the same machine.
shards-bench: driver
    sh packages/postgres/shards.sh load

# Measure online handoffs, a hard PostgreSQL stop and recovery in isolated containers.
moves-bench primary="west": driver
    sh packages/postgres/moves.sh {{quote(primary)}}

# Time large document writes and authenticated pages on a disposable service.
pages-bench: build driver
    sh bench/postgres/pages.sh

# Interrupt a split, retry and verify the exact rollback on a fresh primary.
cutover-bench: driver
    sh packages/postgres/test.sh --cutover

# Stress competing workers and kill leased dispatchers on disposable PostgreSQL.
dispatch-load: driver
    sh packages/postgres/test.sh --dispatch-load

# Time an isolated PostgreSQL service using AIV_TEST_DATABASE_URL.
postgres-bench: driver
    . packages/postgres/env && {{ CARGO }} test --locked --test native_host postgres_http_measurement -- --ignored --nocapture

# Measure verified owner replies and denied cross-owner requests on one pipe.
postgres-privacy-bench: driver
    . packages/postgres/env && {{ CARGO }} test --locked --test privacy_postgres postgres_privacy_measurement -- --ignored --nocapture

# Restore a logical backup into a second database on a fresh PostgreSQL 19 cluster.
postgres-restore: build driver
    . packages/postgres/env && bash bench/postgres/restore.sh

# Compare one in-memory encode/decode cycle on identical frame bytes.
postgres-frame-bench:
    escript bench/postgres/frame.escript

# Compare native OTP preparation costs and check existing frame compatibility.
postgres-prepared-bench:
    escript bench/postgres/prepared.escript

# Charge index preparation to each encrypted request, excluding SQL and transport.
postgres-lookup-bench:
    sh bench/postgres/lookups.sh

# Measure key migration and deep verification with the full CLI.
postgres-migration-bench: driver
    . packages/postgres/env && {{ CARGO }} test --locked --test native_host postgres_migration_measurement -- --ignored --nocapture

demo: build
    ./bin/aivk run examples/intent

# Print the current agent briefing without compiling or opening the book.
brief:
    @node docs/research/portal/pack.mjs --brief

# List the live reading paths and IDs.
chapters:
    @node docs/research/portal/pack.mjs --list

# Read one chapter or a single section, such as chapter roadmap 0.2.
chapter id section="":
    @node docs/research/portal/pack.mjs --read {{quote(id)}} {{quote(section)}}

# Generate the standalone product book and its digest.
docs:
    node docs/research/portal/pack.mjs

# Check the chapter registry, changelog, internal links and saved digest.
docs-check:
    node docs/research/portal/pack.mjs --check
