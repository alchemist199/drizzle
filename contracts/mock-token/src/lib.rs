//! Mock SEP-41 style token. Testnet demo only.
//!
//! This is NOT a production token: the admin can mint without limit and
//! there is no freeze, clawback, or issuer logic. It exists so the RFQ
//! contract can be exercised end to end on testnet with two distinct
//! assets, the same way it would talk to a Stellar Asset Contract or
//! any other SEP-41 token through `soroban_sdk::token::Client`.

#![no_std]

use soroban_sdk::{contract, contracterror, contractimpl, contracttype, Address, Env, String};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    InsufficientBalance = 4,
    InsufficientAllowance = 5,
    AllowanceExpired = 6,
}

#[contracttype]
#[derive(Clone)]
pub struct AllowanceData {
    pub amount: i128,
    pub expiration_ledger: u32,
}

#[contracttype]
enum DataKey {
    Admin,
    Decimals,
    Name,
    Symbol,
    Balance(Address),
    Allowance(Address, Address),
}

const TTL_THRESHOLD: u32 = 100_000;
const TTL_EXTEND_TO: u32 = 500_000;

fn read_balance(env: &Env, id: &Address) -> i128 {
    let key = DataKey::Balance(id.clone());
    let balance: i128 = env.storage().persistent().get(&key).unwrap_or(0);
    if balance != 0 {
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
    balance
}

fn write_balance(env: &Env, id: &Address, amount: i128) {
    let key = DataKey::Balance(id.clone());
    env.storage().persistent().set(&key, &amount);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn read_allowance(env: &Env, from: &Address, spender: &Address) -> AllowanceData {
    let key = DataKey::Allowance(from.clone(), spender.clone());
    env.storage()
        .persistent()
        .get(&key)
        .unwrap_or(AllowanceData {
            amount: 0,
            expiration_ledger: 0,
        })
}

fn write_allowance(env: &Env, from: &Address, spender: &Address, data: &AllowanceData) {
    let key = DataKey::Allowance(from.clone(), spender.clone());
    env.storage().persistent().set(&key, data);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn spend_balance(env: &Env, from: &Address, amount: i128) {
    let balance = read_balance(env, from);
    if balance < amount {
        panic_with(env, Error::InsufficientBalance);
    }
    write_balance(env, from, balance - amount);
}

fn receive_balance(env: &Env, to: &Address, amount: i128) {
    let balance = read_balance(env, to);
    write_balance(env, to, balance + amount);
}

fn panic_with(env: &Env, error: Error) -> ! {
    soroban_sdk::panic_with_error!(env, error)
}

#[contract]
pub struct MockToken;

#[contractimpl]
impl MockToken {
    pub fn initialize(env: Env, admin: Address, decimals: u32, name: String, symbol: String) {
        if env.storage().instance().has(&DataKey::Admin) {
            panic_with(&env, Error::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Decimals, &decimals);
        env.storage().instance().set(&DataKey::Name, &name);
        env.storage().instance().set(&DataKey::Symbol, &symbol);
    }

    pub fn mint(env: Env, to: Address, amount: i128) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .unwrap_or_else(|| panic_with(&env, Error::NotInitialized));
        admin.require_auth();
        if amount <= 0 {
            panic_with(&env, Error::InvalidAmount);
        }
        receive_balance(&env, &to, amount);
    }

    pub fn balance(env: Env, id: Address) -> i128 {
        read_balance(&env, &id)
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        from.require_auth();
        if amount <= 0 {
            panic_with(&env, Error::InvalidAmount);
        }
        spend_balance(&env, &from, amount);
        receive_balance(&env, &to, amount);
    }

    pub fn approve(
        env: Env,
        from: Address,
        spender: Address,
        amount: i128,
        expiration_ledger: u32,
    ) {
        from.require_auth();
        if amount < 0 {
            panic_with(&env, Error::InvalidAmount);
        }
        if amount > 0 && expiration_ledger < env.ledger().sequence() {
            panic_with(&env, Error::AllowanceExpired);
        }
        write_allowance(
            &env,
            &from,
            &spender,
            &AllowanceData {
                amount,
                expiration_ledger,
            },
        );
    }

    pub fn allowance(env: Env, from: Address, spender: Address) -> i128 {
        let data = read_allowance(&env, &from, &spender);
        if data.expiration_ledger < env.ledger().sequence() {
            0
        } else {
            data.amount
        }
    }

    pub fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128) {
        spender.require_auth();
        if amount <= 0 {
            panic_with(&env, Error::InvalidAmount);
        }
        let mut data = read_allowance(&env, &from, &spender);
        if data.expiration_ledger < env.ledger().sequence() {
            panic_with(&env, Error::AllowanceExpired);
        }
        if data.amount < amount {
            panic_with(&env, Error::InsufficientAllowance);
        }
        data.amount -= amount;
        write_allowance(&env, &from, &spender, &data);
        spend_balance(&env, &from, amount);
        receive_balance(&env, &to, amount);
    }

    pub fn decimals(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::Decimals)
            .unwrap_or(7)
    }

    pub fn name(env: Env) -> String {
        env.storage()
            .instance()
            .get(&DataKey::Name)
            .unwrap_or_else(|| String::from_str(&env, "Mock Token"))
    }

    pub fn symbol(env: Env) -> String {
        env.storage()
            .instance()
            .get(&DataKey::Symbol)
            .unwrap_or_else(|| String::from_str(&env, "MOCK"))
    }
}
