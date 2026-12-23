// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The money store against a real MySQL: the four tables `Initialise` makes, the
//! money it moves, and the bounds it refuses through.
//!
//! # When these run
//!
//! Every test here reads the same two environment variables and returns without
//! asserting when either is missing, so a plain `cargo test` stays green and
//! says what it did not run:
//!
//! - `FERROAN_MYSQL_URL` — a sqlx URL naming the server and the database, the
//!   variable the other MySQL cross-reads use;
//! - `FERROAN_MONEY_MYSQL_CROSS=1` — the acknowledgement that the database is
//!   one this lane owns.
//!
//! That acknowledgement is not ceremony. [`MoneyStore::open`] runs
//! [`crate::migrate::initialise`], which `CREATE`s the four tables where they
//! are missing and `ALTER`s them where they are at an older revision, and the
//! tests then write rows and run two statements that are table-wide by the pin's
//! design — [`MoneyStore::set_trans_expired`], `SetTransExpired` 1404, and
//! [`MoneyStore::delete_total_sales_table`], `deleteTotalSalesTable` 1222.
//! `balances`, `transactions`, `userinfo` and `totalsales` are names another
//! store could equally be using, so pointing these at a shared database is how
//! one lane's money test erases another's. `cargo xtask money cross` starts the
//! container these run against, removes it with its volumes, and sets the
//! variable itself.
//!
//! The database must also be one the store has not created before: the revision
//! fields below are measured on a fresh install, and a second run against a
//! migrated database finds the tables at their final revisions instead. A fresh
//! container per run is what makes that hold.
//!
//! # What is owned, and what is cleaned
//!
//! Every id the tests write comes from two fixed prefixes: [`FAMILY`] for
//! `balances.user`, `userinfo.user` and `totalsales.user`, and [`TRANS_FAMILY`]
//! for `transactions.UUID`. [`cleanup`] deletes exactly those rows before and
//! after each test, and nothing else in the database is touched by it: no
//! `DROP`, no `TRUNCATE`, and no statement without a `WHERE` on one of the two
//! prefixes. The oracle writes the same two families, so the two sides read and
//! write the same rows and neither reaches the other's.
//!
//! # What is measured here, and what is measured by the oracle
//!
//! The brief for this item asks that two concurrent transfers from one balance
//! be a test, and that is
//! [`two_concurrent_withdrawals_from_one_balance_cannot_make_money`]. What it
//! measures is Ferroan's own statement, which carries `AND balance >= ?`
//! that the pin's does not; the pin's behaviour on the same contention — both
//! debits landing and the balance going negative — is measured by
//! `tools/money-store-oracle` running the pin's `MySQLMoneyManager` over the
//! same case and recording it in `fixtures/money-store/`. Reproducing the pin's
//! hole here would prove only that this crate can produce a negative number.
//!
//! # No `unwrap`, no `expect`, no `panic`
//!
//! The workspace denies all three lints, and a probe on this crate showed they
//! fire in `#[cfg(test)]` code as they do everywhere else. So every test here
//! returns `Result<(), StoreError>` and libtest prints the `Err`, and the two
//! helpers that have to answer for a value use `let … else` rather than either.

use sqlx::Row;
use sqlx::mysql::MySqlPool;
use tokio::sync::{Mutex, OnceCell};
use uuid::Uuid;

use crate::MoneyStore;
use crate::error::StoreError;
use crate::schema;
use crate::types::{
    ABSENT_BALANCE, AvatarType, Balance, SYSTEM_BALANCE, SYSTEM_ID, Status, TransactionData,
    UNREADABLE_BALANCE, UUID_ZERO, UserInfo,
};

/// The sqlx URL of the server these tests run against.
const URL_ENV: &str = "FERROAN_MYSQL_URL";

/// The acknowledgement that the database is this lane's own.
const CROSS_ENV: &str = "FERROAN_MONEY_MYSQL_CROSS";

/// The `balances.user`, `userinfo.user` and `totalsales.user` ids these tests
/// own: twenty-four characters of the UUID's own prefix and a twelve-digit case
/// number, so an id is thirty-six characters and a UUID.
///
/// The oracle writes the same family.
/// [`the_owned_families_are_uuids_of_thirty_six_characters`] is what catches a
/// change to either.
const FAMILY: &str = "38a00000-0000-4000-8000-";

/// The `transactions.UUID` ids these tests own, on the same rule.
const TRANS_FAMILY: &str = "38b00000-0000-4000-8000-";

/// How many withdrawals race one balance.
const RACERS: u32 = 4;

/// What the sender starts with, and what each racer withdraws. Two of four land
/// and 500 is left, so a statement that read a snapshot would let a third
/// through and one that read nothing would let none.
const BALANCE: i32 = 2500;
const AMOUNT: i32 = 1000;

/// How many of [`RACERS`] withdrawals the balance admits.
const LANDED: i32 = 2;

