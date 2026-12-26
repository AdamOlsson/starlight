#!/usr/bin/env sh
set -eu
cd "$(dirname "$0")/.."

cargo test
cargo run --quiet -p sim -- --distance-mm 1000 --sequences 3

if ! command -v rustup >/dev/null 2>&1 || ! rustup toolchain list | grep -q '^esp'; then
    echo "error: esp toolchain missing; run inside the project image or install espup" >&2
    exit 1
fi

. /usr/local/bin/export-esp.sh 2>/dev/null || true
cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
    --features device-mobile-node
cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
    --features device-base-station
