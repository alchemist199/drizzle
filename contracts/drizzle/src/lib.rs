//! drizzle: a small pool plus long orders that sell in slices.
//!
//! Selling a lot at once into a constant product pool moves the price
//! against you. A long order here escrows the full amount, then anyone
//! can execute one small slice per interval. The slices trade against
//! the same pool, so the gain only shows up when other flow has time
//! to push the price back between slices. That is the honest version
//! of the idea, and the tests show both sides of it.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, token, Address, Env,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    EmptyPool = 4,
    Slippage = 5,
    OrderNotFound = 6,
    OrderDone = 7,
    TooEarly = 8,
    NotOwner = 9,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub owner: Address,
    pub sell_a: bool,
    pub total: i128,
    pub slice: i128,
    pub slices_left: u32,
    pub interval: u32,
    pub next_ledger: u32,
    pub received: i128,
    pub sold: i128,
    pub done: bool,
}

#[contracttype]
enum DataKey {
    TokenA,
    TokenB,
    ReserveA,
    ReserveB,
    NextId,
    Order(u64),
}

fn get_i128(env: &Env, key: &DataKey) -> i128 {
    env.storage().instance().get(key).unwrap_or(0)
}

fn token_a(env: &Env) -> Result<Address, Error> {
    env.storage()
        .instance()
        .get(&DataKey::TokenA)
        .ok_or(Error::NotInitialized)
}

fn token_b(env: &Env) -> Result<Address, Error> {
    env.storage()
        .instance()
        .get(&DataKey::TokenB)
        .ok_or(Error::NotInitialized)
}

/// Constant product output for selling `amount_in` of one side.
fn quote_out(reserve_in: i128, reserve_out: i128, amount_in: i128) -> i128 {
    if reserve_in <= 0 || reserve_out <= 0 || amount_in <= 0 {
        return 0;
    }
    reserve_out * amount_in / (reserve_in + amount_in)
}

#[contract]
pub struct Drizzle;