/// A timestamp every case in this module shares, so a range read is exact.
const TIME: i32 = 1_700_000_000;

/// The one store every test in this module shares.
///
/// `Initialise` runs once for the whole process: four threads racing to `CREATE`
/// the same missing table would have three of them fail on a table that exists,
/// and the two revision fields they would each read back are the same.
static STORE: OnceCell<Result<MoneyStore, String>> = OnceCell::const_new();

/// Held for the whole of each test, so no two run at once.
///
/// The tests share one database and one set of four tables, and two of them
/// write rows another would read: `SetTransExpired` 1404 is table-wide and
/// `deleteTotalSalesTable` 1222 empties the whole table, so one test's transfer
/// can expire or erase another's. The bounds test holds the same lock because
/// the `ferroan_diag` counters are process-global, as
/// `crates/ferroan-services/src/profiles/mysql_tests.rs` records for its own.
static SERIAL: Mutex<()> = Mutex::const_new(());

/// The gate every test reads first, or `None` when it must not run.
fn gate() -> Option<()> {
    if std::env::var(CROSS_ENV).ok().as_deref() != Some("1") {
        eprintln!("{CROSS_ENV} is not 1; the money store MySQL tests were not run");
        return None;
    }
    let Ok(url) = std::env::var(URL_ENV) else {
        eprintln!("{URL_ENV} is unset; the money store MySQL tests were not run");
        return None;
    };
    if url.is_empty() {
        eprintln!("{URL_ENV} is empty; the money store MySQL tests were not run");
        return None;
    }
    Some(())
}

/// Open the store, once per process.
///
/// The failure text is whatever `ferroan_db` and this crate report, and both
/// keep the connection string's userinfo out of a driver message; nothing here
/// prints the URL itself. `StoreError` is not `Clone`, so the cell holds the
/// text and this turns it back into an `Input`.
async fn store() -> Result<&'static MoneyStore, StoreError> {
    STORE
        .get_or_init(open)
        .await
        .as_ref()
        .map_err(|text| StoreError::Input(text.clone()))
}

async fn open() -> Result<MoneyStore, String> {
    let url = std::env::var(URL_ENV)
        .map_err(|_| format!("{URL_ENV} is unset; the store has no server"))?;
    let pool = ferroan_db::Pool::connect_sqlx_url(&url)
        .await
        .map_err(|error| error.to_string())?;
    MoneyStore::from_pool(pool)
        .await
        .map_err(|error| error.to_string())
}

/// The text of the user id for case `n`: thirty-six characters, a UUID.
fn user_text(n: u32) -> String {
    format!("{FAMILY}{n:012x}")
}

/// The `transactions.UUID` for case `n`, built from bytes rather than parsed, so
/// this and [`trans_text`] cannot disagree about what one case number spells.
fn trans_id(n: u32) -> Uuid {
    let mut raw = [
        0x38, 0xb0, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00,
    ];
    // The last group is twelve hex digits, so the case number takes the low six
    // bytes of the `u64` and the two high ones stay zero — which is what makes
    // [`trans_text`]'s `{n:012x}` the same spelling.
    raw[10..].copy_from_slice(&u64::from(n).to_be_bytes()[2..]);
    Uuid::from_bytes(raw)
}

/// The text of the transaction id for case `n`.
fn trans_text(n: u32) -> String {
    format!("{TRANS_FAMILY}{n:012x}")
}

/// Delete every row the two families hold.
///
/// The table names are [`schema`]'s constants and the column names are literals
/// in the array below, so nothing interpolated into the statement comes from
/// outside; the one bound value is a prefix and its wildcard.
async fn cleanup(pool: &MySqlPool) -> Result<(), StoreError> {
    for (table, column) in [
        (schema::BALANCES, "user"),
        (schema::USER_INFO, "user"),
        (schema::TOTAL_SALES, "user"),
    ] {
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE {column} LIKE ?;",
            table = table
        ))
        .bind(format!("{FAMILY}%"))
        .execute(pool)
        .await?;
    }
    sqlx::query(&format!(
        "DELETE FROM {table} WHERE UUID LIKE ?;",
        table = schema::TRANSACTIONS
    ))
    .bind(format!("{TRANS_FAMILY}%"))
    .execute(pool)
    .await?;
    Ok(())
}

/// The `balances` family's sum and row count.
///
/// The sum is cast because `SUM` of an integer column is a `DECIMAL`, which
/// sqlx cannot decode without a decimal dependency the workspace does not carry;
/// the cast changes no value, as `crates/ferroan-money/src/totalsales.rs`
/// records for the same aggregate. `COUNT(*)` needs no cast: it arrives as a
/// signed `LONGLONG`, which `crates/ferroan-scene/src/persist_mysql.rs` 238
/// already reads as an `i64` over MySQL.
async fn balance_family(pool: &MySqlPool) -> Result<(i64, i64), StoreError> {
    let row = sqlx::query(&format!(
        "SELECT CAST(SUM(balance) AS SIGNED), COUNT(*) FROM {table} WHERE user LIKE ?;",
        table = schema::BALANCES
    ))
    .bind(format!("{FAMILY}%"))
    .fetch_one(pool)
    .await?;
    let sum: Option<i64> = row.try_get(0)?;
    let count: i64 = row.try_get(1)?;
    Ok((sum.unwrap_or(0), count))
}

