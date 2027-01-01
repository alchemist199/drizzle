# drizzle

Sell a lot, slowly.

If you sell a big bag into a small pool in one trade, the price runs away from you. The pool is not being unfair. That is just how a constant product pool works, and the bigger your trade is next to the pool, the worse it gets.

drizzle is a small Soroban contract that sells for you in slices instead. You escrow the full amount, pick how many slices and how far apart they should be, and each slice trades against the pool on its own. Between slices the market gets time to notice the cheap price and trade it back up, so the next slice starts from a healthier pool.

## Why I built it

Stellar already has good AMMs. Soroswap, Aquarius and Phoenix all let you swap, and Aquarius recently added limit orders. What none of them do is spread one big order over time. On Ethereum that idea is called a TWAMM, and treasuries and whales use it when they need to sell without wrecking their own price. I wanted to see the smallest honest version of it running on Stellar.

The honest part matters. Slicing alone does not create a better price. If nobody trades between your slices, ten small sells land in almost exactly the same place as one big sell, and there is a test in this repo that proves it. The gain comes from time, and from other people trading while you wait.

## What it does

1. A pool holds two tokens and prices trades with the constant product rule.
2. You place a long order. The full amount moves into escrow in the contract.
3. Anyone can execute the next slice once its interval has passed. The proceeds go straight to you, never to the caller.
4. You can cancel at any time and get back whatever has not sold yet.
5. A plain instant swap is there too, so the two paths can be compared on the same pool.

## What it means for your money

Say a pool holds 1,000,000 of each token and the price starts at 1 to 1. You need to sell 200,000.

| How you sell | What you get back |
| --- | --- |
| All at once | 166,666 |
| Ten slices, market trades back between them | 196,007 |

That is roughly 29,000 more kept in your pocket on the same sale. The exact sliced number from the testnet run is in the table below.

## A run you can inspect

Everything here is on Stellar testnet.

| What | Link |
| --- | --- |
| Pool contract | [CCFAYLDT2DSIRO6PEABX6HQIUOR6GAPWHAYDDU6XCJCBG75BG2EHQPWV](https://lab.stellar.org/r/testnet/contract/CCFAYLDT2DSIRO6PEABX6HQIUOR6GAPWHAYDDU6XCJCBG75BG2EHQPWV) |
| Token A | [CBTIKFHG7LTIRSKRZK53GAUFUGHMANH2G5T2GFWRHDDCFW7YUE7HNPUZ](https://lab.stellar.org/r/testnet/contract/CBTIKFHG7LTIRSKRZK53GAUFUGHMANH2G5T2GFWRHDDCFW7YUE7HNPUZ) |
| Token B | [CCBVXSZDKXFZO6UWI2OEAYLUUMEROEQOL2J6UQRN2Y4KDPEWCKUS64JA](https://lab.stellar.org/r/testnet/contract/CCBVXSZDKXFZO6UWI2OEAYLUUMEROEQOL2J6UQRN2Y4KDPEWCKUS64JA) |
| Add liquidity 1,000,000 / 1,000,000 | [5882d41d](https://stellar.expert/explorer/testnet/tx/5882d41d701ac1be04881ce78015b6de5c1ff14fa2fa73e4331c67e398a763db) |
| Quote for selling 200,000 at once | 166,666 |
| Long order, ten slices | [4b478a16](https://stellar.expert/explorer/testnet/tx/4b478a16ac1a59c812eeef457afccf8cf8c58d6aa3bad786b16debc60fd8e647) |
| Final received | 196,007 |
| Last slice | [6ce76bd3](https://stellar.expert/explorer/testnet/tx/6ce76bd3d252515551e1ebf32bfd6eb23879fdb173c7e32aab8c464a1caf6287) |

The demo script records every slice and every arbitrage buyback, so the numbers above can be checked rather than trusted.

## Start here

You need Rust and the Stellar CLI.

```bash
cargo test
stellar contract build
./scripts/demo-testnet.sh
```

The tests cover the parts that matter. Selling at once moves the price. Slices alone do not beat one big swap. Slices win when the market pushes back. A slice cannot run before its interval. Cancelling refunds what is left, and only the owner can cancel.

The demo script deploys two demo tokens and the pool on testnet, seeds a 1,000,000 pool, quotes the instant sale, then runs a 200,000 order in ten slices with an arbitrageur account buying the cheap side back after each slice.

There is also a single page in `web/` that lets you move the sale size and see both outcomes side by side.

## Limits, plainly

This is a hackathon build, not a product. The pool charges no fee, so liquidity providers earn nothing here. There is no keeper network, slices run when someone calls execute. The demo tokens are mock SEP-41 tokens with an admin who can mint, they exist only so the contract can be exercised end to end on testnet. A production version would sit on top of an existing Stellar pool instead of running its own, and would need proper fee handling and audits before touching real money.

The sliced result also depends on other traders showing up. In a dead pool with no flow, drizzle gets you the same price as selling at once, just slower. I would rather say that here than hide it.

## Repo layout

| Path | What is in it |
| --- | --- |
| `contracts/drizzle` | The pool and long order contract |
| `contracts/mock-token` | Demo token for testnet |
| `scripts/demo-testnet.sh` | Full testnet run, prints every id and hash |
| `web/index.html` | One page explainer with a sale size slider |
