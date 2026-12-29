export PATH := justfile_directory() / '.tools/bin' + ':' + env_var('PATH')
export CARGO := env_var_or_default('CARGO', 'cargo')

# Build the server Kit and the transition compiler.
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

# Build the JavaScript compiler independently of server packages.
javascript-kit:
    {{ CARGO }} build --release --locked -p aivlang --bin aivk --no-default-features --features javascript
    mkdir -p bin/javascript
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/javascript/aivk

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

# Run a rule's cases on OTP and Linux ARM64 and report each different answer.
targets project cases: native-kit
    bin/native/aivk check-targets {{ project }} --cases {{ cases }}

# Measure one matches() call through the server Kit: time, load or cost.
match-check part="time":
    bash bench/match/check.sh {{quote(part)}}

# Run the unit tests of the native Kit and replay the target comparison. Needs OTP, jq and
# the cached Linux ARM64 image.
targets-check: native-kit
    {{ CARGO }} test --locked --offline -p aivlang --no-default-features --features native --bin aivk
    {{ CARGO }} test --locked --offline -p aivlang --no-default-features --features native --test arm64 --test check_targets --test kit_sources --test prepare
    bash bench/arm64/targets/check.sh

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
kit-for project destination target="": console-kit
    sh packaging/kit.sh {{quote(project)}} {{quote(destination)}} {{quote(target)}}

# Compare the tree that `aivk judge` works out with the one of Chromium, and walk through the examples. AIV_CHROMIUM names another browser.
judge-check:
    {{ CARGO }} test --release --locked --offline -p aivlang --bin aivk judge:: -- --ignored --nocapture
    {{ CARGO }} run --release --locked --offline --quiet -p aivlang --bin aivk -- walk examples/pages
    {{ CARGO }} run --release --locked --offline --quiet -p aivlang --bin aivk -- walk examples/desk
    {{ CARGO }} run --release --locked --offline --quiet -p aivlang --bin aivk -- walk examples/shop
    {{ CARGO }} run --release --locked --offline --quiet -p aivlang --bin aivk -- walk examples/blog
    {{ CARGO }} run --release --locked --offline --quiet -p aivlang --bin aivk -- walk examples/wiki

# Check distribution boundaries without sockets or downloads.
workspace-check: build console-kit
    sh tests/workspace.sh

# Compare designs and drive the script that updates an open page in Chromium. Opens loopback sockets.
page-check: compare-check
    {{ CARGO }} test --release --locked --offline -p aivlang --test page_script -- --ignored --skip measure

# Compare designs with pages in Chromium and check isolation. Opens loopback sockets.
compare-check:
    {{ CARGO }} test --release --locked --offline -p aivlang --bin aivk judge::compare:: -- --include-ignored
    {{ CARGO }} test --release --locked --offline -p aivlang --test compare -- --include-ignored --test-threads=2

# Time the same change of a page by plain navigation and by that script. Needs a quiet machine.
page-bench:
    {{ CARGO }} test --release --locked --offline -p aivlang --test page_script -- --ignored --nocapture --test-threads=1 measure

# Exercise explicit client selection without browser tools or downloads.
javascript-check: console-kit
    CARGO_NET_OFFLINE=true sh tests/javascript-kit.sh

# Run console tests without replacing the server binary in target/debug.
console-test:
    CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/console" {{ CARGO }} test -p aivlang --locked --offline --no-default-features

# Install a service-capable Kit without the separate transition CLI.
kit:
    {{ CARGO }} build --release --locked -p aivlang --bin aivk
    mkdir -p bin
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/aivk

# Optional operator process, kept outside all application Kits.
issuer:
    {{ CARGO }} build --release --locked -p aiv-postgres --bin aiv-issuer
    mkdir -p bin/operator
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aiv-issuer" bin/operator/aiv-issuer

# Install the optional, pinned Gleam and Elixir adapter libraries next to aivk.
beam-libs:
    sh packages/adapters/install.sh
    sh packages/adapters/install.sh --check

# Exercise the restricted HTTPS client against a local TLS provider. Opens loopback sockets.
outbound-check:
    {{ CARGO }} test -p aivlang --locked --offline --test outbound_tls

# Check exact Hex releases, then run offline boundary and packaged-program tests.
external-check: beam-libs
    {{ CARGO }} test -p aivlang --locked --bin aivk hex_policy::tests::live_hex_metadata -- --ignored --exact
    env -u ERL_LIBS -u ERL_FLAGS escript bench/beam/boundary.escript bin/aiv-beam
    {{ CARGO }} test -p aivlang --locked --test external -- --include-ignored

# Set AIV_TEST_DATABASE_URL or let Docker allocate a disposable database. The tests with two
# databases come last, and they always take Docker.
test: docs-check
    sh packages/postgres/test.sh

# Before each release, run the target and browser checks that the workspace suite skips.
# Keep these sequential. The native and server Kits share Cargo's output paths.
release-check: docs-check targets-check page-check test