/// How many of the family's transaction rows carry a debit that landed.
///
/// `addTransaction` binds `-1` for `senderBalance` whatever the balance was
/// (1366), so a row holding anything else is a row `withdrawMoney` reached.
async fn debits_landed(pool: &MySqlPool) -> Result<i64, StoreError> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM {table} WHERE UUID LIKE ? AND senderBalance <> -1;",
        table = schema::TRANSACTIONS
    ))
    .bind(format!("{TRANS_FAMILY}%"))
    .fetch_one(pool)
    .await?)
}

/// How many rows the `transactions` family holds.
async fn transactions_held(pool: &MySqlPool) -> Result<i64, StoreError> {
    Ok(sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM {table} WHERE UUID LIKE ?;",
        table = schema::TRANSACTIONS
    ))
    .bind(format!("{TRANS_FAMILY}%"))
    .fetch_one(pool)
    .await?)
}

/// The `senderBalance` and `status` of one transaction row, read raw.
async fn row_state(pool: &MySqlPool, trans_uuid: Uuid) -> Result<Option<(i64, i64)>, StoreError> {
    let row = sqlx::query(&format!(
        "SELECT senderBalance, status FROM {table} WHERE UUID = ?;",
        table = schema::TRANSACTIONS
    ))
    .bind(trans_uuid.to_string())
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some((row.try_get(0)?, row.try_get(1)?)))
}

