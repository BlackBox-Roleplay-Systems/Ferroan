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
//! The two cross-read tests at the end of this module read those two plus
//! `FERROAN_MONEY_ORACLE_CROSS=1`, the acknowledgement that the pin's own
//! manager ran against the same database, and `FERROAN_MONEY_FIXTURE_DIR`, the
//! folder the two recordings live in. A run that sets only the first two has not
//! run the oracle, so those two report that and return; see [`oracle_gate`].
//!
//! That acknowledgement is not ceremony. [`MoneyStore::open`] runs
//! [`crate::migrate::initialise`], which `CREATE`s the four tables where they
//! are missing and `ALTER`s them where they are at an older revision, and the
//! tests then write rows and run two statements that are table-wide by the pin's
//! design — [`MoneyStore::set_trans_expired`], `SetTransExpired` 1404, and
//! [`MoneyStore::delete_total_sales_table`], `deleteTotalSalesTable` 1222.
//! `balances`, `transactions`, `userinfo` and `totalsales` are names another
//! store could equally be using, so pointing these at a shared database is how
//! one lane's money test erases another's. `cargo xtask money cross` starts a
//! fresh container for each group of these — the cross-read pair over one, the
//! rest over another, because the cross-read migrates its container by the time
//! the rest would run on it — removes them with their volumes, and sets the
//! variables itself.
//!
//! The database must also be one the store has not created before: the revision
//! fields below are measured on a fresh install, and a second run against a
//! migrated database finds the tables at their final revisions instead. A fresh
//! container per run is what makes that hold.
//!
//! # What is owned, and what is cleaned
//!
//! Every id written here comes from a fixed prefix, and there are three families
//! rather than one: [`FAMILY`] with [`TRANS_FAMILY`] is the store's own,
//! [`ORACLE_FAMILY`] with [`ORACLE_TRANS_FAMILY`] is the family the pin's manager
//! writes in `tools/money-store-oracle`, and [`HOLE_FAMILY`] with
//! [`HOLE_TRANS_FAMILY`] is the one its hole legs write and erase again. A user
//! prefix covers `balances.user`, `userinfo.user` and `totalsales.user`; a
//! transaction prefix covers `transactions.UUID`. [`cleanup`] deletes exactly
//! those rows, and nothing else in the database is touched by it: no `DROP`, no
//! `TRUNCATE`, and no statement without a `WHERE` on one of the six prefixes.
//! The one exception is
//! [`the_overflowing_balance_conversion_is_refused_and_deletes_nothing`]: it
//! drops `balances` to install its Rev.1 fixture and puts the store's own
//! `CREATE` text back before it returns, which is safe on the database
//! `FERROAN_MONEY_MYSQL_CROSS` acknowledges as this lane's.
//!
//! The three families do not overlap, and
//! [`the_owned_families_are_uuids_of_thirty_six_characters`] is what catches a
//! change to that.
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
/// The oracle reads this family in leg 1 and records it in
/// `fixtures/money-store/ferroan-rows.txt`.
/// [`the_owned_families_are_uuids_of_thirty_six_characters`] is what catches a
/// change to the prefix or to the rule.
const FAMILY: &str = "38a00000-0000-4000-8000-";

/// The `transactions.UUID` ids these tests own, on the same rule.
const TRANS_FAMILY: &str = "38b00000-0000-4000-8000-";

/// The family `tools/money-store-oracle`'s leg 2 writes with the pin's own
/// `addUser`, `addUserInfo`, `addTransaction`, `setTotalSale` and
/// `updateUserInfo`, and records in `fixtures/money-store/oracle-rows.txt`.
///
/// It is a family of its own and not [`FAMILY`], because the two sides write
/// different `userinfo` columns: the store found [`crate::schema::USER_INFO_REV`]
/// 0 and writes four, and the pin's manager — constructed against a database the
/// store had already created, so it finds the table at Rev.3 and assigns
/// `userinfo_rev` at 145 — writes seven. Sharing one family would record a row
/// whose `type`, `class` and `serverurl` depend on which side wrote it.
const ORACLE_FAMILY: &str = "38c00000-0000-4000-8000-";

/// The `transactions.UUID` ids of [`ORACLE_FAMILY`], on the same rule.
const ORACLE_TRANS_FAMILY: &str = "38d00000-0000-4000-8000-";

/// The family the oracle's leg 3 writes to witness the pin's holes: the four
/// racers, the two System branches and the rows the assignment-order case moves.
///
/// Nothing here reads or records it. It is named only so [`cleanup`] takes it
/// away from a run that stopped between the oracle's own two deletions, and so
/// [`the_owned_families_are_uuids_of_thirty_six_characters`] covers the prefix
/// the oracle hardcodes.
const HOLE_FAMILY: &str = "38e00000-0000-4000-8000-";

/// The `transactions.UUID` ids of [`HOLE_FAMILY`], on the same rule.
const HOLE_TRANS_FAMILY: &str = "38f00000-0000-4000-8000-";

/// The three owned families, as the [`cleanup`] loop and the overlap assertions
/// read them.
const FAMILIES: [(&str, &str); 3] = [
    (FAMILY, TRANS_FAMILY),
    (ORACLE_FAMILY, ORACLE_TRANS_FAMILY),
    (HOLE_FAMILY, HOLE_TRANS_FAMILY),
];

