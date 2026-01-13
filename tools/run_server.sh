#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../simd"

: "${SIMD_LISTEN:=127.0.0.1:8080}"
: "${SIMD_SEED:=42}"
: "${SIMD_SCENARIO:=scenarios/grid_20x20.json}"

echo "[server] rustc: $(rustc --version 2>/dev/null || echo '?')"
echo "[server] cargo: $(cargo --version 2>/dev/null || echo '?')"
echo "[server] listen=$SIMD_LISTEN seed=$SIMD_SEED scenario=$SIMD_SCENARIO"

cargo run -p simd-server -- --scenario "$SIMD_SCENARIO" --seed "$SIMD_SEED" --listen "$SIMD_LISTEN"