/// One `totalsales` row by its group, or `None`.
async fn sale_row(
    pool: &MySqlPool,
    user: &str,
    object_uuid: &str,
    r#type: i32,
) -> Result<Option<(i64, i64, i64)>, StoreError> {
    let row = sqlx::query(&format!(
        "SELECT TotalCount, TotalAmount, time FROM {table} \
         WHERE user = ? AND objectUUID = ? AND type = ?;",
        table = schema::TOTAL_SALES
    ))
    .bind(user)
    .bind(object_uuid)
    .bind(r#type)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some((row.try_get(0)?, row.try_get(1)?, row.try_get(2)?)))
}

/// How many times `id` has refused, read out of `ferroan_diag`'s own metrics.
///
/// The same reader `crates/ferroan-services/src/profiles/tests.rs` uses. The
/// counter is the only unconditional witness that a bound reported before it
/// refused, which is what AGENTS.md section 6 asks for: `ferroan_diag` throttles
/// its *ring* line to one per id per `RATE_INTERVAL`, and `tests.rs` in this same
/// process refuses `money.uuid-chars` offline, so by the time a gated test runs
/// the ring line for that id may already have been taken. The counter cannot be.
fn refuse_count(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// One bound: the call must refuse, name what crossed it, and report under `id`.
///
/// Every call in [`every_bound_refuses_and_leaves_a_readout`] answers
/// `Result<bool, StoreError>`, so the six sites share this one body and none of
/// them can be read as having passed by returning a value. `fragment` is the
/// text the refusal must carry, checked here rather than at each site because a
/// bound that reported without saying what it measured is not the readout
/// AGENTS.md section 6 is about.
async fn refused(
    id: &'static str,
    fragment: &str,
    call: impl std::future::Future<Output = Result<bool, StoreError>>,
) -> Result<(), StoreError> {
    let before = refuse_count(id);
    let error = match call.await {
        Ok(value) => {
            let _ = value;
            return Err(StoreError::Input(format!(
                "{id} accepted the value instead of refusing it"
            )));
        }
        Err(error) => error,
    };
    assert!(
        matches!(error, StoreError::Input(_)),
        "{id} refused with {error:?}"
    );
    assert!(
        error.to_string().contains(fragment),
        "{id} refused without naming what crossed it: {error}"
    );
    assert_eq!(
        refuse_count(id),
        before + 1,
        "{id} refused without reporting"
    );
    Ok(())
}

/// A `TransactionData` for case `n`, pending, from user 1 to user 2 at `time`.
///
/// Both balance columns are `-1`, not the `0` of [`TransactionData::default`]:
/// `addTransaction` binds `-1` for them whatever the balances were (1366–1367),
/// so that is what reads back, and a test that expected `0` there would be
/// testing this file rather than the store.
fn pending(n: u32, amount: i32, time: i32) -> TransactionData {
    TransactionData {
        trans_uuid: trans_id(n),
        sender: user_text(1),
        receiver: user_text(2),
        amount,
        sender_balance: ABSENT_BALANCE,
        receiver_balance: ABSENT_BALANCE,
        time,
        status: Status::Pending.as_i32(),
        secure_code: format!("secure-{n:012x}"),
        ..TransactionData::default()
    }
}

/// A `UserInfo` for case `n`, with the three columns a fresh install does not
/// write set to values that would show if they were.
fn user_info(n: u32) -> UserInfo {
    UserInfo {
        user_id: user_text(n),
        sim_ip: format!("127.0.0.{n}"),
        avatar: format!("Avatar{n:012x}"),
        // A hash stand-in and not a password, and thirty-six characters because
        // `userinfo.pass` is `varchar(36)`. Nothing in this module prints one,
        // and a bound's readout names a column and a width, never a value.
        psw_hash: format!("{n:036x}"),
        r#type: 8,
        class: 3,
        server_url: "http://127.0.0.1:9000/".to_owned(),
    }
}

/// One transaction row, or an error saying the pin answered an object.
async fn fetched(store: &MoneyStore, trans: Uuid) -> Result<TransactionData, StoreError> {
    store
        .fetch_transaction(trans)
        .await?
        .ok_or_else(|| StoreError::Input(format!("{trans} has no row to read back")))
}

/// One user row, or an error saying the pin answered `null`.
async fn fetched_user_info(store: &MoneyStore, user_id: &str) -> Result<UserInfo, StoreError> {
    store
        .fetch_user_info(user_id)
        .await?
        .ok_or_else(|| StoreError::Input(format!("userinfo has no row for {user_id}")))
}

/// The four tables exist, at the revisions the pin's `CREATE` writes, and the
/// two revision fields a fresh install leaves at zero.
#[tokio::test]
async fn initialise_makes_the_four_tables_the_pin_makes() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;

    let tables = store.check_tables().await?;
    for (table, revision) in [
        (schema::BALANCES, schema::BALANCES_REV),
        (schema::USER_INFO, schema::USER_INFO_REV),
        (schema::TRANSACTIONS, schema::TRANSACTIONS_REV),
        (schema::TOTAL_SALES, schema::TOTAL_SALES_REV),
    ] {
        let comment = tables
            .get(table)
            .ok_or_else(|| StoreError::Input(format!("{table} is not in the database")))?;
        assert_eq!(comment.trim(), format!("Rev.{revision}"), "{table}");
    }

    // `Initialise` 110 and 145 assign the two fields from the revision they
    // *found*, and a fresh install finds no table at all, so both stay at 0:
    // `addUser` writes three columns and `addUserInfo` writes four, however many
    // the table has. That is the pin's behaviour, kept, and it is recorded under
    // `docs/tranquillity-bugs/`. It is 0 only on a database the store has not
    // created before, which is what the module doc's fresh container is for.
    let revisions = store.revisions();
    assert_eq!(
        revisions.balances, 0,
        "balances_rev is {} on this database. Initialise assigns it from the \
         revision it found, so a database that already held `balances` reports \
         that revision rather than 0; point FERROAN_MYSQL_URL at one the store \
         has not created, which is what `cargo xtask money cross` starts",
        revisions.balances
    );
    assert_eq!(
        revisions.user_info, 0,
        "userinfo_rev is {} on this database, for the same reason",
        revisions.user_info
    );

    // A second `Initialise` over the same pool runs no step: every table is at
    // its last revision, so every span is empty. It reports the revisions it now
    // finds — 4 and 3, not the 0 above — which is the same rule seen from the
    // other side, and the four comments are still the ones the first run wrote.
    let again = crate::migrate::initialise(pool).await?;
    assert_eq!(again.balances, schema::BALANCES_REV);
    assert_eq!(again.user_info, schema::USER_INFO_REV);
    let after = store.check_tables().await?;
    for table in schema::TABLES {
        assert_eq!(after.get(table), tables.get(table), "{table}");
    }
    Ok(())
}

/// A balance goes in and comes back, and the three sentinels are the pin's
/// integers.
#[tokio::test]
async fn a_balance_round_trips_and_the_sentinels_are_the_pins() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    let id = user_text(1);
    assert!(store.add_user(&id, 500, 0, 0).await?);
    assert_eq!(store.get_balance(&id).await?, Balance::Amount(500));

    // `updateBalance` 1018 overwrites; it does not add.
    assert!(store.update_balance(&id, 700).await?);
    assert_eq!(store.get_balance(&id).await?, Balance::Amount(700));

    // An id with no row is `Absent`, whose sentinel is the `-1` `DoTransfer` 491
    // tests for. `Unreadable` is the `-2` a failed read makes and no statement
    // here can produce it, so the three are named as the pin's integers.
    let absent = user_text(999);
    assert_eq!(store.get_balance(&absent).await?, Balance::Absent);
    assert_eq!(Balance::Absent.pin_sentinel(), ABSENT_BALANCE);
    assert_eq!(Balance::Unreadable.pin_sentinel(), UNREADABLE_BALANCE);
    assert_eq!(ABSENT_BALANCE, -1);
    assert_eq!(UNREADABLE_BALANCE, -2);

    // `updateBalance` on a row that is not there affects nothing.
    assert!(!store.update_balance(&absent, 1).await?);

    // The System account is answered without reading the table (982), so it has
    // no row and cannot be given one.
    assert_eq!(store.get_balance(SYSTEM_ID).await?, Balance::System);
    assert_eq!(Balance::System.pin_sentinel(), SYSTEM_BALANCE);
    assert_eq!(SYSTEM_BALANCE, 999_999_999);

    // `addUser` on the System account answers `true` without writing (1039).
    assert!(store.add_user(SYSTEM_ID, 1, 0, 0).await?);
    let system_rows: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM {} WHERE user = ?;",
        schema::BALANCES
    ))
    .bind(SYSTEM_ID)
    .fetch_one(pool)
    .await?;
    assert_eq!(system_rows, 0);

    cleanup(pool).await
}

