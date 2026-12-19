CARGO ?= cargo
UV ?= uv
GUIDE = $(UV) run docs/research/portal/build.py

.PHONY: build test demo docs docs-watch docs-check docs-record
export CARGO SUMMARY IMPACT

build: docs
	$(CARGO) build --release --locked
	mkdir -p bin
	install -m 755 "$(or $(CARGO_TARGET_DIR),target)/release/aivk" bin/aivk

test: docs
	$(CARGO) test --locked
	$(MAKE) docs-check

demo: build
	./bin/aivk run examples/chapters

docs:
	$(GUIDE)

docs-watch:
	$(GUIDE) --watch

docs-check:
	$(GUIDE) --check

docs-record:
	$(GUIDE) --record