/// The acknowledgement that the pin's own manager ran against this database and
/// left [`ORACLE_FAMILY`] for this module to read back.
///
/// [`gate`] is what the module's other tests read. A run that sets only its two
/// variables has not run the oracle, so the two cross-read tests report that and
/// return rather than compare a recording against rows nobody wrote.
const ORACLE_CROSS_ENV: &str = "FERROAN_MONEY_ORACLE_CROSS";

/// The folder the two recordings live in, and the only place either is read from.
///
/// Nothing here hardcodes a path, so a run from another worktree records into
/// that worktree's own `fixtures/money-store/`.
const FIXTURE_ENV: &str = "FERROAN_MONEY_FIXTURE_DIR";

/// Set by `cargo xtask money cross --write` and by nothing else: a recording
/// that is already there is overwritten rather than compared.
///
/// [`the_store_reads_what_the_oracle_wrote`] does not take this override, and
/// the reason is in its doc comment.
const WRITE_ENV: &str = "FERROAN_MONEY_FIXTURE_WRITE";

/// The cell a recorded `NULL` is written as.
///
/// Every cell of both recorded families is non-NULL — `addTransaction`
/// null-coalesces the three nullable `transactions` columns at 1352–1354, and
/// `totalsales.objectUUID` is `NOT NULL` — so this appears in neither file and a
/// `\N` in either is a difference to explain rather than a case to cover.
const NULL_CELL: &str = r"\N";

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

/// One variable [`oracle_gate`] reads: it must be set, non-empty, and equal to
/// `want` when it names one.
///
/// Every miss prints, because a gate that returned without saying so would read
/// as a pass in a log.
fn gate_variable(name: &str, want: Option<&str>, subject: &str) -> Option<String> {
    let value = match std::env::var(name) {
        Err(_) => {
            eprintln!("{name} is unset; {subject}");
            return None;
        }
        Ok(value) => value,
    };
    if value.is_empty() {
        eprintln!("{name} is empty; {subject}");
        return None;
    }
    if let Some(want) = want
        && value != want
    {
        eprintln!("{name} is not {want}; {subject}");
        return None;
    }
    Some(value)
}

/// The gate the two cross-read tests read first, or `None` when they must not
/// run, together with the folder the recordings live in.
///
/// Four variables, and every reason ends with the literal text
/// `cargo xtask money cross` scans both streams for. That scan is the house one:
/// `xtask/src/inventory_replay.rs` 388 reads a leg as skipped when either stream
/// carries `was not run`, and this module's own [`gate`] says `were not run`, so
/// a reason written in that voice would let a test that did not run report a
/// pass to the leg that dispatched it.
fn oracle_gate() -> Option<std::path::PathBuf> {
    let subject = "the cross-read between the store and the pin's manager was not run";
    gate_variable(ORACLE_CROSS_ENV, Some("1"), subject)?;
    gate_variable(CROSS_ENV, Some("1"), subject)?;
    gate_variable(URL_ENV, None, subject)?;
    gate_variable(FIXTURE_ENV, None, subject).map(std::path::PathBuf::from)
}

/// Whether this run may overwrite a recording that is already there.
fn recording_write() -> bool {
    std::env::var(WRITE_ENV).ok().as_deref() == Some("1")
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

/// Delete every row the three owned families hold.
///
/// The table names are [`schema`]'s constants and the column names are literals
/// in the array below, so nothing interpolated into the statement comes from
/// outside; the one bound value is a prefix and its wildcard.
///
/// All three families go, including the oracle's own, and
/// [`the_store_reads_what_the_oracle_wrote`] is the one test that does not call
/// this: its subject is a family this function would delete, and the container
/// `cargo xtask money cross` starts for it is fresh.
async fn cleanup(pool: &MySqlPool) -> Result<(), StoreError> {
    for (users, trans) in FAMILIES {
        for (table, column) in [
            (schema::BALANCES, "user"),
            (schema::USER_INFO, "user"),
            (schema::TOTAL_SALES, "user"),
        ] {
            sqlx::query(&format!(
                "DELETE FROM {table} WHERE {column} LIKE ?;",
                table = table
            ))
            .bind(format!("{users}%"))
            .execute(pool)
            .await?;
        }
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE UUID LIKE ?;",
            table = schema::TRANSACTIONS
        ))
        .bind(format!("{trans}%"))
        .execute(pool)
        .await?;
    }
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

