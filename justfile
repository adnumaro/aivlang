export PATH := justfile_directory() / '.tools/bin' + ':' + env_var('PATH')
export CARGO := env_var_or_default('CARGO', 'cargo')
UV := env_var_or_default('UV', 'uv')
guide := UV + ' run docs/research/portal/build.py'

# Build the release compiler and install it in bin/.
build: docs
    {{ CARGO }} build --release --locked
    mkdir -p bin
    install -m 755 "${CARGO_TARGET_DIR:-target}/release/aivk" bin/aivk

# Test the compiler and check the guide against the working tree.
test: docs && docs-check
    {{ CARGO }} test --locked

# Build and run the chapter publication example.
demo: build
    ./bin/aivk run examples/intent

# Check token counts for the two publishing examples with one compiler.
intent-cost: build
    {{ UV }} run docs/research/lab/intent_cost.py --check

# Read the current project briefing without rebuilding the guide.
brief:
    @python3 docs/research/portal/read.py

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