/// A withdrawal for more than the balance is refused and moves nothing, which is
/// the one hole in the pin's money this crate closes in its own statement.
#[tokio::test]
async fn a_withdrawal_past_the_balance_is_refused_and_moves_nothing() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    let id = user_text(1);
    assert!(store.add_user(&id, 100, 0, 0).await?);
    let trans = trans_id(1);
    assert!(store.add_transaction(&pending(1, 500, TIME)).await?);

    // `MySQLMoneyManager.withdrawMoney` 1096–1101 says nothing about the
    // balance, so the pin debits 100 to -400 here. `balances::withdraw_money`
    // carries `AND balance >= ?` and affects no row instead, leaving the
    // transaction row's `senderBalance` at the `-1` `addTransaction` bound and
    // its status at the `PENDING_STATUS` the insert wrote.
    assert!(!store.withdraw_money(trans, &id, 500).await?);
    assert_eq!(store.get_balance(&id).await?, Balance::Amount(100));
    assert_eq!(
        row_state(pool, trans).await?,
        Some((-1, i64::from(Status::Pending.as_i32())))
    );

    // A negative amount mints money through either method, because
    // `balance >= -5` passes and `balance - -5` credits. The sign guard is
    // `DoTransfer` 486's and one layer up, which Q38b ports. The transaction row
    // has to exist for the join's `UUID = ?` to match at all: `DoTransfer` 479
    // fetches it and 481 requires a pending one before it calls this.
    assert!(store.add_transaction(&pending(2, -5, TIME)).await?);
    assert!(store.withdraw_money(trans_id(2), &id, -5).await?);
    assert_eq!(store.get_balance(&id).await?, Balance::Amount(105));
    assert_eq!(
        row_state(pool, trans_id(2)).await?,
        Some((105, i64::from(Status::Pending.as_i32())))
    );

    // A sender with no `balances` row matches the join on no row at all, so the
    // answer is `false` and the transaction is untouched — its `senderBalance`
    // stays at the `-1` the insert bound. This is the case `DoTransfer` 488–494
    // then abandons with the sender's debit still made; the store answers
    // `false` and moves nothing.
    let orphan = TransactionData {
        sender: user_text(998),
        ..pending(3, 1, TIME)
    };
    assert!(store.add_transaction(&orphan).await?);
    assert!(!store.withdraw_money(trans_id(3), &orphan.sender, 1).await?);
    assert_eq!(
        row_state(pool, trans_id(3)).await?,
        Some((-1, i64::from(Status::Pending.as_i32())))
    );

    cleanup(pool).await
}

/// Two concurrent withdrawals from one balance: the brief's test.
#[tokio::test]
async fn two_concurrent_withdrawals_from_one_balance_cannot_make_money() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    let sender = user_text(1);
    assert!(store.add_user(&sender, BALANCE, 0, 0).await?);
    for n in 0..RACERS {
        assert!(
            store.add_transaction(&pending(n, AMOUNT, TIME)).await?,
            "transaction {n}"
        );
    }

    // Four statements on four pool connections, racing for one row. Each is its
    // own transaction, so the first to commit is visible to the next, and the
    // sufficiency clause is re-evaluated against what the row now holds
    // rather than against a snapshot taken before the wait.
    // `MAX_POOL_CONNECTIONS` is 8, so all four hold a connection at once.
    let mut tasks = Vec::new();
    for n in 0..RACERS {
        // Each racer owns its own copy of the id: the closure moves what it
        // captures, and four of them race for the same row rather than sharing
        // one borrow of it.
        let who = sender.clone();
        tasks.push(tokio::spawn(async move {
            store
                .withdraw_money(trans_id(n), &who, AMOUNT)
                .await
                .map(|landed| (n, landed))
        }));
    }

    let mut won = 0u32;
    for task in tasks {
        let (n, landed) = task
            .await
            .map_err(|error| StoreError::Input(format!("a racer did not finish: {error}")))??;
        if landed {
            won += 1;
        }
        assert!(n < RACERS, "a racer answered for case {n}");
    }

    // 2500 against four withdrawals of 1000 admits exactly two. Three would mean
    // the guard let money out that was not there, and one would mean it read a
    // snapshot and refused a debit the balance could carry.
    assert_eq!(
        i64::from(won),
        i64::from(LANDED),
        "{won} of {RACERS} withdrawals landed"
    );
    assert_eq!(
        store.get_balance(&sender).await?,
        Balance::Amount(BALANCE - LANDED * AMOUNT)
    );
    assert_eq!(debits_landed(pool).await?, i64::from(won));

    // And the grid holds what it held: the two debits left the sender's row and
    // went nowhere else, because no credit ran.
    let (sum, count) = balance_family(pool).await?;
    assert_eq!(count, 1);
    assert_eq!(
        sum,
        i64::from(BALANCE) - i64::from(won) * i64::from(AMOUNT),
        "the grid's total moved"
    );

    cleanup(pool).await
}

