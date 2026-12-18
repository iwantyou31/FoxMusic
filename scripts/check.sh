#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
npm run build
node scripts/ui-smoke.cjs
cargo test --manifest-path desktop/Cargo.toml
cargo build --release --manifest-path desktop/Cargo.toml
desktop/target/release/foxmusic --diagnose
