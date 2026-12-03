.PHONY: run build release test lint fmt install demo

run:        ## Run on your home folder (debug build)
	cargo run --
build:
	cargo build
release:    ## Optimised binary at target/release/duster
	cargo build --release
test:
	cargo test
lint:
	cargo fmt --check && cargo clippy --all-targets -- -D warnings
fmt:
	cargo fmt
install:    ## Install into ~/.cargo/bin
	cargo install --path .
demo:       ## Create a throwaway folder full of junk and open it in dry-run mode
	./scripts/make-demo.sh /tmp/duster-demo && cargo run --release -- --dry-run /tmp/duster-demo
