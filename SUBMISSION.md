# drizzle

Sell a lot, slowly.

Selling a big bag into a small pool in one trade moves the price against you. drizzle escrows the order and sells it in small slices, one every few ledgers, so the market gets time to push back between slices. It is the TWAMM idea, built small and honest on Soroban.

In the testnet run, a pool holding 1,000,000 of each token quoted 166,666 for selling 200,000 at once. The same sale in ten slices, with an arbitrageur buying the cheap side back between slices, received 196,007. Slicing alone does not create that gain, and the tests say so plainly. The gain comes from time and other traders.

Pool contract on testnet: CCFAYLDT2DSIRO6PEABX6HQIUOR6GAPWHAYDDU6XCJCBG75BG2EHQPWV
Long order transaction: https://stellar.expert/explorer/testnet/tx/4b478a16ac1a59c812eeef457afccf8cf8c58d6aa3bad786b16debc60fd8e647
Last slice transaction: https://stellar.expert/explorer/testnet/tx/6ce76bd3d252515551e1ebf32bfd6eb23879fdb173c7e32aab8c464a1caf6287

Tags: Stellar, Soroban, DeFi, TWAMM, AMM, Testnet
