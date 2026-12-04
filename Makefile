.PHONY: all fmt lint test demo hex
all: lint test demo

fmt:
	cargo fmt --all -- --check

lint: fmt hex
	cargo clippy --all-targets -- -D warnings

hex:
	scripts/check-hexagonal.sh

test:
	cargo test --release

demo:
	cargo run --release --quiet --bin grid-demo -- --replicas 3 --ops 10000 --seed 42
