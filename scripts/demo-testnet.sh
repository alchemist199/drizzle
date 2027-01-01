#!/usr/bin/env bash
# drizzle testnet demo, on products that already exist.
# Soroswap router and its XLM and USDC pair, native XLM in,
# Circle testnet USDC out. drizzle only escrows and slices.
set -euo pipefail
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
cd "$(dirname "$0")/.."
NET=testnet
python3 scripts/rpc-proxy.py >/dev/null 2>&1 &
export STELLAR_RPC_URL=http://127.0.0.1:8791
export STELLAR_NETWORK_PASSPHRASE='Test SDF Network ; September 2015'

ROUTER=CCJUD55AG6W5HAI5LRVNKAE5WDP5XGZBUDS5WNTIVDU7O264UZZE7BRD
XLM=CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC
USDC=CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA
USDC_ISSUER=GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5
TOTAL=490000000000   # 49,000 XLM in stroops

for k in drizzle-lp drizzle-seller drizzle-arb; do
  stellar keys generate "$k" --network $NET >/dev/null 2>&1 || true
  curl -s -m 30 "https://friendbot.stellar.org/?addr=$(stellar keys address $k)" >/dev/null || true
done
SELLER=$(stellar keys address drizzle-seller)
ARB=$(stellar keys address drizzle-arb)
echo "seller $SELLER"
echo "arb $ARB"
echo "router $ROUTER"

# Receiving USDC on Stellar takes a trustline. Open one on both sides.
for k in drizzle-seller drizzle-arb; do
  stellar tx new change-trust --source-account "$k" --network $NET \
    --line "USDC:$USDC_ISSUER" >/dev/null 2>&1 || true
done

DRIZZLE=$(stellar contract deploy --wasm target/wasm32v1-none/release/drizzle.wasm \
  --source drizzle-lp --network $NET 2>/dev/null | tail -1)
echo "drizzle $DRIZZLE"
stellar contract invoke --id "$DRIZZLE" --source drizzle-lp --network $NET -- \
  initialize --router "$ROUTER" --token_in "$XLM" --token_out "$USDC" >/dev/null

invoke() {
  local src=$1 id=$2; shift 2
  stellar contract invoke --id "$id" --source "$src" --network $NET -- "$@" \
    2>/tmp/drizzle-err.log | tail -1
  grep -o 'tx/[a-f0-9]*' /tmp/drizzle-err.log | tail -1 || true
}

# The arbitrageur needs USDC to trade back with. It buys it on the
# same pool first. Top both accounts up from friendbot accounts if
# the balances are short, the way the recorded run did.
echo "quote selling $TOTAL stroops at once"
invoke drizzle-lp "$DRIZZLE" quote --amount_in $TOTAL
echo "place long order in ten slices"
invoke drizzle-seller "$DRIZZLE" place_order --owner "$SELLER" \
  --total $TOTAL --slices 10 --interval 1 --min_slice_out 0

for i in $(seq 1 10); do
  echo "slice $i"
  OUT=$(invoke drizzle-lp "$DRIZZLE" execute --id 1 | head -1 | tr -d '"')
  echo "received $OUT"
  BUY=$(( OUT * 99 / 100 ))
  DEADLINE=$(( $(date +%s) + 7200 ))
  stellar contract invoke --id "$ROUTER" --source drizzle-arb --network $NET -- \
    swap_exact_tokens_for_tokens --amount_in "$BUY" --amount_out_min 0 \
    --path "[\"$USDC\",\"$XLM\"]" --to "$ARB" --deadline "$DEADLINE" >/dev/null 2>&1 || true
  sleep 6
done

echo "final order"
invoke drizzle-lp "$DRIZZLE" order --id 1
echo "seller USDC balance"
invoke drizzle-lp "$USDC" balance --id "$SELLER"
