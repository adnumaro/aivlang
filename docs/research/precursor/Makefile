.PHONY: build run test

build:
	cargo run --quiet --locked --manifest-path checker/Cargo.toml
	gleam build --warnings-as-errors

run: build
	gleam run

test:
	python3 -u check.py
