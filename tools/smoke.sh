#!/usr/bin/env bash
set -euo pipefail
BASE="${1:-http://127.0.0.1:8080}"

echo "[smoke] scenario shape"
curl -sf "$BASE/v1/scenario" | jq -e '(.regions|type=="array") and (.corridors|type=="array")' >/dev/null

echo "[smoke] create game"
GAME="$(curl -sf -X POST "$BASE/v1/games" -H 'Content-Type: application/json' -d '{"player_id":"A"}')"
GID="$(echo "$GAME" | jq -r .game_id)"
TOK="$(echo "$GAME" | jq -r .token)"
echo "[smoke] game=$GID"

echo "[smoke] join game (B)"
JOIN="$(curl -sf -X POST "$BASE/v1/games/$GID/join" -H 'Content-Type: application/json' -d '{"player_id":"B"}')"
TOKB="$(echo "$JOIN" | jq -r .token)"

echo "[smoke] cop A"
curl -sf -X POST "$BASE/v1/games/$GID/cop" -H 'Content-Type: application/json' -d "{\"token\":\"$TOK\"}" | jq -e '.turn>=0' >/dev/null

echo "[smoke] invalid combo rejected (expect 422)"
HTTP="$(curl -s -o /dev/null -w '%{http_code}' -X POST "$BASE/v1/games/$GID/orders" -H 'Content-Type: application/json' \
  -d "{\"token\":\"$TOK\",\"envelope\":{\"turn\":0,\"orders\":[{\"type\":\"apply_means\",\"region\":\"N_0_0\",\"means\":\"INST\",\"layer\":\"SOC\",\"intensity\":\"Low\"}]}}")"
[ "$HTTP" = "422" ] || { echo "expected 422 got $HTTP"; exit 2; }

echo "[smoke] ok"