/// The Rev.1 fold's overflow refusal, and that the refusal deletes nothing.
///
/// The pin's `UpdateBalancesTable1` 449 adds the two figures of a Rev.1 row's
/// fold as unchecked `int`s and records the wrapped sum; this crate's
/// `update_balances_table1` folds with `checked_add` and refuses with
/// `StoreError::Input`, which `D-Q38a-the-overflowing-balance-conversion-is-refused`
/// records as the divergence. This is the measurement that entry lacked: a
/// `balances` table at Rev.1 holding two `@`-suffixed rows of one principal
/// whose figures sum past `i32::MAX`, and a fold that refuses without deleting
/// a row and without stamping the table.
///
/// This is the one test in the module that drops a table, and it says so where
/// the rule is written (the module doc's ownership section) and in
/// `crates/ferroan-money/README.md`: the fold reads the store's own `balances`
/// name, so the fixture has to be that table.
#[tokio::test]
async fn the_overflowing_balance_conversion_is_refused_and_deletes_nothing()
-> Result<(), StoreError> {
    if gate().is_none() {
        return Ok(());
    }
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;

    // The fixture's ids: one stripped principal of the store's own family and
    // the two `@`-suffixed rows a Rev.1 table holds for it. Whichever of the
    // two the fold reads first, the other overflows against the row the first
    // one's `add_user` makes for the bare id.
    let uuid = user_text(881);
    let first = format!("{uuid}@one");
    let second = format!("{uuid}@two");
    // Each figure is an `int` on its own; their sum, 2_200_000_000, is past
    // `i32::MAX` (2_147_483_647) by 52_516_353.
    let first_balance: i64 = 2_000_000_000;
    let second_balance: i64 = 200_000_000;

    // The Rev.1 fixture: the store's own Rev.4 `CREATE` less the `type` column
    // step 3 adds, with a `user` wide enough for the `@`-suffixed principal.
    // The pin does not record Rev.1's width — its `CREATE` writes Rev.4 and
    // step 2's `MODIFY COLUMN `user` varchar(36)` narrows whatever the fold
    // outgrew — and the fold only needs the column to hold what a Rev.1 row
    // carried. The store's own `CREATE` text goes back before the test returns,
    // so the tests that run next find the database as a fresh install left it.
    sqlx::raw_sql(&format!("DROP TABLE IF EXISTS {};", schema::BALANCES))
        .execute(pool)
        .await?;
    sqlx::raw_sql(
        "CREATE TABLE `balances` (\
         `user` varchar(255) NOT NULL,\
         `balance` int(10) NOT NULL,\
         `status` tinyint(2) DEFAULT NULL,\
         PRIMARY KEY(`user`))\
         Engine=InnoDB DEFAULT CHARSET=utf8 \
         COMMENT='Rev.1';",
    )
    .execute(pool)
    .await?;
    for (user, balance) in [(&first, first_balance), (&second, second_balance)] {
        sqlx::query(&format!(
            "INSERT INTO {} (`user`, `balance`, `status`) VALUES (?, ?, 0);",
            schema::BALANCES
        ))
        .bind(user.as_str())
        .bind(balance)
        .execute(pool)
        .await?;
    }

    // The refusal, then the state it left, and only then the fixture down: a
    // failing assertion must not leave a Rev.1 table for the next test to trip
    // over.
    let outcome = crate::migrate::initialise(pool).await;
    let rows: Vec<(String, i64)> = sqlx::query(&format!(
        "SELECT `user`, `balance` FROM {} WHERE `user` LIKE ? ORDER BY `user`;",
        schema::BALANCES
    ))
    .bind(format!("{uuid}%"))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| -> Result<_, StoreError> { Ok((row.try_get("user")?, row.try_get("balance")?)) })
    .collect::<Result<Vec<_>, _>>()?;
    let found = store.check_tables().await?;
    let comment = found.get(schema::BALANCES).map(String::as_str);

    sqlx::raw_sql(&format!("DROP TABLE IF EXISTS {};", schema::BALANCES))
        .execute(pool)
        .await?;
    sqlx::raw_sql(&schema::create_balances())
        .execute(pool)
        .await?;

    // The fold refused, with the variant the decision records, naming the row
    // it refused.
    let error = match outcome {
        Ok(revisions) => {
            return Err(StoreError::Input(format!(
                "the Rev.1 fold answered Ok({revisions:?}); the pin wraps the sum at 449 and \
                 records it, and this crate must refuse instead"
            )));
        }
        Err(error) => error,
    };
    assert!(
        matches!(error, StoreError::Input(_)),
        "the fold refused with {error:?}, which is not the variant the decision records"
    );
    let text = error.to_string();
    assert!(text.contains("overflows an int"), "{text}");
    assert!(text.contains(uuid.as_str()), "{text}");
    assert!(
        text.contains(first.as_str()) || text.contains(second.as_str()),
        "the refusal named neither `@` row: {text}"
    );

    // No row was deleted: both `@` rows hold the figures the fixture wrote, and
    // the row the fold's first conversion made for the bare id is still there.
    // The pin deletes only when every conversion succeeded (456, 461), and this
    // fold keeps that two-pass shape.
    assert_eq!(rows.len(), 3, "{rows:?}");
    let balance_of = |wanted: &str| {
        rows.iter()
            .find(|(user, _)| user == wanted)
            .map(|(_, balance)| *balance)
    };
    assert_eq!(balance_of(first.as_str()), Some(first_balance), "{rows:?}");
    assert_eq!(
        balance_of(second.as_str()),
        Some(second_balance),
        "{rows:?}"
    );
    assert!(balance_of(uuid.as_str()).is_some(), "{rows:?}");

    // The table is still Rev.1: the refusal ran before the fold's stamp.
    assert_eq!(comment, Some("Rev.1"), "{found:?}");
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

    // `MySQLMoneyManager.withdrawMoney` 1098–1102 says nothing about the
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
    // `time` (1329): a rebuild moves a row's timestamp back, never forward.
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

/// How a recorded cell is read.
///
/// The kind is declared per column and not guessed, because sqlx's MySQL driver
/// decides an integer's width from the bytes of the value and not from the column
/// — `sqlx-mysql-0.8.6/src/types/int.rs` 93–115 reads the buffer with
/// `LittleEndian::read_int(buf, buf.len())` — while its `compatible` accepts
/// `TINY`, `SHORT`, `LONG`, `INT24` and `LONGLONG` alike for an `i64` (10–19). So
/// one [`Kind::Int`] serves every integer column of all four tables and one
/// [`Kind::Text`] every `varchar`, and a `NULL` in either arrives as `None`.
#[derive(Clone, Copy)]
enum Kind {
    Text,
    Int,
}