/// A whole transfer: the money leaves one row, reaches the other, one
/// transaction row records it, and the grid's total is unchanged.
#[tokio::test]
async fn a_transfer_moves_the_money_and_the_grid_loses_neither_part() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    let sender = user_text(1);
    let receiver = user_text(2);
    assert!(store.add_user(&sender, 1000, 0, 0).await?);
    assert!(store.add_user(&receiver, 0, 0, 0).await?);

    let trans = trans_id(1);
    let transaction = pending(1, 250, TIME);
    assert!(store.add_transaction(&transaction).await?);

    // `FetchTransaction(UUID)` before the transfer reads back what was written,
    // pending, with both balance columns still at the `-1` the insert bound.
    let read = fetched(store, trans).await?;
    assert_eq!(read, transaction);
    assert_eq!(read.status(), Some(Status::Pending));

    // `ValidateTransfer` answers on the `secure` cell alone.
    assert!(
        store
            .validate_transfer(&transaction.secure_code, trans)
            .await?
    );
    assert!(!store.validate_transfer("not-the-code", trans).await?);

    // `SetTransExpired` 1404 is table-wide: it expires every pending row at or
    // before `dead_time`, whoever owns it. Only this family's rows exist in a
    // database the xtask started, which is the acknowledgement the module doc
    // describes.
    assert!(store.set_trans_expired(TIME + 100).await?);
    let read = fetched(store, trans).await?;
    assert_eq!(read.status(), Some(Status::Failed));
    assert_eq!(read.description, "expired");
    assert!(!store.set_trans_expired(TIME - 1).await?);

    // Put the row back to pending. `withdrawMoney` and `giveMoney` do not read
    // the status; `DoTransfer` 481 does, and that is Q38b's layer.
    assert!(
        store
            .update_transaction_status(trans, Status::Pending.as_i32(), "")
            .await?
    );

    assert!(store.withdraw_money(trans, &sender, 250).await?);
    assert!(store.give_money(trans, &receiver, 250).await?);

    assert_eq!(store.get_balance(&sender).await?, Balance::Amount(750));
    assert_eq!(store.get_balance(&receiver).await?, Balance::Amount(250));
    let (sum, count) = balance_family(pool).await?;
    assert_eq!(count, 2);
    assert_eq!(sum, 1000, "the grid's total moved");

    // `giveMoney` set the row successful and wrote both balances.
    let read = fetched(store, trans).await?;
    assert_eq!(read.status(), Some(Status::Success));
    assert_eq!(read.sender_balance, 750);
    assert_eq!(read.receiver_balance, 250);

    // `updateTransactionStatus` rewrites the status and the description.
    assert!(
        store
            .update_transaction_status(trans, Status::Failed.as_i32(), "reversed")
            .await?
    );
    let read = fetched(store, trans).await?;
    assert_eq!(read.status(), Some(Status::Failed));
    assert_eq!(read.description, "reversed");

    // The page read and the count read, over a range holding one row. Neither
    // filters on status, as the pin's do not, so the failed row is still in it.
    let page = store
        .fetch_transactions(&sender, TIME - 1, TIME + 1000, 0, 10)
        .await?;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].trans_uuid, trans);
    assert_eq!(page[0].receiver, receiver);
    assert_eq!(
        store
            .get_transaction_num(&sender, TIME - 1, TIME + 1000)
            .await?,
        1
    );
    assert_eq!(
        store
            .get_transaction_num(&receiver, TIME - 1, TIME - 2)
            .await?,
        0,
        "a range that holds nothing counts nothing"
    );

    // An id with no row reads as a default transaction whose status is
    // `SUCCESS_STATUS`, not as pending, which is what makes `DoTransfer` 481's
    // test reject it. Its balance fields are the `0` C# gives an uninitialised
    // `int`, not the `-1` a stored transaction carries.
    let missing = store
        .fetch_transaction(trans_id(77))
        .await?
        .ok_or_else(|| StoreError::Input("the pin answers an object, not null".to_owned()))?;
    assert_eq!(missing, TransactionData::absent(trans_id(77)));
    assert_eq!(missing.status(), Some(Status::Success));
    assert_eq!(missing.sender_balance, 0);

    cleanup(pool).await
}

