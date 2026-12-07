#!/bin/zsh
# Verificación completa del clon Cometa RS. Ejecutar desde la raíz del repo.
# Evidencia: checks + tests (ambos modos de feature) + demo con screenshot + selftest.
set -e
cd "$(dirname "$0")/.."

echo "== 1. cargo fmt --check y clippy (-D warnings, sin/con ffmpeg) =="
cargo fmt --all -- --check
cargo clippy --workspace --no-default-features --all-targets -- -D warnings 2>&1 | tail -3
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tail -3

echo "== 2. cargo check --workspace (sin/con ffmpeg) =="
cargo check --workspace --no-default-features 2>&1 | tail -2
cargo check --workspace 2>&1 | tail -2

echo "== 3. tests core sin ffmpeg =="
cargo test -p cometa-core --no-default-features 2>&1 | grep -E "test result"

echo "== 4. tests core con ffmpeg (decode HEVC real) =="
cargo test -p cometa-core 2>&1 | grep -E "test result"

echo "== 5. tests workspace =="
cargo test --workspace 2>&1 | grep -E "test result"

echo "== 6. build release =="
cargo build --release -p cometa 2>&1 | tail -2
ls -lh target/release/cometa

echo "== 7. selftest =="
./target/release/cometa --selftest

echo "== 8. demo con screenshot (6 s) =="
rm -f /tmp/cometa-demo.png
COMETA_DEMO_CLOSE=6 COMETA_SCREENSHOT=/tmp/cometa-demo.png ./target/release/cometa --demo
ls -lh /tmp/cometa-demo.png

echo "== VERIFICACIÓN COMPLETA =="