/// The recorded columns of `balances`, in the order both fixture files state.
static BALANCE_COLUMNS: [(&str, Kind); 4] = [
    ("user", Kind::Text),
    ("balance", Kind::Int),
    ("status", Kind::Int),
    ("type", Kind::Int),
];

/// The recorded columns of `transactions`, in the order both fixture files state,
/// which is the order `CreateTransactionsTable` 353–381 writes them in and the
/// order `addTransaction` 1357–1358 binds.
static TRANSACTION_COLUMNS: [(&str, Kind); 16] = [
    ("UUID", Kind::Text),
    ("sender", Kind::Text),
    ("receiver", Kind::Text),
    ("amount", Kind::Int),
    ("senderBalance", Kind::Int),
    ("receiverBalance", Kind::Int),
    ("objectUUID", Kind::Text),
    ("objectName", Kind::Text),
    ("regionHandle", Kind::Text),
    ("regionUUID", Kind::Text),
    ("type", Kind::Int),
    ("time", Kind::Int),
    ("secure", Kind::Text),
    ("status", Kind::Int),
    ("commonName", Kind::Text),
    ("description", Kind::Text),
];

/// The recorded columns of `totalsales`.
///
/// No `UUID`: `addTotalSale` 1242 makes it with `UUID.Random()` and
/// [`crate::totalsales::add_total_sale`] 185 with `Uuid::new_v4()`, so neither
/// side can predict it and recording it would make the file differ every run.
static SALE_COLUMNS: [(&str, Kind); 6] = [
    ("user", Kind::Text),
    ("objectUUID", Kind::Text),
    ("type", Kind::Int),
    ("TotalCount", Kind::Int),
    ("TotalAmount", Kind::Int),
    ("time", Kind::Int),
];

/// The recorded columns of `userinfo`.
///
/// No `pass`: it holds a password hash, and AGENTS.md section 4 keeps one out of
/// every fixture, log line and test expectation. No query in this module selects
/// it, so no line [`family_lines`] returns and no expectation written from one
/// can carry it.
static USER_INFO_COLUMNS: [(&str, Kind); 6] = [
    ("user", Kind::Text),
    ("simip", Kind::Text),
    ("avatar", Kind::Text),
    ("type", Kind::Int),
    ("class", Kind::Int),
    ("serverurl", Kind::Text),
];

/// One table's rows over one family prefix, as `|`-separated lines.
///
/// The table name is [`schema`]'s constant and the column names are the literals
/// of one of the four arrays above, so nothing interpolated into the statement
/// comes from outside; the one bound value is a prefix and its wildcard.
async fn table_lines(
    pool: &MySqlPool,
    table: &str,
    columns: &[(&str, Kind)],
    key: &str,
    prefix: &str,
) -> Result<Vec<String>, StoreError> {
    let selected = columns
        .iter()
        .map(|(column, _)| format!("`{column}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let rows = sqlx::query(&format!(
        "SELECT {selected} FROM {table} WHERE `{key}` LIKE ? ORDER BY `{key}`;",
        table = table
    ))
    .bind(format!("{prefix}%"))
    .fetch_all(pool)
    .await?;
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        let mut cells = Vec::with_capacity(columns.len() + 1);
        cells.push((*table).to_owned());
        for (index, &(column, kind)) in columns.iter().enumerate() {
            cells.push(cell(&row, index, kind, table, column)?);
        }
        lines.push(cells.join("|"));
    }
    Ok(lines)
}

/// One `|`-separated line per row of the four tables over one family, sorted by
/// the whole line.
///
/// Raw SQL rather than the store's own methods, because three of the recorded
/// cells are columns no public method reads: `balances.status` and `balances.type`,
/// which [`MoneyStore::get_balance`] does not return, and the whole of
/// `totalsales`, for which `IMoneyManager` has no fetch. That is also why
/// [`the_store_reads_what_the_oracle_wrote`] drives the store's methods over the
/// same rows afterwards: the recording is then checked from the public side and
/// not only from the statement that read it.
///
/// `ORDER BY` the key column so the rows arrive in a stated order before the sort,
/// which makes a difference between two runs a difference in the rows and not in
/// the read.
async fn family_lines(
    pool: &MySqlPool,
    users: &str,
    trans: &str,
) -> Result<Vec<String>, StoreError> {
    let mut lines = Vec::new();
    lines.extend(table_lines(pool, schema::BALANCES, &BALANCE_COLUMNS, "user", users).await?);
    lines.extend(
        table_lines(
            pool,
            schema::TRANSACTIONS,
            &TRANSACTION_COLUMNS,
            "UUID",
            trans,
        )
        .await?,
    );
    lines.extend(table_lines(pool, schema::TOTAL_SALES, &SALE_COLUMNS, "user", users).await?);
    lines.extend(table_lines(pool, schema::USER_INFO, &USER_INFO_COLUMNS, "user", users).await?);
    // The whole line, ordinal. Both sides sort this way — Rust's `Ord for str`
    // and .NET's `StringComparer.Ordinal` — and every cell of both recorded
    // families is ASCII, so the two orders agree.
    lines.sort();
    Ok(lines)
}

