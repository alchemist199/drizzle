//! drizzle: sell a lot, slowly, on a pool that already exists.
//!
//! drizzle does not run its own pool and it does not issue tokens.
//! It sits on top of the Soroswap router. You escrow the full amount
//! here, and each slice is swapped through Soroswap like any other
//! trade. On testnet that means native XLM in, Circle testnet USDC
//! out, through the real Soroswap XLM and USDC pair.
//!
//! Slicing alone does not create a better price. If nobody trades
//! between your slices, ten small sells land in almost the same
//! place as one big sell, minus a little extra in pool fees. The
//! gain comes from time, and from other people trading while you
//! wait. The tests show both sides of that.

#![no_std]

use soroban_sdk::auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation};
use soroban_sdk::{
    contract, contractclient, contracterror, contractimpl, contracttype, token, vec, Address,
    Env, IntoVal, Symbol, Vec,
};

/// The slice of the Soroswap router that drizzle calls. The router
/// pulls the input token from the `to` address, so drizzle passes
/// its own address and forwards the output to the order owner.
#[contractclient(name = "RouterClient")]
pub trait Router {
    fn swap_exact_tokens_for_tokens(
        env: Env,
        amount_in: i128,
        amount_out_min: i128,
        path: Vec<Address>,
        to: Address,
        deadline: u64,
    ) -> Vec<i128>;

    fn router_get_amounts_out(env: Env, amount_in: i128, path: Vec<Address>) -> Vec<i128>;

    fn router_pair_for(env: Env, token_a: Address, token_b: Address) -> Address;
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    OrderNotFound = 4,
    OrderDone = 5,
    TooEarly = 6,
    NotOwner = 7,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub owner: Address,
    pub total: i128,
    pub slice: i128,
    pub slices_left: u32,
    pub interval: u32,
    pub next_ledger: u32,
    pub min_slice_out: i128,
    pub received: i128,
    pub sold: i128,
    pub done: bool,
}

#[contracttype]
enum DataKey {
    Router,
    TokenIn,
    TokenOut,
    NextId,
    Order(u64),
}

fn stored(env: &Env, key: &DataKey) -> Result<Address, Error> {
    env.storage()
        .instance()
        .get(key)
        .ok_or(Error::NotInitialized)
}

#[contract]
pub struct Drizzle;

#[contractimpl]
impl Drizzle {
    /// Point drizzle at a router and a pair of tokens. On testnet
    /// this is the Soroswap router, native XLM, and Circle USDC.
    pub fn initialize(
        env: Env,
        router: Address,
        token_in: Address,
        token_out: Address,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Router) {
            return Err(Error::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::Router, &router);
        env.storage().instance().set(&DataKey::TokenIn, &token_in);
        env.storage()
            .instance()
            .set(&DataKey::TokenOut, &token_out);
        env.storage().instance().set(&DataKey::NextId, &1u64);
        Ok(())
    }

    pub fn config(env: Env) -> Result<(Address, Address, Address), Error> {
        Ok((
            stored(&env, &DataKey::Router)?,
            stored(&env, &DataKey::TokenIn)?,
            stored(&env, &DataKey::TokenOut)?,
        ))
    }

    /// What the pool would pay right now for selling `amount_in`
    /// in one trade. Straight from the router, no local maths.
    pub fn quote(env: Env, amount_in: i128) -> Result<i128, Error> {
        let router = RouterClient::new(&env, &stored(&env, &DataKey::Router)?);
        let path = vec![
            &env,
            stored(&env, &DataKey::TokenIn)?,
            stored(&env, &DataKey::TokenOut)?,
        ];
        let amounts = router.router_get_amounts_out(&amount_in, &path);
        Ok(amounts.get(amounts.len() - 1).unwrap_or(0))
    }

