# cc-clash build entrypoints (Monorepo & Build Agent).
# Thin wrappers so CI and humans share one set of commands.

.PHONY: help build test lint fmt fmt-check schemas contract-tests flutter-test clean core core-macos core-ios core-android core-windows app release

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
	@echo "  core           build native cc-ffi lib for the host"
	@echo "  core-PLATFORM  build native cc-ffi lib (macos|ios|android|windows)"
	@echo "  app P=macos    build & package the Flutter app for platform P"
	@echo "  release V=x.y.z [P=\"macos android\"]  full release build"
	@echo "  clean          cargo clean + remove dist/"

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

core:
	./scripts/build-core.sh host

core-macos:
	./scripts/build-core.sh macos

core-ios:
	./scripts/build-core.sh ios

core-android:
	./scripts/build-core.sh android

core-windows:
	./scripts/build-core.sh windows

# make app P=macos
app:
	./scripts/build-app.sh $(P)

# make release V=0.2.0 P="macos android"
release:
	./scripts/release.sh $(V) $(P)

clean:
	cd rust && cargo clean
	rm -rf dist
