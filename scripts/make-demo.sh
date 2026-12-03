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
# AI tools: app caches, update downloads and model weights (conversations are never listed)
mkdir -p "$D/Library/Application Support/Claude/"{Cache,"Code Cache",IndexedDB} \
  "$D/Library/Caches/"{com.openai.chat,com.anthropic.claudefordesktop.ShipIt} \
  "$D/.cache/huggingface/hub/"{models--Qwen--Qwen2.5-7B-Instruct,models--openai--whisper-large-v3} \
  "$D/.ollama/models/blobs" \
  "$D/Library/Application Support/Claude/vm_bundles/claudevm.bundle" \
  "$D/.local/share/claude/versions/"{2.1.9,2.1.10} "$D/.claude/"{debug,projects}
fallocate -l 450M "$D/Library/Application Support/Claude/vm_bundles/claudevm.bundle/rootfs.img"
fallocate -l 90M "$D/.local/share/claude/versions/2.1.9/claude"
fallocate -l 90M "$D/.local/share/claude/versions/2.1.10/claude"
fallocate -l 15M "$D/.claude/debug/session.txt"
fallocate -l 8M "$D/.claude/projects/chat.jsonl"
fallocate -l 60M "$D/Library/Application Support/Claude/Cache/data_1"
fallocate -l 20M "$D/Library/Application Support/Claude/Code Cache/js"
fallocate -l 5M "$D/Library/Application Support/Claude/IndexedDB/chats.leveldb"
fallocate -l 35M "$D/Library/Caches/com.openai.chat/Cache.db"
fallocate -l 140M "$D/Library/Caches/com.anthropic.claudefordesktop.ShipIt/update.zip"
fallocate -l 300M "$D/.cache/huggingface/hub/models--Qwen--Qwen2.5-7B-Instruct/model.safetensors"
fallocate -l 120M "$D/.cache/huggingface/hub/models--openai--whisper-large-v3/model.safetensors"
fallocate -l 250M "$D/.ollama/models/blobs/sha256-llama3"
echo "Demo folder ready: $D"