    /// Escrow a long order. It sells `total` in `slices` equal
    /// parts, one part every `interval` ledgers. A slice that
    /// would pay less than `min_slice_out` does not run, the
    /// router rejects it and the order stays open.
    pub fn place_order(
        env: Env,
        owner: Address,
        total: i128,
        slices: u32,
        interval: u32,
        min_slice_out: i128,
    ) -> Result<u64, Error> {
        owner.require_auth();
        if total <= 0 || slices == 0 || total < slices as i128 || min_slice_out < 0 {
            return Err(Error::InvalidAmount);
        }
        let me = env.current_contract_address();
        token::Client::new(&env, &stored(&env, &DataKey::TokenIn)?)
            .transfer(&owner, &me, &total);

        let id: u64 = env.storage().instance().get(&DataKey::NextId).unwrap_or(1);
        let order = Order {
            owner,
            total,
            slice: total / slices as i128,
            slices_left: slices,
            interval,
            next_ledger: env.ledger().sequence(),
            min_slice_out,
            received: 0,
            sold: 0,
            done: false,
        };
        env.storage()
            .persistent()
            .set(&DataKey::Order(id), &order);
        env.storage().instance().set(&DataKey::NextId, &(id + 1));
        Ok(id)
    }

    /// Execute the next slice through Soroswap. Anyone can call
    /// this, the proceeds always go to the order owner.
    pub fn execute(env: Env, id: u64) -> Result<i128, Error> {
        let mut order: Order = env
            .storage()
            .persistent()
            .get(&DataKey::Order(id))
            .ok_or(Error::OrderNotFound)?;
        if order.done {
            return Err(Error::OrderDone);
        }
        if env.ledger().sequence() < order.next_ledger {
            return Err(Error::TooEarly);
        }
        // Last slice takes whatever is left, so rounding never strands funds.
        let amount_in = if order.slices_left == 1 {
            order.total - order.sold
        } else {
            order.slice
        };

        let me = env.current_contract_address();
        let token_in = stored(&env, &DataKey::TokenIn)?;
        let token_out = stored(&env, &DataKey::TokenOut)?;
        let router = RouterClient::new(&env, &stored(&env, &DataKey::Router)?);
        let path = vec![&env, token_in.clone(), token_out.clone()];
        // The router pulls the slice out of this contract and
        // sends it to the pair. Authorise exactly that transfer,
        // nothing wider.
        let pair = router.router_pair_for(&token_in, &token_out);
        env.authorize_as_current_contract(vec![
            &env,
            InvokerContractAuthEntry::Contract(SubContractInvocation {
                context: ContractContext {
                    contract: token_in,
                    fn_name: Symbol::new(&env, "transfer"),
                    args: vec![
                        &env,
                        me.clone().into_val(&env),
                        pair.into_val(&env),
                        amount_in.into_val(&env),
                    ],
                },
                sub_invocations: vec![&env],
            }),
        ]);
        // The router pulls the slice from this contract and pays
        // the output back to this contract. One hour is plenty.
        let deadline = env.ledger().timestamp() + 3600;
        let amounts = router.swap_exact_tokens_for_tokens(
            &amount_in,
            &order.min_slice_out,
            &path,
            &me,
            &deadline,
        );
        let out = amounts.get(amounts.len() - 1).unwrap_or(0);
        token::Client::new(&env, &token_out).transfer(&me, &order.owner, &out);

        order.slices_left -= 1;
        order.sold += amount_in;
        order.received += out;
        order.next_ledger = env.ledger().sequence() + order.interval;
        if order.slices_left == 0 {
            order.done = true;
        }
        env.storage()
            .persistent()
            .set(&DataKey::Order(id), &order);
        Ok(out)
    }

    pub fn cancel(env: Env, owner: Address, id: u64) -> Result<i128, Error> {
        owner.require_auth();
        let mut order: Order = env
            .storage()
            .persistent()
            .get(&DataKey::Order(id))
            .ok_or(Error::OrderNotFound)?;
        if order.owner != owner {
            return Err(Error::NotOwner);
        }
        if order.done {
            return Err(Error::OrderDone);
        }
        let refund = order.total - order.sold;
        order.done = true;
        order.slices_left = 0;
        env.storage()
            .persistent()
            .set(&DataKey::Order(id), &order);
        if refund > 0 {
            let me = env.current_contract_address();
            token::Client::new(&env, &stored(&env, &DataKey::TokenIn)?)
                .transfer(&me, &owner, &refund);
        }
        Ok(refund)
    }

