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

# Build the JavaScript compiler independently of server packages and UI tooling.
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

# Replay the target comparison. Needs OTP, jq and the cached Linux ARM64 image.
targets-check: native-kit
    {{ CARGO }} test --locked --offline -p aivlang --no-default-features --features native --bin aivk check_rule::targets
    {{ CARGO }} test --locked --offline -p aivlang --no-default-features --features native --test check_targets --test kit_sources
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

# Check distribution boundaries without sockets or downloads.
workspace-check: build console-kit
    sh tests/workspace.sh

# Exercise two isolated browser contexts against the real Aiv HTTPS server.
live-check: build
    env -u AIV_LIVE_LAUNCHER {{ CARGO }} test -p aivlang --locked --test live_browser -- --ignored --nocapture

# Use the same browser scenario with an explicitly selected local implementation.
live-compare launcher:
    AIV_LIVE_LAUNCHER={{quote(launcher)}} {{ CARGO }} test -p aivlang --locked --test live_browser -- --ignored --nocapture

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

# Set AIV_TEST_DATABASE_URL or let Docker allocate a disposable database.
test: docs-check
    sh packages/postgres/test.sh

# Check the three publication commitments with live HTTP and isolated PostgreSQL.
publication-check:
    sh packages/postgres/test.sh --publication

# Isolate the contention measurement from the deterministic cutoff tests.
issuer-load:
    sh packages/postgres/test.sh --issuer-load

# Compare author decisions with the oracle and check read and SQL permissions.
revision-check:
    cd bench/revision && shasum -a 256 -c frozen.sha256 answers.sha256
    {{ CARGO }} test -p aivlang --locked --offline --test autonomous_revision --test revision_scope -- --nocapture

# Aiv UI, HTTPS and the embedded PostgreSQL client. No optional driver.
editor project='examples/editor': build
    sh packages/postgres/editor.sh {{quote(project)}}

# Exercise rendered forms over TLS on a fresh PostgreSQL 19 primary.
editor-check:
    sh packages/postgres/test.sh --editor
    {{ CARGO }} test -p aivlang --locked --test embedded_postgres -- --ignored

# Page through rendered records without scripts on a fresh PostgreSQL 19 primary.
rows-check:
    sh packages/postgres/test.sh --rows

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

# Test an independent Aiv service through the same HTTP and database setup.
parcels-check: build
    sh bench/web/replay.sh

# Test a fresh author's inventory vote, projection and price confidentiality.
stock-check: build
    sh bench/web/stock.sh
    sh bench/web/stock.sh --first-pass

# Evaluate the public guarded profile or a revealed JSONL file on a fresh PostgreSQL 19 cluster.
observe cases="bench/observer/public.jsonl" program_sha="" case_sha="":
    env -u AIV_TEST_DATABASE_URL -u AIV_DATABASE_URL -u AIV_ADMIN_DATABASE_URL sh packages/postgres/test.sh --observe {{quote(cases)}} {{quote(program_sha)}} {{quote(case_sha)}}

core-test:
    INSTA_UPDATE=no {{ CARGO }} test --workspace --locked --exclude aivlang

# Substitute a stock Gleam predicate while preserving the other package entries.
vote-host: build
    cd bench/vote_host && sh run.sh

aiv-check:
    {{ CARGO }} test --locked --test discovery_policy --test discovery_types --test typed_records --test text_bytes --test guard_behavior --test teaching --test repair --test repair_catalog --test sigils --test error_forms --test error_values --test entity_contract --test privacy --test visibility_tokens --test advice --test review_delta --test impact --test protocol

# Verify string decisions and require six deliberately wrong programs to be detected.
guard-check:
    {{ CARGO }} test --locked --offline --test guard_behavior -- --nocapture

# Require independent cases to catch a removed or inverted actor check.
rule-check:
    {{ CARGO }} test --locked --offline -p aivlang --test check_rule

# Local behavior checks for public fixtures. Requires cached crates and OTP.
acceptance:
    {{ CARGO }} test --locked --offline --test record_authority --test records_compiler --test related --test documents --test document_api --test collaboration --test collection_roles --test access_roles
    {{ CARGO }} test --locked --offline --test starter --test web --test web_service --test projections --test projection_grants --test task_update --test typed_records --test pipes --test canonical --test chains --test chain_failures
    {{ CARGO }} test --locked --offline --bin aivk web::
    {{ CARGO }} test --locked --offline --bin aivk advice::comparison
    {{ CARGO }} test --locked --offline --bin aivk decision::
    {{ CARGO }} test --locked --offline --test decision --test decision_scale --test review_cover --test seal_lookup -- --nocapture
    {{ CARGO }} test --locked --offline --test kit_revision --test kit_sources --test review_delta --test role_filter --test derived_text --test vote_delta --test priority --test access_offline --test acceptance_trial --test assurance --test witness --test witness_cost --test witness_synthesis -- --nocapture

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
            infra_*|live_browser|outbound_tls|delivery_postgres|access_postgres|embedded_postgres|grant_upgrade|dispatch|entity_storage|native_host|privacy_postgres|history_import|shards|shard_load|shard_moves|rebalance|move_rooms|transfer) continue ;;
        esac
        set -- "$@" --test "$name"
    done
    {{ CARGO }} test -p aivlang --locked --offline "$@"
    {{ CARGO }} test -p aivlang --locked --offline --no-default-features --features javascript --test javascript --test kit_sources --test prepare

# Replay the gallery decision trial, including the first failed answer.
decision-check: build
    sh bench/decisions/replay.sh

# Replay one unguided answer and two independently guided answers.
chain-check: build
    sh bench/pipes/replay.sh

