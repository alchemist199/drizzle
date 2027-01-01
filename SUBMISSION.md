# drizzle

Sell a lot, slowly.

Selling a big bag into a pool in one trade moves the price against you. drizzle escrows the order and swaps it in small slices, one every few ledgers, so the market gets time to push back between slices. It is the TWAMM idea, built small and honest on Soroban.

It does not run its own pool and it does not issue tokens. This version sits on top of Soroswap, the DEX with a live testnet pool. The router is set at deploy time, so the same design can point at Aquarius, Phoenix or another Stellar DEX with a small adapter for its router. On testnet the run sold 49,000 native XLM into Circle testnet USDC through the real Soroswap XLM and USDC pair. Quoted in one trade before the order, that sale paid 16,600.75 USDC. Run in ten slices through drizzle, with a second account trading back between slices the way a market does, it received 16,928.57 USDC. That is 327.82 USDC more kept on the same sale.

Slicing alone does not create that gain, and the tests say so plainly. The gain comes from time and other traders. On the web page the slices run by themselves while the page stays open, the browser is the keeper for now, and every slice shows its transaction as it lands.

drizzle contract on testnet: CBO4KFW6ERFLKK4N74HCZOL6CNCO3NDFDKKHVATITZTW2IANXUH3ZGJM
Soroswap router: CCJUD55AG6W5HAI5LRVNKAE5WDP5XGZBUDS5WNTIVDU7O264UZZE7BRD
Place order transaction: https://stellar.expert/explorer/testnet/tx/aa22cc78343a354957ff8645e5235332db0a6131657d70e6dd2a2d52ddd72fd8
Last slice transaction: https://stellar.expert/explorer/testnet/tx/96a359c97ebf0b2d85e779179f01f349d8d9d57461fdae311cb8e9fcb0944435

Tags: Stellar, Soroban, DeFi, TWAMM, Soroswap, Testnet

Repo: https://github.com/alchemist199/drizzle
Web: https://alchemist199.github.io/drizzle/
