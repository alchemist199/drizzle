#!/usr/bin/env bash
# drizzle testnet demo. Deploys two demo tokens and the pool, seeds
# liquidity, then runs a 200,000 long order in ten slices. After each
# slice an arbitrageur account buys the cheap side back, the way a
# real market would. Prints every contract id and transaction hash.
set -euo pipefail
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
cd "$(dirname "$0")/.."
NET=testnet
# The CLI cannot always reach the public RPC from this machine, so
# route it through a tiny local proxy that forwards with curl.
python3 scripts/rpc-proxy.py >/dev/null 2>&1 &
export STELLAR_RPC_URL=http://127.0.0.1:8791
export STELLAR_NETWORK_PASSPHRASE='Test SDF Network ; September 2015'
RPC=""

for k in drizzle-lp drizzle-seller drizzle-arb; do
  stellar keys generate "$k" --network $NET >/dev/null 2>&1 || true
done
for k in drizzle-lp drizzle-seller drizzle-arb; do
  curl -s -m 30 "https://friendbot.stellar.org/?addr=$(stellar keys address $k)" >/dev/null || true
done
LP=$(stellar keys address drizzle-lp)
SELLER=$(stellar keys address drizzle-seller)
ARB=$(stellar keys address drizzle-arb)
echo "lp $LP"
echo "seller $SELLER"
echo "arb $ARB"

deploy() {
  stellar contract deploy --wasm "$1" --source drizzle-lp --network $NET $RPC 2>/dev/null | tail -1
}
TOKEN_A=$(deploy target/wasm32v1-none/release/mock_token.wasm)
TOKEN_B=$(deploy target/wasm32v1-none/release/mock_token.wasm)
POOL=$(deploy target/wasm32v1-none/release/drizzle.wasm)
echo "token_a $TOKEN_A"
echo "token_b $TOKEN_B"
echo "pool $POOL"

invoke() {
  local src=$1 id=$2; shift 2
  stellar contract invoke --id "$id" --source "$src" --network $NET $RPC -- "$@" 2>/tmp/drizzle-err.log | tail -1
  grep -o 'tx/[a-f0-9]*' /tmp/drizzle-err.log | tail -1 || true
}

invoke drizzle-lp "$TOKEN_A" initialize --admin "$LP" --decimals 7 --name "Token A" --symbol TKA >/dev/null
invoke drizzle-lp "$TOKEN_B" initialize --admin "$LP" --decimals 7 --name "Token B" --symbol TKB >/dev/null
invoke drizzle-lp "$POOL" initialize --token_a "$TOKEN_A" --token_b "$TOKEN_B" >/dev/null

invoke drizzle-lp "$TOKEN_A" mint --to "$LP" --amount 2000000 >/dev/null
invoke drizzle-lp "$TOKEN_B" mint --to "$LP" --amount 2000000 >/dev/null
invoke drizzle-lp "$TOKEN_A" mint --to "$SELLER" --amount 500000 >/dev/null
invoke drizzle-lp "$TOKEN_B" mint --to "$ARB" --amount 2000000 >/dev/null

echo "add liquidity 1000000 / 1000000"
invoke drizzle-lp "$POOL" add_liquidity --from "$LP" --amount_a 1000000 --amount_b 1000000

echo "quote selling 200000 at once"
invoke drizzle-lp "$POOL" quote --sell_a true --amount_in 200000

echo "place long order 200000 in 10 slices"
invoke drizzle-seller "$POOL" place_order --owner "$SELLER" --sell_a true --total 200000 --slices 10 --interval 1

for i in $(seq 1 10); do
  echo "slice $i"
  invoke drizzle-lp "$POOL" execute --id 1
  # arbitrageur buys the cheap side back toward even
  RES=$(stellar contract invoke --id "$POOL" --source drizzle-lp --network $NET $RPC -- reserves 2>/dev/null | tail -1)
  echo "reserves $RES"
  python3 - "$RES" > /tmp/drizzle-arb.txt <<'PY'
import json, sys
ra, rb = [int(x) for x in json.loads(sys.argv[1])]
if ra > rb:
    need = (ra - rb) // 2
    cost = rb * need // (ra - need) + 1
    print(cost)
else:
    print(0)
PY
  COST=$(cat /tmp/drizzle-arb.txt)
  if [ "$COST" != "0" ]; then
    echo "arb buys back with $COST"
    invoke drizzle-arb "$POOL" swap --from "$ARB" --sell_a false --amount_in "$COST" --min_out 0 >/dev/null
  fi
  sleep 6
done

echo "final order"
invoke drizzle-lp "$POOL" order --id 1
echo "seller token b balance"
invoke drizzle-lp "$TOKEN_B" balance --id "$SELLER"
echo "final reserves"
invoke drizzle-lp "$POOL" reserves