/// One cell as the recording spells it: a `NULL` is [`NULL_CELL`], an integer is
/// its decimal form, and a string is itself.
///
/// A cell holding `|`, a newline or a carriage return is refused rather than
/// escaped, because the format carries no escaping and a recorded line that could
/// be read back as two lines would compare equal to a different pair of rows. The
/// oracle refuses the same three characters for the same reason.
fn cell(
    row: &sqlx::mysql::MySqlRow,
    index: usize,
    kind: Kind,
    table: &str,
    column: &str,
) -> Result<String, StoreError> {
    let read = match kind {
        Kind::Text => row
            .try_get::<Option<String>, _>(index)
            .map(|value| value.map_or_else(|| NULL_CELL.to_owned(), String::from)),
        Kind::Int => row
            .try_get::<Option<i64>, _>(index)
            .map(|value| value.map_or_else(|| NULL_CELL.to_owned(), |number| number.to_string())),
    };
    let text = read.map_err(|error| {
        StoreError::Input(format!(
            "{table}.{column} of a recorded row did not decode: {error}"
        ))
    })?;
    if text.contains(['|', '\n', '\r']) {
        return Err(StoreError::Input(format!(
            "{table}.{column} holds a character the recording cannot carry"
        )));
    }
    Ok(text)
}

/// The header `fixtures/money-store/ferroan-rows.txt` carries.
///
/// The rules it states are the rules `tools/money-store-oracle`'s own header
/// states for `oracle-rows.txt`, and only the writer and the two family names
/// differ: the oracle's leg 1 reads this file and fails on a difference, so the
/// two headers must not contradict each other about the conventions.
const FERROAN_HEADER: &str = "\
# fixtures/money-store/ferroan-rows.txt
# Written by crates/ferroan-money/src/mysql_tests.rs in
# the_store_writes_the_family_the_oracle_reads, over the container
# `cargo xtask money cross` started, and read back by
# tools/money-store-oracle in its leg 1. Q38a.
# Pin10 OpenSim-Tranquillity 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
#
# The rows are the ones the Rust store wrote, of the two id families it owns and
# nothing else: balances.user, userinfo.user and totalsales.user under
# 38a00000-0000-4000-8000-, transactions.UUID under 38b00000-0000-4000-8000-.
#
# One line per row, cells '|' separated, the whole line sorted in ordinal order
# so the comparison is stable. A NULL cell is the literal \\N. Every cell of this
# family is non-NULL, so no \\N appears here and the pin's NULL-to-empty
# substitutions at 1491-1496 cannot make the two readings of a row differ.
#
# The userinfo.pass column is omitted from every userinfo line: it holds a
# password hash, and AGENTS.md section 4 keeps one out of every fixture, log
# line and test expectation. The column is written to the database and to
# nothing else.
#
# The totalsales.UUID cell is omitted from every totalsales line: addTotalSale
# 1242 makes it with UUID.Random(), so neither side can predict it and recording
# it would make this file differ on every run.
#
# Column order:
#   balances|user|balance|status|type
#   transactions|UUID|sender|receiver|amount|senderBalance|receiverBalance|objectUUID|objectName|regionHandle|regionUUID|type|time|secure|status|commonName|description
#   totalsales|user|objectUUID|type|TotalCount|TotalAmount|time
#   userinfo|user|simip|avatar|type|class|serverurl
";

/// One recording: the file, the header this side writes when it writes one, and
/// whether this run may overwrite one that is already there.
struct Recording {
    path: std::path::PathBuf,
    /// The header to write under, or `None` for a file whose writer is the other
    /// side. `record` compares one of those and refuses to author it.
    header: Option<&'static str>,
    overwrite: bool,
}

/// Write [`Recording`]'s lines under its header, or compare them against the file
/// that is already there, and answer with the recording's lines.
///
/// The rule is: present, compare and fail on a difference; absent and given a
/// header, write; absent and given none, refuse. A difference is a failure and not
/// a note, because the two files are the whole evidence that the store and the
/// pin's manager agree about the rows.
///
/// Only a recording with a header may be written, and `header` is `None` for the
/// one the pin's manager writes. An absent recording of that kind is a refusal and
/// not something to author: the only lines this side has for it are its own
/// reading of the rows the recording is meant to check, so writing them would
/// compare the store against itself and pass whatever the store did. The oracle
/// refuses the same way, in `ReadRecording` in `tools/money-store-oracle/Program.cs`,
/// which throws when `oracle-rows.txt` is missing and names the command that would
/// have written it.
fn record(recording: &Recording, lines: &[String]) -> Result<Vec<String>, StoreError> {
    if recording.overwrite || !recording.path.is_file() {
        let Some(header) = recording.header else {
            return Err(StoreError::Input(format!(
                "{} is absent, and its writer is the pin's manager and not this side, \
                 so there is no recording for this leg to read back: run \
                 `cargo xtask money cross`, which runs the oracle's leg before this \
                 one. This side does not author the file from its own reading of \
                 the rows, because that would compare the store against itself.",
                file_name(&recording.path)
            )));
        };
        let mut text = String::from(header);
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        std::fs::write(&recording.path, text)
            .map_err(|error| StoreError::Input(format!("could not write {error:?}")))?;
        println!(
            "money-store: wrote {} with {} rows",
            file_name(&recording.path),
            lines.len()
        );
        return Ok(lines.to_vec());
    }
    let recorded = read_recording(&recording.path)?;
    // The comparison is over the four tables' rows and nothing else.
    // `oracle-rows.txt` also carries one `verdict|method|subject|true|false`
    // line per boolean the pin answered in leg 2, and this module reproduces
    // none of them: they are the pin's own answers, not rows a read of the
    // tables can produce. So the rows are compared and the count passed over is
    // reported, rather than the two lists being compared element for element and
    // failing at the first verdict line. `ferroan-rows.txt` carries no such
    // line, so for it the filter is the identity.
    let rows = rows_of(&recorded);
    if let Some((index, was, now)) = first_difference(&rows, lines) {
        return Err(StoreError::Input(format!(
            "{} disagrees at row {}: the recording has {was:?} and this run read {now:?}",
            file_name(&recording.path),
            index + 1
        )));
    }
    println!(
        "money-store: {} agrees on {} rows and passes over {} non-row lines",
        file_name(&recording.path),
        lines.len(),
        recorded.len() - rows.len()
    );
    Ok(recorded)
}

