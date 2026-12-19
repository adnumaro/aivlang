export PATH := justfile_directory() / '.tools/bin' + ':' + env_var('PATH')
export CARGO := env_var_or_default('CARGO', 'cargo')
UV := env_var_or_default('UV', 'uv')
guide := UV + ' run docs/research/portal/build.py'

# Build the release compiler and install it in bin/.
build:
    {{ CARGO }} build --release --locked -p aivlang -p aiv-transition
    mkdir -p bin
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/aivk
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivc" bin/aivc

# Test the compiler and check the guide against the working tree.
test: docs && docs-check
    INSTA_UPDATE=no {{ CARGO }} test --locked --workspace

# Run only the core tests without accepting changed snapshots.
core-test:
    INSTA_UPDATE=no {{ CARGO }} test --workspace --locked --exclude aivlang

# Assess Aiv syntax against behavior and fixed authoring budgets.
aiv-check: build
    {{ UV }} run bench/equations/replay.py --check
    {{ UV }} run bench/drafts/replay.py --check
    {{ UV }} run bench/luna/replay.py --check
    {{ UV }} run bench/topics/replay.py --check
    {{ UV }} run bench/sigils/replay.py --check
    {{ UV }} run bench/inputs/replay.py --check
    {{ UV }} run bench/layout/replay.py --check
    ./bin/aivk single < examples/equations/src/main.aivl
    ./bin/aivk describe main.greeting examples/equations --json

# Replay saved code and check measured evidence. See bench/README.md for tools.
bench-check: aiv-check
    {{ UV }} run bench/run.py --check
    {{ UV }} run bench/replicate.py --check
    python3 -B bench/equivalence.py --check
    python3 -B bench/mutations.py --check
    python3 -B bench/scale.py --check
    python3 -B bench/contention.py --check
    python3 -B bench/workflow/oracle.py
    {{ UV }} run bench/workflow/trial.py --check
    {{ UV }} run bench/workflow/speed.py --check
    {{ UV }} run bench/workflow/indexed.py --check
    {{ UV }} run bench/runs/check.py --check
    {{ UV }} run bench/edition/replay.py --check
    {{ UV }} run bench/agents/measure.py --check
    {{ UV }} run bench/agents/overlay.py --check
    {{ UV }} run bench/durable/trial.py --check
    {{ UV }} run bench/replay_onboarding.py --check
    {{ UV }} run bench/transfers/replay.py --check
    python3 -B bench/native_validation/check.py --check
    python3 -B bench/native_validation/cli.py
    python3 -B bench/native_validation/witness.py --check
    {{ UV }} run bench/team/check.py --check
    python3 -B bench/native_stream/check.py
    python3 -B bench/counterexamples/check.py
    {{ UV }} run bench/native/run.py --check
    {{ UV }} run bench/service/check.py
    {{ UV }} run bench/service/access/replay.py --check
    {{ UV }} run bench/rooms/replay.py --check
    {{ UV }} run bench/rooms/timing.py --check
    python3 -B bench/service/recovery.py --check
    python3 -B bench/service/paired/run.py --check

# Capture fresh reports without overwriting the checked-in evidence.
bench-run out: build
    mkdir "{{out}}"
    {{ UV }} run bench/run.py > "{{out}}/results.json"
    python3 -B bench/contention.py > "{{out}}/contention.json"
    python3 -B bench/scale.py > "{{out}}/scale.json"
    {{ UV }} run bench/workflow/speed.py > "{{out}}/speed.json"
    {{ UV }} run bench/workflow/indexed.py > "{{out}}/indexed.json"
    {{ UV }} run bench/agents/measure.py > "{{out}}/agents.json"
    {{ UV }} run bench/replay_onboarding.py > "{{out}}/onboarding.json"
    {{ UV }} run bench/transfers/replay.py > "{{out}}/transfers.json"
    {{ UV }} run bench/native/run.py > "{{out}}/native.json"
    {{ UV }} run bench/service/check.py > "{{out}}/authors.jsonl"
    python3 -B bench/service/recovery.py > "{{out}}/recovery.json"
    python3 -B bench/service/paired/run.py > "{{out}}/paired.json"

# Build and run the chapter publication example.
demo: build
    ./bin/aivk run examples/intent

# Check token counts for the two publishing examples with one compiler.
intent-cost: build
    {{ UV }} run docs/research/lab/intent_cost.py --check

# Read the briefing, generating the local guide on first use.
brief:
    @test -f docs/research/Aiv.html || {{ guide }}
    @python3 docs/research/portal/read.py

# Give an author the compact example used in the read-service trial.
read-card:
    @cat bench/rooms/tiny.txt

# Run the policy tests and replay the recorded Aiv and Gleam submissions.
pilot: build
    python3 -B docs/research/lab/test_policy.py
    {{ UV }} run docs/research/lab/pilot/run.py --check

# Rebuild the interactive guide.
docs:
    {{ guide }}

# Rebuild the guide whenever its inputs change.
docs-watch:
    {{ guide }} --watch

# Verify the guide and saved evidence without writing files.
docs-check:
    {{ guide }} --check

# Test and record a change with a summary and its impact.
docs-record $SUMMARY $IMPACT:
    {{ guide }} --record
