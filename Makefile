.PHONY: run build release test test-nvim lint fmt install demo

run:        ## Run on your home folder (debug build)
	cargo run --
build:
	cargo build
release:    ## Optimised binary at target/release/duster
	cargo build --release
test:
	cargo test
test-nvim:  ## Headless Neovim plugin test (needs nvim >= 0.9)
	cargo build --release && nvim --headless --clean -c "luafile tests/nvim_spec.lua"
lint:
	cargo fmt --check && cargo clippy --all-targets -- -D warnings
fmt:
	cargo fmt
install:    ## Install into ~/.cargo/bin
	cargo install --path .
demo:       ## Create a throwaway folder full of junk and open it in dry-run mode
	./scripts/make-demo.sh /tmp/duster-demo && cargo run --release -- --dry-run /tmp/duster-demo