/// Read a recording back: the `#` lines are its header and the blank ones are
/// neither.
fn read_recording(path: &std::path::Path) -> Result<Vec<String>, StoreError> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        StoreError::Input(format!("could not read {}: {error}", path.display()))
    })?;
    Ok(text
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(str::to_owned)
        .collect())
}

/// The first line the two recordings do not agree on, with both texts and the
/// index it was found at.
fn first_difference<'a>(was: &'a [String], now: &'a [String]) -> Option<(usize, &'a str, &'a str)> {
    (0..was.len().max(now.len())).find_map(|index| {
        let before = was
            .get(index)
            .map(String::as_str)
            .unwrap_or("<end of file>");
        let after = now
            .get(index)
            .map(String::as_str)
            .unwrap_or("<end of file>");
        (before != after).then_some((index, before, after))
    })
}

/// A recording's file name, for a log line that need not carry the whole path.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "<unnamed>".to_owned())
}

/// Whether a recorded line is one of the four tables' rows.
///
/// `oracle-rows.txt` also carries one `verdict|method|subject|true|false` line
/// per boolean the pin answered in leg 2, and those are not rows: the oracle
/// prints them and this module skips them, reporting how many it skipped so a run
/// cannot quietly skip more than it meant to.
fn is_row(line: &str) -> bool {
    let first = line.split('|').next().unwrap_or_default();
    [
        schema::BALANCES,
        schema::TRANSACTIONS,
        schema::TOTAL_SALES,
        schema::USER_INFO,
    ]
    .contains(&first)
}

/// One cell of a recorded line, or an error naming the line.
fn cell_at<'a>(cells: &[&'a str], index: usize, line: &str) -> Result<&'a str, StoreError> {
    cells.get(index).copied().ok_or_else(|| {
        StoreError::Input(format!(
            "a recorded row holds {} cells and no cell {index}: {line}",
            cells.len()
        ))
    })
}

/// One integer cell of a recorded line.
fn int_at(cells: &[&str], index: usize, line: &str) -> Result<i32, StoreError> {
    let text = cell_at(cells, index, line)?;
    text.parse::<i32>().map_err(|_| {
        StoreError::Input(format!(
            "cell {index} of a recorded row is not an integer: {text}"
        ))
    })
}

/// Write the store's own family, record it, and leave the rows in place.
///
/// This is the third leg of `cargo xtask money cross`. The fourth is the pin's
/// manager reading these rows back through its own `getBalance`,
/// `FetchTransaction(UUID)`, `FetchTransaction(string, int, int, uint, uint)`,
/// `getTransactionNum` and `fetchUserInfo`, and failing on any difference, so the
/// family is not cleaned at the end: the container that leg started is removed
/// with its volumes, and the next test's [`cleanup`] takes what is left of it.
#[tokio::test]
async fn the_store_writes_the_family_the_oracle_reads() -> Result<(), StoreError> {
    let Some(dir) = oracle_gate() else {
        return Ok(());
    };
    let _serial = SERIAL.lock().await;
    let store = store().await?;
    let pool = store.mysql()?;
    cleanup(pool).await?;

    // The two revision fields `Initialise` found. Both are zero on a fresh
    // install: 109–110 and 144–145 assign them only in the branch that found the
    // table already there, so a table this build `CREATE`d leaves them at zero,
    // and they decide the shape of the two inserts below.
    println!(
        "money-store: Initialise found balances_rev {} and userinfo_rev {}",
        store.revisions().balances,
        store.revisions().user_info
    );

    let one = user_text(1);
    let two = user_text(2);
    let three = user_text(3);
    assert!(store.add_user(&one, 2500, 0, 0).await?);
    assert!(store.add_user(&two, 0, 0, 0).await?);
    assert!(store.add_user(&three, 2000, 0, 0).await?);

    // `addUserInfo` at `userinfo_rev` 0 writes four columns and drops the `type`,
    // `class` and `serverurl` it is given, so the recorded row shows the column
    // defaults and not the 8, 3 and URL [`user_info`] supplies. The pin's own
    // `addUserInfo` branches on the same field at 1630 and does the same against
    // a database it created itself, so this is the pin's behaviour on a fresh
    // install and not a divergence from it.
    assert!(store.add_user_info(&user_info(1)).await?);

    // Three transactions, all from user 1 to user 2, so that one page read covers
    // the family: 1521 and 1588 both filter `sender = ? OR receiver = ?`. Two of
    // the three are transferred and the third is left pending, which puts a `-1`
    // `senderBalance` into the recorded family beside a real one — the value
    // `addTransaction` 1366–1367 binds for both balance columns.
    assert!(store.add_transaction(&pending(1, 250, TIME)).await?);
    assert!(store.add_transaction(&pending(2, 300, TIME + 100)).await?);
    assert!(store.add_transaction(&pending(3, 50, TIME + 200)).await?);
    assert!(store.withdraw_money(trans_id(1), &one, 250).await?);
    assert!(store.give_money(trans_id(1), &two, 250).await?);
    assert!(store.withdraw_money(trans_id(2), &one, 300).await?);
    assert!(store.give_money(trans_id(2), &two, 300).await?);

    // One sales group, for the balance the two transfers above left user 2 with.
    // `setTotalSale` rather than `addTotalSale` because it is the one the service
    // calls; with no row in the group it falls through to `addTotalSale` (1334)
    // and makes one.
    assert!(
        store
            .set_total_sale(&two, Some(UUID_ZERO), 0, 2, 550, TIME + 300)
            .await?
    );

    let lines = family_lines(pool, FAMILY, TRANS_FAMILY).await?;
    // This is the one recording this side authors: the file is `ferroan-rows.txt`,
    // whose writer is this test, and the oracle's leg 1 reads it back and fails on
    // a difference.
    record(
        &Recording {
            path: dir.join("ferroan-rows.txt"),
            header: Some(FERROAN_HEADER),
            overwrite: recording_write(),
        },
        &lines,
    )?;
    Ok(())
}

