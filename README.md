# drizzle

Sell a lot, slowly.

If you sell a big bag into a pool in one trade, the price runs away from you. That is not the pool being unfair, it is how a constant product pool works, and it gets worse the bigger your trade is next to the pool.

drizzle spreads that sale over time. You escrow the full amount in one contract, pick how many slices and how far apart they should be, and each slice swaps on its own. Between slices the market gets time to notice the cheap price and trade it back up, so the next slice starts from a healthier pool.

drizzle does not run its own pool and it does not issue tokens. This version sits on top of Soroswap, because Soroswap is the one with a live pool on testnet. That is a deployment choice, not a lock in. The router address is passed in at initialize, so the same contract design can run on Aquarius, Phoenix or another Stellar DEX, with a small adapter where its router speaks a different interface. On testnet that means native XLM in, Circle testnet USDC out, through the Soroswap XLM and USDC pair that is already there.

## Why I built it

Stellar already has good AMMs. Soroswap, Aquarius and Phoenix all let you swap, and Aquarius recently added limit orders. What none of them do is spread one big order over time. On Ethereum that idea is called a TWAMM, and treasuries and whales use it when they need to sell without wrecking their own price. I wanted the smallest honest version of it running on Stellar, on a real pool, with real tokens.

The honest part matters. Slicing alone does not create a better price. If nobody trades between your slices, ten small sells land in almost exactly the same place as one big sell, and there is a test in this repo that proves it. The gain comes from time, and from other people trading while you wait.

## What it does

1. You place a long order. The full amount moves into escrow in the drizzle contract.
2. Anyone can execute the next slice once its interval has passed. The slice swaps through the Soroswap router, and the proceeds go straight to you, never to the caller.
3. You set a floor per slice when you place the order. A slice that would pay less than the floor does not run.
4. You can cancel at any time and get back whatever has not sold yet.
5. `quote` asks the router what selling an amount in one trade would pay right now, so the two paths can be compared on the same pool.

## What it means for your money

This is the actual testnet run, not a simulation. The seller sold 49,000 XLM into the Soroswap testnet pool. Before placing the order, the router quoted the whole sale in one trade. Then the order ran in ten slices, with a second account trading back between slices the way a market does.

| How it sold | USDC received |
| --- | --- |
| All at once, quoted on chain before the order | 16,600.75 |
| Ten slices through drizzle, received | 16,928.57 |

That is 327.82 USDC more kept on the same sale, about 2 percent. The second account is part of the demo and I am not hiding it. Without flow between slices, the sliced number would have been about the same as selling at once, just slower.

## A run you can inspect

Everything here is on Stellar testnet. The tokens are the real ones for that network. XLM is native, and the USDC is Circle testnet USDC, issuer `GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5`.

| What | Link |
| --- | --- |
| drizzle contract | [CBO4KFW6ERFLKK4N74HCZOL6CNCO3NDFDKKHVATITZTW2IANXUH3ZGJM](https://lab.stellar.org/r/testnet/contract/CBO4KFW6ERFLKK4N74HCZOL6CNCO3NDFDKKHVATITZTW2IANXUH3ZGJM) |
| Soroswap router | [CCJUD55AG6W5HAI5LRVNKAE5WDP5XGZBUDS5WNTIVDU7O264UZZE7BRD](https://lab.stellar.org/r/testnet/contract/CCJUD55AG6W5HAI5LRVNKAE5WDP5XGZBUDS5WNTIVDU7O264UZZE7BRD) |
| Soroswap XLM and USDC pair | [CCBX3NZTCQLQFSPG7HBOKL4P2RVPOPVFHDNRTOSCCJWBTPL2GHEH7RQS](https://lab.stellar.org/r/testnet/contract/CCBX3NZTCQLQFSPG7HBOKL4P2RVPOPVFHDNRTOSCCJWBTPL2GHEH7RQS) |
| Native XLM contract | [CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC](https://lab.stellar.org/r/testnet/contract/CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC) |
| Circle USDC contract | [CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA](https://lab.stellar.org/r/testnet/contract/CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA) |
| Place the 49,000 XLM order | [aa22cc78](https://stellar.expert/explorer/testnet/tx/aa22cc78343a354957ff8645e5235332db0a6131657d70e6dd2a2d52ddd72fd8) |
| First slice | [bae0ff03](https://stellar.expert/explorer/testnet/tx/bae0ff03c2a2b63243c2d0d675b635a3ee8dc725e76ed4b86f42318ad6d619f0) |
| Last slice | [96a359c9](https://stellar.expert/explorer/testnet/tx/96a359c97ebf0b2d85e779179f01f349d8d9d57461fdae311cb8e9fcb0944435) |
| Final received | 16,928.57 USDC |

The full run, every slice and every buyback with its hash, is in `demo-testnet.log`.

## Start here

You need Rust and the Stellar CLI.

```bash
cargo test
stellar contract build
./scripts/demo-testnet.sh
```

The tests cover the parts that matter. The quote comes from the router. Slices alone do not beat one big swap. Slices win when the market pushes back. A slice cannot run before its interval, and a slice below your floor does not run at all. Cancelling refunds what is left, and only the owner can cancel. The router in the tests is a small stand in that prices and pulls tokens the way Soroswap does. It exists only in the test code. On testnet, drizzle calls the real router.

The demo script deploys drizzle, points it at the Soroswap router with native XLM and Circle USDC, quotes the sale in one trade, then runs it in slices with a second account buying back between them. The accounts are funded by friendbot, and both sides open a USDC trustline first, because that is what receiving USDC on Stellar takes.

The site is in `web/`, live at https://alchemist199.github.io/drizzle/ . It is plain HTML with GSAP for the motion and Fraunces for the type, no build step. Connect Freighter on testnet there, pick an amount and a slice count, and the page places the order and runs the slices itself while it stays open. Every slice shows its transaction in the history on the page.

## Limits, plainly

This is a hackathon build, not a product. There is no keeper network yet. On the web page the browser itself is the keeper, it runs each slice on its own while the page stays open, and closing the page pauses the order until someone calls execute again. The contract does not care who calls it, the proceeds always go to the owner. One pair is wired up, XLM into USDC, because that is the pair with real depth on Soroswap testnet. The contract takes any router and any two tokens at initialize, so other pairs are a deployment choice, not a rewrite, but I have only proven this one.

The sliced result depends on other traders showing up. In a dead pool with no flow, drizzle gets you the same price as selling at once, just slower, and you pay the pool fee on every slice either way. I would rather say that here than hide it.

Testnet also resets from time to time, so the contract ids above will eventually go dead. The demo script redeploys everything it owns. It does not redeploy Soroswap, because that part was never mine.

## Repo layout

| Path | What is in it |
| --- | --- |
| `contracts/drizzle` | The escrow and slicing contract |
| `scripts/demo-testnet.sh` | Full testnet run against Soroswap, prints every id and hash |
| `demo-testnet.log` | The run in the table above, slice by slice |
| `web/` | The site, one page, no build step |