/// The user table: four columns on a fresh install, an update that leaves
/// `avatar` and `type` alone, and an absent id reading as `None`.
#[tokio::test]
async fn the_user_table_round_trips_and_an_update_leaves_avatar_and_type_alone()
-> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    // `revisions.user_info` is 0 on a fresh install, so `addUserInfo` 1621
    // writes four columns and `type`, `class` and `serverurl` hold their
    // `DEFAULT 0`, `DEFAULT 0` and `DEFAULT ''` however the caller set them —
    // which is what the three non-zero values in [`user_info`] measure.
    let info = user_info(1);
    assert!(store.add_user_info(&info).await?);
    let read = fetched_user_info(store, &info.user_id).await?;
    assert_eq!(read.user_id, info.user_id);
    assert_eq!(read.sim_ip, info.sim_ip);
    assert_eq!(read.avatar, info.avatar);
    assert_eq!(read.psw_hash, info.psw_hash);
    assert_eq!(read.r#type, 0, "type is not in the four-column statement");
    assert_eq!(read.class, 0, "class is not in the four-column statement");
    assert_eq!(read.server_url, "", "serverurl is not in that statement");
    assert_eq!(read.avatar_type(), Some(AvatarType::Local));

    // `updateUserInfo` 1703 sets `simip`, `pass`, `class` and `serverurl` and
    // nothing else, so a changed avatar name and a changed avatar type are
    // dropped and the four it does name are written.
    let mut changed = user_info(1);
    changed.avatar = "Renamed".to_owned();
    changed.r#type = 9;
    changed.sim_ip = "10.0.0.1".to_owned();
    changed.psw_hash = format!("{:036x}", 7u128);
    changed.class = 2;
    changed.server_url = "http://10.0.0.1:9000/".to_owned();
    assert!(store.update_user_info(&changed).await?);

    let read = fetched_user_info(store, &changed.user_id).await?;
    assert_eq!(read.avatar, "Avatar000000000001");
    assert_eq!(read.r#type, 0);
    assert_eq!(read.class, 2);
    assert_eq!(read.sim_ip, "10.0.0.1");
    assert_eq!(read.psw_hash, format!("{:036x}", 7u128));
    assert_eq!(read.server_url, "http://10.0.0.1:9000/");

    // An id with no row answers `None`, and an update on one affects nothing.
    assert!(store.fetch_user_info(&user_text(999)).await?.is_none());
    assert!(!store.update_user_info(&user_info(999)).await?);

    cleanup(pool).await
}

/// The sales rebuild: the aggregate the pin runs over `transactions`, and the
/// timestamp rule that keeps the older of two.
#[tokio::test]
async fn the_sales_rebuild_aggregates_what_the_transfers_recorded() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    let seller = user_text(1);
    let receiver = user_text(2);
    assert!(store.add_user(&seller, 2000, 0, 0).await?);
    assert!(store.add_user(&receiver, 0, 0, 0).await?);

    // Two successful transfers, 250 at `TIME + 100` and 300 at `TIME + 200`, in
    // one group: the same receiver, the same object and the same type.
    for (n, amount, offset) in [(1u32, 250i32, 100i32), (2, 300, 200)] {
        let trans = trans_id(n);
        assert!(
            store
                .add_transaction(&pending(n, amount, TIME + offset))
                .await?
        );
        assert!(store.withdraw_money(trans, &seller, amount).await?);
        assert!(store.give_money(trans, &receiver, amount).await?);
    }

    // The rebuild empties the table first, as `CreateTotalSalesTable` 404 does
    // through `deleteTotalSalesTable` 1222, and that statement has no `WHERE`.
    // It is table-wide, which is the second of the two reasons this module needs
    // a database of its own.
    store.delete_total_sales_table().await?;
    store.init_total_sales_table().await?;

    let sale = sale_row(pool, &receiver, UUID_ZERO, 0)
        .await?
        .ok_or_else(|| StoreError::Input("the rebuild made no sales row".to_owned()))?;
    assert_eq!(
        sale,
        (2, 550, i64::from(TIME + 100)),
        "count, amount and the group's oldest timestamp"
    );

    // A later group with a newer timestamp adds to the row and keeps the older
    // `time` (1330): a rebuild moves a row's timestamp back, never forward.
    assert!(
        store
            .set_total_sale(&receiver, Some(UUID_ZERO), 0, 1, 50, TIME + 900)
            .await?
    );
    let sale = sale_row(pool, &receiver, UUID_ZERO, 0)
        .await?
        .ok_or_else(|| StoreError::Input("the sales row vanished".to_owned()))?;
    assert_eq!(sale, (3, 600, i64::from(TIME + 100)));

    // A group with no object is a different group, and `totalsales.objectUUID`
    // is `NOT NULL`, so it cannot be made: the insert the pin's commented-out
    // guard at 1241–1242 would have avoided fails instead. That depends on the
    // server's `sql_mode`, so the mode is read rather than assumed, and under a
    // non-strict mode the row is made with an empty object instead and the
    // table is still checked for what it holds.
    let sql_mode: String = sqlx::query_scalar("SELECT @@sql_mode;")
        .fetch_one(pool)
        .await?;
    let made = store.add_total_sale(&receiver, None, 1, 1, 10, TIME).await;
    if sql_mode.contains("STRICT_TRANS_TABLES") || sql_mode.contains("STRICT_ALL_TABLES") {
        assert!(
            made.is_err(),
            "a null objectUUID was inserted under {sql_mode}"
        );
        assert_eq!(
            sale_row(pool, &receiver, UUID_ZERO, 0).await?,
            Some((3, 600, i64::from(TIME + 100))),
            "a refused insert changed the table"
        );
    } else {
        assert!(
            made.is_ok(),
            "a null objectUUID was refused under {sql_mode}"
        );
    }

    cleanup(pool).await
}