#[contractimpl]
impl Drizzle {
    pub fn initialize(env: Env, token_a: Address, token_b: Address) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::TokenA) {
            return Err(Error::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::TokenA, &token_a);
        env.storage().instance().set(&DataKey::TokenB, &token_b);
        env.storage().instance().set(&DataKey::ReserveA, &0i128);
        env.storage().instance().set(&DataKey::ReserveB, &0i128);
        env.storage().instance().set(&DataKey::NextId, &1u64);
        Ok(())
    }

    pub fn add_liquidity(
        env: Env,
        from: Address,
        amount_a: i128,
        amount_b: i128,
    ) -> Result<(), Error> {
        from.require_auth();
        if amount_a <= 0 || amount_b <= 0 {
            return Err(Error::InvalidAmount);
        }
        let me = env.current_contract_address();
        token::Client::new(&env, &token_a(&env)?).transfer(&from, &me, &amount_a);
        token::Client::new(&env, &token_b(&env)?).transfer(&from, &me, &amount_b);
        env.storage().instance().set(
            &DataKey::ReserveA,
            &(get_i128(&env, &DataKey::ReserveA) + amount_a),
        );
        env.storage().instance().set(
            &DataKey::ReserveB,
            &(get_i128(&env, &DataKey::ReserveB) + amount_b),
        );
        Ok(())
    }

    pub fn reserves(env: Env) -> (i128, i128) {
        (
            get_i128(&env, &DataKey::ReserveA),
            get_i128(&env, &DataKey::ReserveB),
        )
    }

    pub fn quote(env: Env, sell_a: bool, amount_in: i128) -> i128 {
        let (ra, rb) = Self::reserves(env);
        if sell_a {
            quote_out(ra, rb, amount_in)
        } else {
            quote_out(rb, ra, amount_in)
        }
    }

    /// Sell everything in one go. This is the expensive way.
    pub fn swap(
        env: Env,
        from: Address,
        sell_a: bool,
        amount_in: i128,
        min_out: i128,
    ) -> Result<i128, Error> {
        from.require_auth();
        if amount_in <= 0 {
            return Err(Error::InvalidAmount);
        }
        let out = Self::quote(env.clone(), sell_a, amount_in);
        if out <= 0 {
            return Err(Error::EmptyPool);
        }
        if out < min_out {
            return Err(Error::Slippage);
        }
        let me = env.current_contract_address();
        let (token_in, token_out) = if sell_a {
            (token_a(&env)?, token_b(&env)?)
        } else {
            (token_b(&env)?, token_a(&env)?)
        };
        token::Client::new(&env, &token_in).transfer(&from, &me, &amount_in);
        Self::apply_trade(&env, sell_a, amount_in, out);
        token::Client::new(&env, &token_out).transfer(&me, &from, &out);
        Ok(out)
    }

    /// Escrow a long order. It sells `total` in `slices` equal parts,
    /// one part every `interval` ledgers.
    pub fn place_order(
        env: Env,
        owner: Address,
        sell_a: bool,
        total: i128,
        slices: u32,
        interval: u32,
    ) -> Result<u64, Error> {
        owner.require_auth();
        if total <= 0 || slices == 0 || total < slices as i128 {
            return Err(Error::InvalidAmount);
        }
        let me = env.current_contract_address();
        let token_in = if sell_a { token_a(&env)? } else { token_b(&env)? };
        token::Client::new(&env, &token_in).transfer(&owner, &me, &total);

        let id: u64 = env.storage().instance().get(&DataKey::NextId).unwrap_or(1);
        let order = Order {
            owner,
            sell_a,
            total,
            slice: total / slices as i128,
            slices_left: slices,
            interval,
            next_ledger: env.ledger().sequence(),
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

    /// Execute the next slice. Anyone can call this, the proceeds
    /// always go to the order owner.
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
        let out = Self::quote(env.clone(), order.sell_a, amount_in);
        if out <= 0 {
            return Err(Error::EmptyPool);
        }
        Self::apply_trade(&env, order.sell_a, amount_in, out);
        let me = env.current_contract_address();
        let token_out = if order.sell_a {
            token_b(&env)?
        } else {
            token_a(&env)?
        };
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
            let token_in = if order.sell_a {
                token_a(&env)?
            } else {
                token_b(&env)?
            };
            token::Client::new(&env, &token_in).transfer(&me, &owner, &refund);
        }
        Ok(refund)
    }

    pub fn order(env: Env, id: u64) -> Result<Order, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Order(id))
            .ok_or(Error::OrderNotFound)
    }

    fn apply_trade(env: &Env, sell_a: bool, amount_in: i128, out: i128) {
        let ra = get_i128(env, &DataKey::ReserveA);
        let rb = get_i128(env, &DataKey::ReserveB);
        let (ra, rb) = if sell_a {
            (ra + amount_in, rb - out)
        } else {
            (ra - out, rb + amount_in)
        };
        env.storage().instance().set(&DataKey::ReserveA, &ra);
        env.storage().instance().set(&DataKey::ReserveB, &rb);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use mock_token::{MockToken, MockTokenClient};
    use soroban_sdk::testutils::{Address as _, Ledger};
    use soroban_sdk::String;

    struct Setup {
        env: Env,
        pool: DrizzleClient<'static>,
        token_a: MockTokenClient<'static>,
        token_b: MockTokenClient<'static>,
        lp: Address,
        seller: Address,
        arb: Address,
    }

    fn setup() -> Setup {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let a_id = env.register(MockToken, ());
        let b_id = env.register(MockToken, ());
        let token_a = MockTokenClient::new(&env, &a_id);
        let token_b = MockTokenClient::new(&env, &b_id);
        token_a.initialize(
            &admin,
            &7,
            &String::from_str(&env, "Token A"),
            &String::from_str(&env, "TKA"),
        );
        token_b.initialize(
            &admin,
            &7,
            &String::from_str(&env, "Token B"),
            &String::from_str(&env, "TKB"),
        );
        let pool_id = env.register(Drizzle, ());
        let pool = DrizzleClient::new(&env, &pool_id);
        pool.initialize(&a_id, &b_id);

        let lp = Address::generate(&env);
        let seller = Address::generate(&env);
        let arb = Address::generate(&env);
        token_a.mint(&lp, &2_000_000);
        token_b.mint(&lp, &2_000_000);
        token_a.mint(&seller, &500_000);
        token_b.mint(&arb, &2_000_000);
        pool.add_liquidity(&lp, &1_000_000, &1_000_000);
        Setup {
            env,
            pool,
            token_a,
            token_b,
            lp,
            seller,
            arb,
        }
    }

    #[test]
    fn selling_at_once_moves_the_price() {
        let s = setup();
        // Pool starts 1 to 1. Selling 200k at once should get far
        // less than 200k back.
        let out = s.pool.swap(&s.seller, &true, &200_000, &0);
        assert_eq!(out, 166_666);
        assert_eq!(s.token_b.balance(&s.seller), 166_666);
    }

    #[test]
    fn slices_alone_do_not_beat_one_big_swap() {
        let s = setup();
        // Honest check. With nobody trading in between, ten slices
        // land in almost the same place as one big swap.
        let id = s.pool.place_order(&s.seller, &true, &200_000, &10, &1);
        for _ in 0..10 {
            s.env.ledger().with_mut(|l| l.sequence_number += 1);
            s.pool.execute(&id);
        }
        let order = s.pool.order(&id);
        assert!(order.done);
        assert!(order.received <= 166_666 + 10);
        assert!(order.received >= 166_666 - 10);
    }

    #[test]
    fn slices_win_when_the_market_pushes_back() {
        let s = setup();
        // Same order, but after each slice an arbitrageur buys the
        // cheap side back toward 1 to 1, the way a real market does.
        let id = s.pool.place_order(&s.seller, &true, &200_000, &10, &1);
        for _ in 0..10 {
            s.env.ledger().with_mut(|l| l.sequence_number += 1);
            s.pool.execute(&id);
            let (ra, rb) = s.pool.reserves();
            if ra > rb {
                // Buy A back with B until reserves are even again.
                let need = (ra - rb) / 2;
                let cost = rb * need / (ra - need) + 1;
                s.pool.swap(&s.arb, &false, &cost, &0);
            }
        }
        let order = s.pool.order(&id);
        assert!(order.done);
        // Well above the 166,666 from selling at once.
        assert!(order.received > 190_000);
    }

    #[test]
    fn execute_waits_for_the_interval() {
        let s = setup();
        let id = s.pool.place_order(&s.seller, &true, &100_000, &5, &10);
        s.pool.execute(&id);
        let err = s.pool.try_execute(&id);
        assert!(err.is_err());
        s.env.ledger().with_mut(|l| l.sequence_number += 10);
        s.pool.execute(&id);
    }

    #[test]
    fn cancel_refunds_what_is_left() {
        let s = setup();
        let before = s.token_a.balance(&s.seller);
        let id = s.pool.place_order(&s.seller, &true, &100_000, &5, &1);
        s.pool.execute(&id);
        let refund = s.pool.cancel(&s.seller, &id);
        assert_eq!(refund, 80_000);
        assert_eq!(s.token_a.balance(&s.seller), before - 20_000);
        assert!(s.pool.try_execute(&id).is_err());
    }

    #[test]
    fn only_the_owner_can_cancel() {
        let s = setup();
        let id = s.pool.place_order(&s.seller, &true, &100_000, &5, &1);
        assert!(s.pool.try_cancel(&s.lp, &id).is_err());
    }
}