# Repeat both cold authoring tasks with their published answers.
cold-check: build
    sh bench/cold/replay.sh

# Replay six readings of one vague request and the program that keeps them alive.
readings-check: build
    sh bench/readings/replay.sh

# Replay immutable answers. Requires stock Gleam, Go and OTP.
bench-check:
    cd bench/discovery && shasum -a 256 -c frozen.sha256 controls.sha256 matched.sha256 oracle.sha256
    cd bench/absence && shasum -a 256 -c frozen.sha256 oracle.sha256
    cd bench/errors && shasum -a 256 -c frozen.sha256 positional.sha256
    {{ CARGO }} test --locked --test discovery_trials -- --ignored --nocapture
    {{ CARGO }} test --locked --test sigils --test error_forms --test error_values -- --nocapture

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

# Search what a push of this branch and its new tags would send. The remote already has UPSTREAM.
push-check upstream:
    sh tools/pre-push.sh --against {{quote(upstream)}}

# Run the same search before every push from this repository and its worktrees. Repeat after an update.
push-hook:
    hook="$(git rev-parse --git-path hooks)/pre-push"; \
    if [ -e "$hook" ] && ! grep -q 'aivk check-private' "$hook"; then echo 'Another pre-push hook is installed. Nothing was changed.' >&2; exit 1; fi; \
    mkdir -p "$(dirname "$hook")" && install -m 755 tools/pre-push.sh "$hook"

# Install only the locked build tool. The resulting page has no npm dependency.
savia-tools:
    npm ci --prefix runtime/surface --ignore-scripts --include=dev --no-audit --no-fund --prefer-offline

# Ship a standalone page and a split web directory from one Aiv view.
savia: javascript-kit
    test -f runtime/surface/node_modules/esbuild/package.json || just savia-tools
    bin/javascript/aivk build examples/savia --target javascript
    node runtime/surface/pack.mjs examples/savia

# Local generated JavaScript and OTP. No sockets or database.
savia-check: build savia
    bash bench/savia/web/check.sh
    bash bench/savia/oracle/check.sh --js
    bash bench/savia/oracle/check.sh

# Optional Linux ARM64 runtime. Other hosts use a local Docker socket and cached image.
savia-native: native-kit
    bash bench/savia/oracle/check.sh --arm64
    bash bench/savia/native/run.sh
    bash bench/savia/frame/check.sh

# Independent native graphics pilot. No browser, web assets or npm required.
savia-frame: native-kit
    bash bench/savia/frame/check.sh

# Install the pinned browser build tools and optional renderers.
ui-tools:
    npm ci --prefix packages/ui/web --ignore-scripts --include=dev --no-audit --no-fund --prefer-offline

# Produce enhanced and portable standalone previews with the same Aiv client.
ui: javascript-kit
    test -f packages/ui/web/node_modules/esbuild/package.json || just ui-tools
    bash bench/ui/build.sh --web

# Pure model and projection checks with an existing Kit, including service-only builds.
ui-otp:
    bash bench/ui/oracle/check.sh --otp
    bash bench/ui/selector.sh
    bash bench/ui/prisma.sh

# Offline with cached npm packages and OTP. No database or socket.
ui-check: build ui ui-otp
    bash bench/ui/web.sh
    bash bench/ui/reject.sh --web
    bash bench/ui/install.sh
    bash packages/ui/install.sh examples/savia --core --check
    bash bench/ui/oracle/check.sh --js
    bash bench/ui/selector.sh --js
    bash bench/ui/prisma.sh --js

# Linux ARM64, or a local Docker socket and cached image. No web toolchain.
ui-native: native-kit
    bash bench/ui/oracle/check.sh --arm64
    bash bench/ui/selector.sh --arm64
    bash bench/ui/prisma.sh --arm64
    bash bench/ui/build.sh --native
    bash bench/ui/reject.sh --native
    bash bench/ui/activation/check.sh --native
    bash bench/ui/activation/check.sh --scenes-native
    bash bench/ui/frame/memory.sh

# Independent check with an existing Kit, including service-only builds.
ui-equivalence:
    bash bench/ui/equivalence/check.sh

# Generate self-reporting pages and run the pure oracle in generated JavaScript.
ui-equivalence-dom: javascript-kit
    test -f packages/ui/web/node_modules/esbuild/package.json || just ui-tools
    bash bench/ui/equivalence/check.sh --js
    bash bench/ui/equivalence/check.sh --dom

# Opt-in real input checks. Requires a local Chromium installation and browser automation.
ui-chromium: ui
    npm ci --prefix bench/ui/activation --ignore-scripts --include=dev --no-audit --no-fund --prefer-offline
    bash bench/ui/activation/check.sh
    bash bench/ui/activation/check.sh --scenes
    bash bench/ui/activation/check.sh --edges
    bash bench/ui/activation/check.sh --pixels

# Ask the pixels of both surfaces, with random views and with 3,234 texts.
ui-pixels: javascript-kit native-kit
    npm ci --prefix bench/ui/activation --ignore-scripts --include=dev --no-audit --no-fund --prefer-offline
    bash bench/ui/activation/check.sh --pixels-both
    bash bench/ui/activation/check.sh --edges-both 400 12 100
    bash bench/ui/activation/check.sh --text

# Native oracle and pixel comparison. Requires Linux ARM64 or local Docker.
ui-equivalence-native: native-kit
    bash bench/ui/equivalence/check.sh --arm64
    bash bench/ui/equivalence/check.sh --pixels

# Offline synthetic replies across active and replacement editors. No service.
ui-replies:
    bash bench/ui/replies/check.sh
