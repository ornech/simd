#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../client"

: "${VITE_SIMD_BASE:=}"
if [ -n "$VITE_SIMD_BASE" ]; then
  export VITE_SIMD_BASE
fi

echo "[client] node: $(node --version 2>/dev/null || echo '?')"
echo "[client] npm:  $(npm --version 2>/dev/null || echo '?')"
echo "[client] VITE_SIMD_BASE=${VITE_SIMD_BASE:-"(auto: hostname:8080)"}"

npm install
npm run dev
