#!/usr/bin/env bash
# Create a sandbox folder with fake caches/build outputs to try duster safely.
set -euo pipefail
D="${1:-/tmp/duster-demo}"
rm -rf "$D"
mkdir -p "$D"/{.cache/pip,proj/target/debug,proj/src,web/node_modules/react,Videos,Library/Caches/Homebrew,app/__pycache__}
touch "$D/proj/Cargo.toml"
echo 'fn main() {}' > "$D/proj/src/main.rs"
head -c 80M /dev/urandom > "$D/proj/target/debug/app"
head -c 30M /dev/urandom > "$D/.cache/pip/wheel"
head -c 25M /dev/urandom > "$D/web/node_modules/react/index.js"
head -c 200M /dev/urandom > "$D/Videos/movie.mp4"
head -c 15M /dev/urandom > "$D/Library/Caches/Homebrew/x.tar"
head -c 1M /dev/urandom > "$D/app/__pycache__/a.pyc"
echo "Demo folder ready: $D"