# Check the three publication commitments with live HTTP and isolated PostgreSQL.
publication-check:
    sh packages/postgres/test.sh --publication

# Isolate the contention measurement from the deterministic cutoff tests.
issuer-load:
    sh packages/postgres/test.sh --issuer-load

# Check the embedded PostgreSQL client against a disposable PostgreSQL 19 primary.
embedded-check:
    {{ CARGO }} test -p aivlang --locked --test embedded_postgres -- --ignored

# Run the task service on a disposable PostgreSQL 19 cluster until interrupted.
tasks: build
    sh packages/postgres/tasks.sh

# Verify three bundled listeners through a proxy and a database address change.
remote-check: build
    sh packages/postgres/remote.sh

# Exercise the same temporary service and remove the test cluster.
tasks-check: build
    sh packages/postgres/tasks.sh --check

# Test a generated application outside the checkout with a disposable database.
dev-check:
    {{ CARGO }} test --locked -p aivlang --test dev_web -- --ignored --nocapture

# Test moving one service to an empty directory with no external library path.
bundle-check:
    {{ CARGO }} test --locked -p aivlang --test bundle -- --include-ignored

# Pipe the locally built service into a clean Linux OTP container.
portable-check: build
    sh packaging/linux/portable.sh

# Check shared values and the restrictions on untrusted imports.
beam-check: build
    sh bench/beam/run.sh

# Evaluate the public guarded profile or a revealed JSONL file on a fresh PostgreSQL 19 cluster.
observe cases="bench/observer/public.jsonl" program_sha="" case_sha="":
    env -u AIV_TEST_DATABASE_URL -u AIV_DATABASE_URL -u AIV_ADMIN_DATABASE_URL sh packages/postgres/test.sh --observe {{quote(cases)}} {{quote(program_sha)}} {{quote(case_sha)}}

core-test:
    INSTA_UPDATE=no {{ CARGO }} test --workspace --locked --exclude aivlang

# The local and pull request checks for one round. The full release suite remains separate.
round-check:
    sh tools/round-check.sh

# Test the staged work and commit it with a message from a file outside the repository.
round-commit message_file:
    sh tools/round-check.sh --commit {{quote(message_file)}}

# Count merged PRs on the integration branch since its most recent release tag.
rounds ref="origin/main":
    sh tools/rounds.sh {{quote(ref)}}

# Substitute a stock Gleam predicate while preserving the other package entries.
vote-host: build
    cd bench/vote_host && sh run.sh

aiv-check:
    {{ CARGO }} test --locked --test discovery_policy --test discovery_types --test typed_records --test text_bytes --test guard_behavior --test teaching --test repair --test repair_catalog --test rules --test syntax --test types --test refusals --test meaning --test error_values --test entity_contract --test privacy --test visibility_tokens --test advice --test review_delta --test impact --test protocol

# Verify string decisions and require six deliberately wrong programs to be detected.
guard-check:
    {{ CARGO }} test --locked --offline --test guard_behavior -- --nocapture

# Require independent cases to catch a removed or inverted actor check.
rule-check:
    {{ CARGO }} test --locked --offline -p aivlang --test check_rule

