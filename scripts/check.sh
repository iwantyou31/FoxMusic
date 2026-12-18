#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
test -x FoxMusic.desktop
if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate FoxMusic.desktop
fi
npm run build
node scripts/ui-smoke.cjs
node scripts/scroll-test.cjs
python3 -I -B scripts/smart-test.py
ports_test=$(mktemp)
trap 'rm -f -- "$ports_test"' EXIT
cc -std=gnu11 scripts/ports-test.c -o "$ports_test" $(pkg-config --libs --cflags glib-2.0 fftw3f libpipewire-0.3) -lm
"$ports_test"
cargo test --manifest-path desktop/Cargo.toml
cargo build --release --manifest-path desktop/Cargo.toml
desktop/target/release/foxmusic --diagnose