    pub fn order(env: Env, id: u64) -> Result<Order, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Order(id))
            .ok_or(Error::OrderNotFound)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Ledger};
    use soroban_sdk::token::StellarAssetClient;

    // A stand-in router for tests only. It prices like a constant
    // product pool with a 0.3 percent fee, the way Soroswap does,
    // and it pulls the input from the `to` address, the way the
    // real router does. Nothing here ships. On testnet drizzle
    // calls the real Soroswap router.
    #[contract]
    pub struct FakeRouter;

    #[contracttype]
    enum FakeKey {
        TokenIn,
        TokenOut,
    }

    fn fake_out(env: &Env, amount_in: i128) -> i128 {
        let me = env.current_contract_address();
        let token_in: Address = env.storage().instance().get(&FakeKey::TokenIn).unwrap();
        let token_out: Address = env.storage().instance().get(&FakeKey::TokenOut).unwrap();
        let reserve_in = token::Client::new(env, &token_in).balance(&me);
        let reserve_out = token::Client::new(env, &token_out).balance(&me);
        let with_fee = amount_in * 997;
        reserve_out * with_fee / (reserve_in * 1000 + with_fee)
    }

    #[contractimpl]
    impl FakeRouter {
        pub fn initialize(env: Env, token_in: Address, token_out: Address) {
            env.storage().instance().set(&FakeKey::TokenIn, &token_in);
            env.storage().instance().set(&FakeKey::TokenOut, &token_out);
        }

        pub fn router_pair_for(env: Env, _token_a: Address, _token_b: Address) -> Address {
            env.current_contract_address()
        }

        pub fn router_get_amounts_out(
            env: Env,
            amount_in: i128,
            _path: Vec<Address>,
        ) -> Vec<i128> {
            vec![&env, amount_in, fake_out(&env, amount_in)]
        }

        pub fn swap_exact_tokens_for_tokens(
            env: Env,
            amount_in: i128,
            amount_out_min: i128,
            path: Vec<Address>,
            to: Address,
            _deadline: u64,
        ) -> Vec<i128> {
            to.require_auth();
            let out = fake_out(&env, amount_in);
            assert!(out >= amount_out_min, "below min out");
            let me = env.current_contract_address();
            token::Client::new(&env, &path.get(0).unwrap())
                .transfer(&to, &me, &amount_in);
            token::Client::new(&env, &path.get(1).unwrap()).transfer(&me, &to, &out);
            vec![&env, amount_in, out]
        }
    }

    struct Setup {
        env: Env,
        drizzle: DrizzleClient<'static>,
        token_in: Address,
        token_out: Address,
        seller: Address,
        arb: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let token_in = env
            .register_stellar_asset_contract_v2(admin.clone())
            .address();
        let token_out = env.register_stellar_asset_contract_v2(admin).address();

        let router_id = env.register(FakeRouter, ());
        let router = FakeRouterClient::new(&env, &router_id);
        router.initialize(&token_in, &token_out);
        // Pool side, 1,000,000 of each, price starts at 1 to 1.
        StellarAssetClient::new(&env, &token_in).mint(&router_id, &1_000_000);
        StellarAssetClient::new(&env, &token_out).mint(&router_id, &1_000_000);

        let drizzle_id = env.register(Drizzle, ());
        let drizzle = DrizzleClient::new(&env, &drizzle_id);
        drizzle.initialize(&router_id, &token_in, &token_out);

        let seller = Address::generate(&env);
        let arb = Address::generate(&env);
        StellarAssetClient::new(&env, &token_in).mint(&seller, &500_000);
        StellarAssetClient::new(&env, &token_out).mint(&arb, &2_000_000);
        Setup {
            env,
            drizzle,
            token_in,
            token_out,
            seller,
            arb,
        }
    }

    #[test]
    fn quote_comes_from_the_router() {
        let s = setup();
        // Selling 200,000 at once into a 1,000,000 pool pays far
        // less than 200,000 back. That gap is the whole problem.
        let out = s.drizzle.quote(&200_000);
        assert!(out < 170_000);
        assert!(out > 160_000);
    }

    #[test]
    fn slices_alone_do_not_beat_one_big_swap() {
        let s = setup();
        // Honest check. With nobody trading in between, ten slices
        // land in almost the same place as one big swap.
        let once = s.drizzle.quote(&200_000);
        let id = s.drizzle.place_order(&s.seller, &200_000, &10, &1, &0);
        for _ in 0..10 {
            s.env.ledger().with_mut(|l| l.sequence_number += 1);
            s.drizzle.execute(&id);
        }
        let order = s.drizzle.order(&id);
        assert!(order.done);
        assert!(order.received <= once + 10);
        assert!(order.received >= once - 1_000);
        assert_eq!(
            token::Client::new(&s.env, &s.token_out).balance(&s.seller),
            order.received
        );
    }

    #[test]
    fn slices_win_when_the_market_pushes_back() {
        let s = setup();
        let once = s.drizzle.quote(&200_000);
        let router_id = s.drizzle.config().0;
        let router = FakeRouterClient::new(&s.env, &router_id);
        let id = s.drizzle.place_order(&s.seller, &200_000, &10, &1, &0);
        for _ in 0..10 {
            s.env.ledger().with_mut(|l| l.sequence_number += 1);
            let out = s.drizzle.execute(&id);
            // An arbitrageur sells most of that back the other way,
            // the way a real market pushes the price home.
            let path = vec![&s.env, s.token_out.clone(), s.token_in.clone()];
            router.swap_exact_tokens_for_tokens(
                &(out * 99 / 100),
                &0,
                &path,
                &s.arb,
                &u64::MAX,
            );
        }
        let order = s.drizzle.order(&id);
        assert!(order.done);
        assert!(order.received > once + 20_000);
    }

    #[test]
    fn execute_waits_for_the_interval() {
        let s = setup();
        let id = s.drizzle.place_order(&s.seller, &100_000, &5, &10, &0);
        s.drizzle.execute(&id);
        assert!(s.drizzle.try_execute(&id).is_err());
        s.env.ledger().with_mut(|l| l.sequence_number += 10);
        s.drizzle.execute(&id);
    }

    #[test]
    fn a_slice_below_the_floor_does_not_run() {
        let s = setup();
        // Floor set absurdly high, the router rejects the slice
        // and the escrow stays where it is.
        let id = s
            .drizzle
            .place_order(&s.seller, &100_000, &5, &1, &1_000_000);
        assert!(s.drizzle.try_execute(&id).is_err());
        let order = s.drizzle.order(&id);
        assert_eq!(order.sold, 0);
        assert!(!order.done);
    }

    #[test]
    fn cancel_refunds_what_is_left() {
        let s = setup();
        let before = token::Client::new(&s.env, &s.token_in).balance(&s.seller);
        let id = s.drizzle.place_order(&s.seller, &100_000, &5, &1, &0);
        s.drizzle.execute(&id);
        let refund = s.drizzle.cancel(&s.seller, &id);
        assert_eq!(refund, 80_000);
        assert_eq!(
            token::Client::new(&s.env, &s.token_in).balance(&s.seller),
            before - 20_000
        );
        assert!(s.drizzle.try_execute(&id).is_err());
    }

    #[test]
    fn only_the_owner_can_cancel() {
        let s = setup();
        let id = s.drizzle.place_order(&s.seller, &100_000, &5, &1, &0);
        assert!(s.drizzle.try_cancel(&s.arb, &id).is_err());
    }
}
