#!/bin/zsh
# Ejecutar en macOS desde un clon con FFmpeg. Conservar los errores de cargo.
set -euo pipefail
cd "$(dirname "$0")/.."

source scripts/macos/ffmpeg-env.sh

echo "== Formato y clippy =="
cargo fmt --all --check
cargo clippy --locked -p cometa-core --no-default-features --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets -- -D warnings

# Keep the tests away from the pilot's settings, credentials and removable media.
scratch=$(mktemp -d "${TMPDIR:-/tmp}/cometa-verify.XXXXXXXX")
trap 'rm -rf "$scratch"' EXIT
export COMETA_HOME="$scratch/tests/home" COMETA_MODELS_DIR="$scratch/tests/models" COMETA_FLIGHTS="$scratch/tests/flights"
echo "== Interfaz =="
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui check
pnpm --dir ui test
pnpm --dir ui build
git diff --exit-code --stat -- crates/cometa/assets/ui
pnpm --dir ui screens
(cd ui && node scripts/rehearsal.mjs)
(cd ui && node scripts/bench-test.mjs)
(cd ui && node scripts/lab-test.mjs)
echo "== Pruebas =="
cargo test --locked -p cometa-core --no-default-features
cargo test --locked --workspace
python3 -X utf8 -B scripts/verify_flight_review.py

echo "== Compilación y diagnóstico local =="
cargo build --locked --release -p cometa
bin="${CARGO_TARGET_DIR:-target}/release/cometa"
export COMETA_HOME="$scratch/home" COMETA_MODELS_DIR="$scratch/models" COMETA_FLIGHTS="$scratch/flights"
"$bin" --version
"$bin" --selftest | tee "$scratch/selftest"
grep -q 'OK LOCAL' "$scratch/selftest"

echo "== Demo en un perfil vacío, con su ventana =="
COMETA_DEMO_CLOSE=8 COMETA_NO_AUDIO=1 "$bin" --demo
grep -F '[ui] page_ready' "$COMETA_HOME/cometa.log"
echo "Verificación completa"