# Local behavior checks for public fixtures. Requires cached crates and OTP.
acceptance:
    {{ CARGO }} test --locked --offline --test record_authority --test records_compiler --test related --test documents --test document_api --test collaboration --test collection_roles --test access_roles
    {{ CARGO }} test --locked --offline --test starter --test web --test web_service --test projections --test projection_grants --test task_update --test typed_records --test pipes --test rules --test chains --test chain_failures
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
    # These tests of the PostgreSQL package open loopback sockets. `just test` runs them.
    {{ CARGO }} test --workspace --locked --offline --exclude aivlang -- --skip http::tests
    set -- --lib --bins
    for file in tools/cli/tests/*.rs; do
        name=$(basename "$file" .rs)
        case "$name" in
            infra_*|outbound_tls|delivery_postgres|access_postgres|embedded_postgres|dispatch|entity_storage|native_host|people_postgres|privacy_postgres|history_import|shards|shard_load|shard_moves|rebalance|move_rooms|transfer|page_script|serve_site) continue ;;
        esac
        set -- "$@" --test "$name"
    done
    {{ CARGO }} test -p aivlang --locked --offline "$@"
    {{ CARGO }} test -p aivlang --locked --offline --no-default-features --features javascript --test javascript --test kit_sources --test prepare

# Ask a site for its pages and files over loopback, with and without a certificate. Needs OTP,
# curl and openssl, and no database.
site-check:
    {{ CARGO }} test --locked --offline -p aivlang --test serve_site

# Replay every recorded escape on the server and the native Kit. It prints the last line of each,
# with the count of open cases, and passes. Needs OTP and the cached Linux ARM64 image.
escapes: build native-kit
    #!/bin/sh
    set -eu
    for kit in bin/aivk bin/native/aivk; do
        status=0
        report=$(AIVK="$kit" sh bench/escapes/replay.sh) || status=$?
        # 1 says that a case is open. Anything above it says that the replay did not run.
        if [ "$status" -gt 1 ]; then exit "$status"; fi
        echo "$kit · $(printf '%s\n' "$report" | tail -n 1)"
    done

# Compare two decisions with independent references over 36,049 inputs.
cold-check: build
    sh bench/cold/replay.sh

# Verify online record evolution and measure single-edit work at two sizes.
records-bench:
    sh packages/postgres/test.sh --records

# Compare weighted creates in one project and eight projects on a single primary.
records-contention:
    sh packages/postgres/test.sh --contention

# Measure authorized reads and disable the directory while two hosts are active.
postgres-grants-bench:
    sh packages/postgres/test.sh --grant-load

# Exercise authorization, routing, placement and recovery on fresh primaries.
shards-check:
    sh packages/postgres/shards.sh check

# Test interrupted handoffs and automatic ownership changes.
moves-check:
    sh packages/postgres/shards.sh moves

# Substitute a synchronized physical standby for an owner and check refusal.
standby-check: build
    sh packages/postgres/standby.sh

# Ask services whose databases differ in one datum the same questions, and compare every answer. AIV_TEST_PLAN and AIV_TEST_PROGRAMS add programs.
two-check:
    sh packages/postgres/two.sh

# Time some of these requests in both services. Needs a quiet machine.
two-bench:
    sh packages/postgres/two.sh times

# Alternate one and two PostgreSQL primaries on the same machine.
shards-bench:
    sh packages/postgres/shards.sh load

# Measure online handoffs, a hard PostgreSQL stop and recovery in isolated containers.
moves-bench primary="west":
    sh packages/postgres/moves.sh {{quote(primary)}}

# Time large document writes and authenticated pages on a disposable service.
pages-bench: build
    sh bench/postgres/pages.sh

# Interrupt a split, retry and verify the exact rollback on a fresh primary.
cutover-bench:
    sh packages/postgres/test.sh --cutover

# Lose replies and kill dispatchers between a TLS provider and disposable PostgreSQL.
delivery-check:
    sh packages/postgres/test.sh --deliveries

# Stress competing workers and kill leased dispatchers on disposable PostgreSQL.
dispatch-load:
    sh packages/postgres/test.sh --dispatch-load

# Time an isolated PostgreSQL service using AIV_TEST_DATABASE_URL.
postgres-bench:
    {{ CARGO }} test --locked --test native_host postgres_http_measurement -- --ignored --nocapture

# Measure verified owner replies and denied cross-owner requests on one pipe.
postgres-privacy-bench:
    {{ CARGO }} test --locked --test privacy_postgres postgres_privacy_measurement -- --ignored --nocapture

# Restore a logical backup into a second database on a fresh PostgreSQL 19 cluster.
postgres-restore: build
    bash bench/postgres/restore.sh

# Seal and open one version of a record in memory, at three sizes. Needs only OTP.
postgres-frame-bench:
    escript bench/postgres/frame.escript

# Measure both changes of the key and deep verification with the full CLI.
postgres-migration-bench:
    {{ CARGO }} test --locked --test native_host postgres_migration_measurement -- --ignored --nocapture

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

# Replay the tour with the installed Kit and local OTP. No sockets or database.
tour-check:
    node docs/research/tour/verify.mjs

# Replay the separate integer transition with aivc and a local C++ toolchain.
tour-native-check:
    node docs/research/tour/native.mjs

# Requires two already prepared console adapters. No installation or database.
tour-adapters-check:
    node docs/research/tour/adapters.mjs

# Generate the standalone product book, language tour and digests.
docs:
    node docs/research/portal/pack.mjs

# Check the chapter registry, changelog, internal links and saved digest.
docs-check:
    node docs/research/portal/pack.mjs --check

# Run the new or changed examples of the new documentation and write its pages to pages/build/aivlang/docs.
guide:
    node docs/guide/build.mjs

# Run the examples of the new documentation that need a service or another Kit. It needs Docker, Node.js, Chromium, javascript-kit, native-kit and beam-libs.
guide-live:
    node docs/guide/build.mjs --live

# Run every other example of the new documentation without writing its pages.
guide-check:
    node docs/guide/build.mjs --check

# Search the proposed push and, when supplied, a file with the PR or release text.
push-check upstream text_file="":
    sh tools/pre-push.sh --against {{quote(upstream)}}
    @if [ -n {{quote(text_file)}} ]; then bin/aivk check-private -- {{quote(text_file)}}; fi

# Run the same search before every push from this repository and its worktrees. Repeat after an update.
push-hook:
    hook="$(git rev-parse --git-path hooks)/pre-push"; \
    if [ -e "$hook" ] && ! grep -q 'aivk check-private' "$hook"; then echo 'Another pre-push hook is installed. Nothing was changed.' >&2; exit 1; fi; \
    mkdir -p "$(dirname "$hook")" && install -m 755 tools/pre-push.sh "$hook"