/// Every bound reports through `ferroan_diag` before it refuses, and the
/// readout carries the bound and what crossed it.
#[tokio::test]
async fn every_bound_refuses_and_leaves_a_readout() -> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    // One over-width value per width bound, each at the site that reads it. The
    // seventh bound, `money.migrate-rows`, counts rows a version step would
    // read and needs a hundred thousand of them to reach; `tests.rs` covers it
    // at the function that refuses, without a database.
    refused(
        ferroan_diag::MONEY_UUID_CHARS,
        "balances.user holds 37 characters, over its 36-character width",
        store.add_user(&"x".repeat(37), 1, 0, 0),
    )
    .await?;

    let mut common_name = pending(2, 1, TIME);
    common_name.common_name = "y".repeat(129);
    refused(
        ferroan_diag::MONEY_COMMON_NAME_CHARS,
        "transactions.commonName holds 129 characters, over its 128-character width",
        store.add_transaction(&common_name),
    )
    .await?;

    let mut object_name = pending(3, 1, TIME);
    object_name.object_name = "z".repeat(256);
    refused(
        ferroan_diag::MONEY_TEXT_CHARS,
        "transactions.objectName holds 256 characters, over its 255-character width",
        store.add_transaction(&object_name),
    )
    .await?;

    let mut avatar = user_info(4);
    avatar.avatar = "a".repeat(51);
    refused(
        ferroan_diag::MONEY_AVATAR_CHARS,
        "userinfo.avatar holds 51 characters, over its 50-character width",
        store.add_user_info(&avatar),
    )
    .await?;

    let mut sim_ip = user_info(5);
    sim_ip.sim_ip = "1".repeat(65);
    refused(
        ferroan_diag::MONEY_SIM_IP_CHARS,
        "userinfo.simip holds 65 characters, over its 64-character width",
        store.add_user_info(&sim_ip),
    )
    .await?;

    // The page bound is a count rather than a width, and it is the one bound a
    // caller reaches without writing anything.
    refused(
        ferroan_diag::MONEY_TRANS_PAGE_ROWS,
        "a transaction page of 4097 rows is over its 4096-row bound",
        async {
            store
                .fetch_transactions(
                    &user_text(1),
                    0,
                    i32::MAX,
                    0,
                    crate::limits::TRANS_PAGE_ROWS + 1,
                )
                .await
                .map(|rows| !rows.is_empty())
        },
    )
    .await?;

    // Nothing was written by any of the six refusals above.
    let (sum, count) = balance_family(pool).await?;
    assert_eq!((sum, count), (0, 0));
    assert_eq!(transactions_held(pool).await?, 0);

    cleanup(pool).await
}

/// The two owned families are UUIDs of thirty-six characters, and they do not
/// overlap, so a cleanup keyed on either prefix cannot delete the other's rows.
///
/// This one needs no database, so it runs on every `cargo test`.
#[test]
fn the_owned_families_are_uuids_of_thirty_six_characters() {
    for n in [0u32, 1, 2, 42, u32::MAX] {
        let id = user_text(n);
        assert_eq!(id.len(), 36, "{id}");
        assert!(Uuid::parse_str(&id).is_ok(), "{id} is not a UUID");
        assert!(id.starts_with(FAMILY), "{id}");

        assert_eq!(trans_id(n).to_string(), trans_text(n), "case {n}");
        assert_eq!(trans_text(n).len(), 36);
        assert!(trans_text(n).starts_with(TRANS_FAMILY));
    }
    assert!(!user_text(1).starts_with(TRANS_FAMILY));
    assert!(!trans_text(1).starts_with(FAMILY));
}
