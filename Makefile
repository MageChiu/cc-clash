# cc-clash build entrypoints (Monorepo & Build Agent).
# Thin wrappers so CI and humans share one set of commands.

.PHONY: help build test lint fmt fmt-check schemas contract-tests flutter-test clean

help:
	@echo "cc-clash make targets:"
	@echo "  build          build the Rust workspace"
	@echo "  test           run all Rust tests (includes contract tests)"
	@echo "  contract-tests run only the contract-test crate"
	@echo "  lint           clippy with warnings denied"
	@echo "  fmt            format the Rust workspace"
	@echo "  fmt-check      verify formatting"
	@echo "  schemas        regenerate contracts/schemas/*.json from cc-contracts"
	@echo "  flutter-test   run Flutter app tests (needs Flutter SDK)"
	@echo "  clean          cargo clean"

build:
	cd rust && cargo build --workspace

test:
	cd rust && cargo test --workspace

contract-tests:
	cd rust && cargo test -p cc-contract-tests

lint:
	cd rust && cargo clippy --all-targets -- -D warnings

fmt:
	cd rust && cargo fmt --all

fmt-check:
	cd rust && cargo fmt --all --check

schemas:
	cd rust && cargo run -p cc-contracts --bin export-schemas

flutter-test:
	cd apps/flutter && flutter pub get && flutter test

clean:
	cd rust && cargo clean