/// Read the pin's family back through the store and compare it with what the pin
/// recorded.
///
/// This is the fifth leg of `cargo xtask money cross`, and the fourth is the
/// oracle writing `fixtures/money-store/oracle-rows.txt`. Both the recording and
/// the store's own methods are driven over the same rows: [`family_lines`] reads
/// the three cells no public method reaches, and each recorded line below is then
/// answered through `get_balance`, `fetch_transaction` or `fetch_user_info` so the
/// recording is checked from the public side and not only from the SQL.
///
/// An absent `oracle-rows.txt` fails this leg and is not authored by it. The file's
/// writer is the oracle's leg, which the chain runs before this one, and the only
/// lines this side has for it are `rows` — the store's own reading of the family
/// the recording is meant to check — so a run that wrote them and then compared
/// them would compare the store against itself and pass whatever the store did.
/// [`record`] answers [`StoreError::Input`] for a recording with no header, which
/// is what this leg passes; [`a_recording_with_no_header_is_refused_when_absent_and_not_written`]
/// witnesses that refusal without a database.
///
/// Nothing is deleted. Every row this test reads belongs to [`ORACLE_FAMILY`],
/// which the oracle's leg 2 deletes before it writes, and [`cleanup`] would take
/// the subject away; the container `cargo xtask money cross` starts for this chain
/// is fresh.
///
/// [`UserInfo::psw_hash`] is compared against nothing and printed by nothing. It
/// is the `userinfo.pass` column, a password hash, and AGENTS.md section 4 keeps
/// one out of a test expectation; the column is read by
/// [`MoneyStore::fetch_user_info`] and left unread here, which is why the
/// recording omits it too.
#[tokio::test]
async fn the_store_reads_what_the_oracle_wrote() -> Result<(), StoreError> {
    let Some(dir) = oracle_gate() else {
        return Ok(());
    };
    let _serial = SERIAL.lock().await;
    let store = store().await?;

    let path = dir.join("oracle-rows.txt");

    // The store's own reading of the same family, over the same column order and
    // the same sort.
    let rows = family_lines(store.mysql()?, ORACLE_FAMILY, ORACLE_TRANS_FAMILY).await?;
    // Never an overwrite, and never a write: the file's writer is the oracle, and
    // replacing it with the store's reading would bake a divergence into the
    // recording instead of reporting one. `cargo xtask money cross --write` sets
    // `FERROAN_MONEY_FIXTURE_WRITE`, which this leg does not read, and the oracle
    // rewrites the file in the leg before this one. `header: None` is what makes
    // an absent file an error rather than a file this run authors.
    let recorded = record(
        &Recording {
            path: path.clone(),
            header: None,
            overwrite: false,
        },
        &rows,
    )?;

    let mut balances = 0usize;
    let mut transactions = 0usize;
    let mut user_infos = 0usize;
    let mut sales = 0usize;
    for line in &rows {
        let cells: Vec<&str> = line.split('|').collect();
        match cells[0] {
            schema::BALANCES => {
                let balance = store.get_balance(cell_at(&cells, 1, line)?).await?;
                assert_eq!(balance, Balance::Amount(int_at(&cells, 2, line)?), "{line}");
                // `status` and `type` are the two columns `getBalance` 980–1015
                // does not return, so they are compared by the raw read above and
                // by nothing else.
                balances += 1;
            }
            schema::TRANSACTIONS => {
                let text = cell_at(&cells, 1, line)?;
                let Ok(trans_uuid) = Uuid::parse_str(text) else {
                    return Err(StoreError::Input(format!("{text} is not a UUID")));
                };
                let row = fetched(store, trans_uuid).await?;
                assert_eq!(row.trans_uuid, trans_uuid, "{line}");
                assert_eq!(row.sender, cell_at(&cells, 2, line)?, "{line}");
                assert_eq!(row.receiver, cell_at(&cells, 3, line)?, "{line}");
                assert_eq!(row.amount, int_at(&cells, 4, line)?, "{line}");
                assert_eq!(row.sender_balance, int_at(&cells, 5, line)?, "{line}");
                assert_eq!(row.receiver_balance, int_at(&cells, 6, line)?, "{line}");
                assert_eq!(row.object_uuid, cell_at(&cells, 7, line)?, "{line}");
                assert_eq!(row.object_name, cell_at(&cells, 8, line)?, "{line}");
                assert_eq!(row.region_handle, cell_at(&cells, 9, line)?, "{line}");
                assert_eq!(row.region_uuid, cell_at(&cells, 10, line)?, "{line}");
                assert_eq!(row.r#type, int_at(&cells, 11, line)?, "{line}");
                assert_eq!(row.time, int_at(&cells, 12, line)?, "{line}");
                assert_eq!(row.secure_code, cell_at(&cells, 13, line)?, "{line}");
                assert_eq!(row.status, int_at(&cells, 14, line)?, "{line}");
                assert_eq!(row.common_name, cell_at(&cells, 15, line)?, "{line}");
                assert_eq!(row.description, cell_at(&cells, 16, line)?, "{line}");
                transactions += 1;
            }
            schema::USER_INFO => {
                let info = fetched_user_info(store, cell_at(&cells, 1, line)?).await?;
                assert_eq!(info.user_id, cell_at(&cells, 1, line)?, "{line}");
                assert_eq!(info.sim_ip, cell_at(&cells, 2, line)?, "{line}");
                assert_eq!(info.avatar, cell_at(&cells, 3, line)?, "{line}");
                assert_eq!(info.r#type, int_at(&cells, 4, line)?, "{line}");
                assert_eq!(info.class, int_at(&cells, 5, line)?, "{line}");
                assert_eq!(info.server_url, cell_at(&cells, 6, line)?, "{line}");
                user_infos += 1;
            }
            // `totalsales` has no read in `IMoneyManager`, so its rows are
            // compared by the raw read alone.
            _ => sales += 1,
        }
    }
    let verdicts = recorded.len() - rows_of(&recorded).len();
    println!(
        "money-store: the store answered {balances} balances, {transactions} \
         transactions and {user_infos} userinfo rows from the pin's family, read \
         {sales} totalsales rows raw, and skipped {verdicts} non-row lines"
    );
    Ok(())
}

/// The rows of a recording: the lines whose first cell is one of the four table
/// names.
fn rows_of(lines: &[String]) -> Vec<String> {
    lines.iter().filter(|line| is_row(line)).cloned().collect()
}

/// A recording with no header is refused when it is absent, and is not written.
///
/// [`the_store_reads_what_the_oracle_wrote`] passes `header: None`, so an absent
/// `oracle-rows.txt` reaches [`record`]'s refusal and not its write branch. Before
/// that leg refused, it wrote the store's own reading into the file and returned
/// `Ok`, and the assertions below it then answered the store's public methods with
/// the cells of the reading it had just written — a comparison of the store against
/// itself, which passes whatever the store did — while `xtask`'s leg verdict, which
/// scans for the skip phrase and for one passed test, reported a success.
///
/// The second half is the write leg's: [`record`] still writes for a recording it
/// was given a header for, so a fix that made it never write would fail here too.
/// This needs no database, so it runs on every `cargo test`.
#[test]
fn a_recording_with_no_header_is_refused_when_absent_and_not_written() -> Result<(), StoreError> {
    let dir = ferroan_testkit::TempDir::new("ferroan-money-absent-recording");
    let path = dir.path().join("oracle-rows.txt");
    let lines = [format!(
        "balances|{ORACLE_FAMILY}000000000001|{BALANCE}|0|0"
    )];
    match record(
        &Recording {
            path: path.clone(),
            header: None,
            overwrite: false,
        },
        &lines,
    ) {
        Err(StoreError::Input(text)) => assert!(
            text.contains("oracle-rows.txt"),
            "the refusal does not name the file it refused: {text}"
        ),
        Err(other) => {
            return Err(StoreError::Input(format!(
                "the refusal came back as {other} and not as an input error"
            )));
        }
        Ok(recorded) => {
            return Err(StoreError::Input(format!(
                "an absent recording with no header was answered Ok with {} lines",
                recorded.len()
            )));
        }
    }
    assert!(
        !path.is_file(),
        "the refused recording was written anyway: {}",
        path.display()
    );

    let written = dir.path().join("ferroan-rows.txt");
    let recorded = record(
        &Recording {
            path: written.clone(),
            header: Some("# a header this test writes\n"),
            overwrite: false,
        },
        &lines,
    )?;
    assert_eq!(
        recorded,
        lines.to_vec(),
        "record answered with what it did not write"
    );
    assert!(
        written.is_file(),
        "the recording was not written: {}",
        written.display()
    );
    dir.assert_removed();
    Ok(())
}

/// The three owned families are UUIDs of thirty-six characters, and no prefix is
/// inside another, so a cleanup keyed on one cannot delete another's rows.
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

        for (users, trans) in FAMILIES {
            let user_id = format!("{users}{n:012x}");
            let trans_id = format!("{trans}{n:012x}");
            assert_eq!(user_id.len(), 36, "{user_id}");
            assert!(Uuid::parse_str(&user_id).is_ok(), "{user_id} is not a UUID");
            assert_eq!(trans_id.len(), 36, "{trans_id}");
            assert!(
                Uuid::parse_str(&trans_id).is_ok(),
                "{trans_id} is not a UUID"
            );
        }
    }
    for (users, trans) in FAMILIES {
        for (other_users, other_trans) in FAMILIES {
            // A `LIKE` on one prefix cannot take the other's rows, and a user id
            // is never matched by a transaction prefix's `LIKE`.
            if other_users != users {
                assert!(
                    !format!("{users}000000000001").starts_with(other_users),
                    "{users} is inside {other_users}"
                );
            }
            assert!(
                !format!("{users}000000000001").starts_with(other_trans),
                "{users} is inside {other_trans}"
            );
            if other_trans != trans {
                assert!(
                    !format!("{trans}000000000001").starts_with(other_trans),
                    "{trans} is inside {other_trans}"
                );
            }
        }
    }
}
