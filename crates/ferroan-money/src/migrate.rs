// Copyright (c) Contributors, http://opensimulator.org/, http://www.nsl.tuis.ac.jp/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSim Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Data.MySQL.MoneyData/MySQLMoneyManager.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The four tables and the steps that bring an older one up to date:
//! `Initialise`, `CheckTables`, `getTableVersionNum` and the seventeen
//! `Update*Table*` methods (`MySQLMoneyManager.cs` 66–290 and 412–902).
//!
//! # The revision lives in the table comment
//!
//! Each table carries its own revision as its `TABLE_COMMENT`, `Rev.<n>`, and
//! [`check_tables`] reads the four back from `INFORMATION_SCHEMA.TABLES` in one
//! query. There is no `migrations` row, so [`ferroan_db::Pool::open`], which
//! requires one, cannot open this store: the money server opens its pool with
//! [`ferroan_db::Pool::connect`] and calls [`initialise`] itself.
//!
//! # Two revision fields, and they are not the tables' revisions
//!
//! `Initialise` keeps the revision it *found* for `balances` and for `userinfo`
//! in two fields (47–48), assigned at 110 and 145 — before the `switch`, and
//! from the version the table was found at rather than the one it is migrated
//! to. Nothing reassigns them: `balances_rev` and `userinfo_rev` occur at 47,
//! 48, 110, 145, 1044, 1059, 1630 and 1646 and nowhere else, so
//!
//! - a table migrated from Rev.1 to Rev.4 leaves `balances_rev` at 1, and
//!   [`crate::balances::add_user`] writes the three-column insert forever and
//!   drops its `type` argument;
//! - a fresh install `CREATE`s at Rev.4 and Rev.3 and leaves both fields at 0,
//!   so [`crate::balances::add_user`] and [`crate::userinfo::add_user_info`]
//!   take the short branches against tables that do have the columns;
//! - the `transactions` and `totalsales` switches keep no field at all.
//!
//! [`Revisions`] is what those two fields would hold. The store carries them
//! because the pin's own writes depend on them; that the dependency is the bug
//! is recorded under `docs/tranquillity-bugs/`, not fixed here, because
//! fixing it changes what a migrated grid's next `addUser` writes.
//!
//! # `BEGIN;` around a DDL step is a no-op
//!
//! Every `Update*Table*` builds `"BEGIN;ALTER TABLE ...;COMMIT;"` and runs it
//! as one command text. MySQL implicitly commits any open transaction before
//! and after a DDL statement, so the wrapper protects nothing and makes the
//! `ALTER` atomic with nothing; sqlx cannot put DDL in a transaction at all.
//! This module sends each `ALTER` on its own. The pin's `BEGIN;` around the DML
//! of [`crate::balances::withdraw_money`] and [`crate::balances::give_money`]
//! is not built here: both send the bare `UPDATE` on the pool's autocommit.
//!
//! # What is not sent, and why it changes nothing
//!
//! The pin runs a `SELECT COUNT(*)` before each data step, and the count only
//! sizes its `string[,]`. This module streams the same rows and refuses the one
//! past [`crate::limits::MIGRATE_ROWS`], so the count is not sent.
//! `initTotalSalesTable` runs its aggregate twice and reads `FOUND_ROWS()`
//! between the runs, again only to size an array, and the row set does not
//! depend on `SQL_CALC_FOUND_ROWS`; that pair is not sent, though the statement
//! keeps the hint, because MySQL 8.4.13 still answers it (measured on the
//! oracle's container) and the pin's text stays comparable.
//!
//! The pin reads every cell of every row with `MySqlDataReader.GetString(i)`
//! and then `int.Parse` or `Convert.ToInt32` the ones it means numerically.
//! This module names the columns it reads and decodes each to its own type:
//! the same value, and not dependent on `SELECT *`'s column order, which the
//! `CREATE` statements and the `ALTER ... AFTER ...` chain do not agree on (see
//! [`crate::schema`]).
//!
//! # One divergence, on purpose
//!
//! `strip_at_suffix` (436) cuts at the first `@`, where the pin's
//! `Regex.Replace(value, @"@.+$", "")` also declines to cut when the character
//! after the `@` is a line terminator, and can cut at a *later* `@` when an
//! earlier one is followed by one. A `varchar(36)` cell holding a newline is
//! not a grid principal, and reproducing the regex's newline behaviour would
//! make the migration skip a row rather than repair it.

use std::collections::BTreeMap;

use futures_util::TryStreamExt;
use sqlx::Row;
use sqlx::mysql::MySqlPool;

use crate::balances::{add_user, get_balance, update_balance};
use crate::error::StoreError;
use crate::limits::MIGRATE_ROWS;
use crate::schema;
use crate::totalsales::{delete_total_sales_table, init_total_sales_table};
use crate::types::UserInfo;
use crate::userinfo::{add_user_info, fetch_user_info};

/// The two revision fields `Initialise` keeps, 47–48.
///
/// Both hold the revision the table was *found* at, not the one it is migrated
/// to, and nothing reassigns them; see the module doc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Revisions {
    /// `balances_rev` (47), assigned at 110. [`crate::balances::add_user`]
    /// branches on it being at least 4.
    pub balances: i32,
    /// `userinfo_rev` (48), assigned at 145.
    /// [`crate::userinfo::add_user_info`] branches on it being at least 3.
    pub user_info: i32,
}

/// The step numbers `Initialise`'s `switch` runs, as `(first, last)`.
///
/// The pin writes one `case` per version and no `default`, so a table found at
/// a version outside its table's span runs nothing at all. `transactions`
/// starts at 2 and has no `case 1:`, which is why a Rev.1 `transactions` table
/// is never migrated and [`crate::transactions::add_transaction`] then fails
/// against it.
const SPAN_BALANCES: (i32, i32) = (1, 3);
const SPAN_USER_INFO: (i32, i32) = (1, 2);
const SPAN_TRANSACTIONS: (i32, i32) = (2, 11);
const SPAN_TOTAL_SALES: (i32, i32) = (1, 2);

/// `Initialise` 66–290: create what is missing, bring what is old up to date,
/// and report the two revision fields the pin keeps.
///
/// The four tables are handled in the order the pin handles them, and one
/// table's failure aborts the rest: the pin's whole body sits in one `try`
/// whose `catch` 285–289 logs and rethrows, so a grid whose `balances`
/// migration fails never reaches its `userinfo` migration.
pub async fn initialise(pool: &MySqlPool) -> Result<Revisions, StoreError> {
    let tables = check_tables(pool).await?;
    let mut revisions = Revisions::default();

    // Balances, 94–126.
    match tables.get(schema::BALANCES) {
        None => execute(pool, &schema::create_balances()).await?,
        Some(comment) => {
            let version = table_version_num(comment.trim())?;
            revisions.balances = version;
            for step in steps(version, SPAN_BALANCES).into_iter().flatten() {
                if step == 1 {
                    update_balances_table1(pool).await?;
                } else {
                    apply_alter(pool, schema::BALANCES, step).await?;
                }
            }
        }
    }

    // UserInfo, 130–156.
    match tables.get(schema::USER_INFO) {
        None => execute(pool, &schema::create_user_info()).await?,
        Some(comment) => {
            let version = table_version_num(comment.trim())?;
            revisions.user_info = version;
            for step in steps(version, SPAN_USER_INFO).into_iter().flatten() {
                if step == 1 {
                    update_user_info_table1(pool, revisions.user_info).await?;
                } else {
                    apply_alter(pool, schema::USER_INFO, step).await?;
                }
            }
        }
    }

    // Transactions, 160–254. No revision field is kept.
    match tables.get(schema::TRANSACTIONS) {
        None => execute(pool, &schema::create_transactions()).await?,
        Some(comment) => {
            let version = table_version_num(comment.trim())?;
            for step in steps(version, SPAN_TRANSACTIONS).into_iter().flatten() {
                match step {
                    6 => update_transactions_table6(pool).await?,
                    10 => update_transactions_table10(pool).await?,
                    _ => apply_alter(pool, schema::TRANSACTIONS, step).await?,
                }
            }
        }
    }

    // TotalSales, 258–283. No revision field is kept.
    match tables.get(schema::TOTAL_SALES) {
        None => {
            execute(pool, &schema::create_total_sales()).await?;
            // `CreateTotalSalesTable` 404 calls it after the `CREATE`.
            init_total_sales_table(pool).await?;
        }
        Some(comment) => {
            let version = table_version_num(comment.trim())?;
            for step in steps(version, SPAN_TOTAL_SALES).into_iter().flatten() {
                if step == 1 {
                    update_total_sales_table1(pool).await?;
                } else {
                    apply_alter(pool, schema::TOTAL_SALES, step).await?;
                }
            }
        }
    }

    Ok(revisions)
}

/// The steps a table found at `version` runs, or none.
///
/// `version..=last` is the pin's `case version:` through its last case; a
/// version below `first` or above `last` has no case and runs nothing, which is
/// how a Rev.1 `transactions` table — `SPAN_TRANSACTIONS` starts at 2 — is left
/// exactly as it was found.
fn steps(version: i32, span: (i32, i32)) -> Option<std::ops::RangeInclusive<i32>> {
    let (first, last) = span;
    if version < first || version > last {
        return None;
    }
    Some(version..=last)
}

/// `CheckTables` 910–943: every table of the connection's own database, by
/// name, with its `TABLE_COMMENT`.
///
/// The pin binds `dbcon.Database`, the database its connection string named, as
/// `?dbname`. This asks the connection for that same name and binds it, so the
/// statement and the bound value are the pin's; the extra round trip is the
/// price of a pool, where the pin has one long-lived `MySqlConnection` whose
/// `Database` it can simply read.
///
/// The pin's `Dictionary.Add` throws on a repeated key. One schema holds one
/// row per table, so it cannot reach that here, and this keeps the row instead.
///
/// # The two cells are read as bytes
///
/// MySQL 8.4.13 reports `INFORMATION_SCHEMA.TABLES.TABLE_NAME` and
/// `TABLE_COMMENT` as `VARCHAR` carrying a binary collation, which sqlx's MySQL
/// driver calls `VARBINARY`, and a `String` is not compatible with that: reading
/// either as one fails with a `ColumnDecode` mismatch, which is how
/// `crates/ferroan-money/src/mysql_tests.rs` measured it — a run against a MySQL
/// 8.4.13 container failed on both cells before this was changed. `Vec<u8>` is
/// compatible with the same column types with or without the binary flag, so both
/// cells are read as bytes and decoded here. A name or a comment that is not
/// UTF-8 is [`StoreError::Input`], a value read from the database that this store
/// cannot carry, which is the same answer a `NULL` gets — the pin's cast to
/// `string` reaches it either way, and the wrap at 285–289 rethrows it.
///
/// `SELECT DATABASE()` is not one of the two: it carries the connection's own
/// collation and reads as a `String`.
pub async fn check_tables(pool: &MySqlPool) -> Result<BTreeMap<String, String>, StoreError> {
    let dbname: Option<String> = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(pool)
        .await?;
    let dbname = dbname.ok_or_else(|| {
        StoreError::Input(
            "the connection selects no database, so TABLE_SCHEMA matches no table".to_string(),
        )
    })?;

    let mut tables = BTreeMap::new();
    let mut stream = sqlx::query(
        "SELECT TABLE_NAME, TABLE_COMMENT FROM INFORMATION_SCHEMA.TABLES \
         WHERE TABLE_SCHEMA = ?",
    )
    .bind(&dbname)
    .fetch(pool);
    while let Some(row) = stream.try_next().await? {
        let name = utf8(
            row.try_get::<Option<Vec<u8>>, _>("TABLE_NAME")?,
            "TABLE_NAME",
        )?;
        let comment = utf8(
            row.try_get::<Option<Vec<u8>>, _>("TABLE_COMMENT")?,
            "TABLE_COMMENT",
        )?;
        tables.insert(name, comment);
    }
    Ok(tables)
}

/// One `INFORMATION_SCHEMA` cell, as text.
fn utf8(cell: Option<Vec<u8>>, column: &str) -> Result<String, StoreError> {
    let bytes = cell
        .ok_or_else(|| StoreError::Input(format!("INFORMATION_SCHEMA.TABLES.{column} is NULL")))?;
    String::from_utf8(bytes)
        .map_err(|_| StoreError::Input(format!("INFORMATION_SCHEMA.TABLES.{column} is not UTF-8")))
}

/// `getTableVersionNum` 293–305: the revision in a `TABLE_COMMENT`.
///
/// The pin's pattern is `\w+\.(?<ver>\d+)`, and a comment with no match reads
/// as 0. The workspace carries no regex crate — `crates/ferroan-regex` is
/// Ferroan's own port of the .NET engine, far more than one small parse needs
/// — so the scan is written out, and finds the same leftmost match: `\w` cannot
/// match `.`, so a match can only begin at the first character of a maximal
/// word run, and a run not followed by `.` is followed by the same character at
/// every one of its suffixes, so no shorter start can succeed where the run's
/// own start fails.
///
/// `\w` here is a letter, a decimal or `char::_`; .NET's `\w` adds combining
/// marks, which no `Rev.<n>` comment carries. `\d` is ASCII, where .NET's is
/// every Unicode decimal digit.
///
/// `Convert.ToInt32` of a digit run too long for an `int` throws and the pin
/// lets that out of `Initialise`; this returns an error for the same reason.
pub fn table_version_num(comment: &str) -> Result<i32, StoreError> {
    let chars: Vec<char> = comment.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if !is_word(chars[i]) {
            i += 1;
            continue;
        }
        while i < chars.len() && is_word(chars[i]) {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '.' {
            continue;
        }
        let digits = i + 1;
        let mut end = digits;
        while end < chars.len() && chars[end].is_ascii_digit() {
            end += 1;
        }
        if end == digits {
            continue;
        }
        let text: String = chars[digits..end].iter().collect();
        return text.parse().map_err(|_| {
            StoreError::Input(format!(
                "the table comment `{comment}` holds the revision `{text}`, \
                 which is outside an int"
            ))
        });
    }
    Ok(0)
}

/// Whether `c` is one of .NET's `\w` for the purpose of a table comment.
///
/// Not a `const fn`: `char::is_alphanumeric` is not, and the scan runs once per
/// table comment.
fn is_word(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// The `ALTER TABLE` text of one version step, without the pin's `BEGIN;` and
/// `COMMIT;` around it.
///
/// `step` is the method number the pin's `switch` names, not the revision the
/// step writes: step *n* writes `Rev.(n+1)`, for all four tables.
/// `UpdateBalancesTable2` 488–500 adds nothing and writes `Rev.3`, while
/// `UpdateTransactionsTable2` 622–630 adds `objectUUID` and also writes
/// `Rev.3`. The double spaces inside the clauses are the pin's.
///
/// Steps 6 and 10 of `transactions` and step 1 of `balances`, `userinfo` and
/// `totalsales` are the data steps, whose rewrite runs first; this returns
/// only the `ALTER` that closes them.
pub fn alter_step(table: &str, step: i32) -> Option<String> {
    let clause = match (table, step) {
        (schema::BALANCES, 1) | (schema::USER_INFO, 1) => "",
        (schema::BALANCES, 2) => "MODIFY COLUMN `user` varchar(36) NOT NULL,",
        (schema::BALANCES, 3) => "ADD `type`  tinyint(2) NOT NULL DEFAULT 0 AFTER `status`,",
        (schema::USER_INFO, 2) => {
            "MODIFY COLUMN `user` varchar(36) NOT NULL,\
             MODIFY COLUMN `pass` varchar(36) NOT NULL DEFAULT '',\
             ADD `type`  tinyint(2) NOT NULL DEFAULT 0 AFTER `pass`,\
             ADD `class` tinyint(2) NOT NULL DEFAULT 0 AFTER `type`,\
             ADD `serverurl` varchar(255) NOT NULL DEFAULT '' AFTER `class`,"
        }
        (schema::TRANSACTIONS, 2) => "ADD(`objectUUID` varchar(36) DEFAULT NULL AFTER `amount`),",
        (schema::TRANSACTIONS, 3) => "ADD(`secure` varchar(36) NOT NULL AFTER `time`),",
        (schema::TRANSACTIONS, 4) => "ADD(`regionHandle` varchar(36) NOT NULL AFTER `objectUUID`),",
        (schema::TRANSACTIONS, 5) => "ADD(`commonName` varchar(128) NOT NULL AFTER `status`),",
        (schema::TRANSACTIONS, 6) => "",
        (schema::TRANSACTIONS, 7) => {
            "ADD `objectName` varchar(255) DEFAULT NULL AFTER `objectUUID`,"
        }
        (schema::TRANSACTIONS, 8) => {
            "ADD `senderBalance`   int(10) NOT NULL DEFAULT -1 AFTER `amount`,\
             ADD `receiverBalance` int(10) NOT NULL DEFAULT -1 AFTER `senderBalance`,"
        }
        (schema::TRANSACTIONS, 9) => {
            "MODIFY COLUMN `sender`   varchar(36) NOT NULL,\
             MODIFY COLUMN `receiver` varchar(36) NOT NULL,"
        }
        (schema::TRANSACTIONS, 10) => "",
        (schema::TRANSACTIONS, 11) => "ADD `regionUUID` varchar(36) NOT NULL AFTER `regionHandle`,",
        (schema::TOTAL_SALES, 1) => "ADD `time` int(11) NOT NULL AFTER `TotalAmount`,",
        (schema::TOTAL_SALES, 2) => "MODIFY COLUMN `user` varchar(36) NOT NULL,",
        _ => return None,
    };
    Some(format!(
        "ALTER TABLE `{table}` {clause}COMMENT = 'Rev.{revision}'",
        revision = step + 1
    ))
}

/// Run one step's `ALTER`.
async fn apply_alter(pool: &MySqlPool, table: &str, step: i32) -> Result<(), StoreError> {
    let Some(sql) = alter_step(table, step) else {
        return Err(StoreError::Input(format!(
            "no version step {step} for `{table}`"
        )));
    };
    execute(pool, &sql).await?;
    Ok(())
}

/// Send one statement over the text protocol, so a DDL statement is not
/// prepared.
///
/// The row count is dropped: a `CREATE TABLE` or an `ALTER TABLE` has none to
/// read, and the pin's `ExecuteNonQuery()` result is discarded at every one of
/// the seventeen `Update*Table*` methods too.
async fn execute(pool: &MySqlPool, sql: &str) -> Result<(), StoreError> {
    sqlx::raw_sql(sql).execute(pool).await?;
    Ok(())
}

/// Refuse a data step that has already read `len` rows.
///
/// The check runs before the row is decoded, as the streaming reads in
/// `crates/ferroan-services/src/inventory/store.rs` run theirs, so a database
/// that answers without end cannot make the migration allocate without end. The
/// test is `>=` and not `==`: a caller that ever passes a count the loop did not
/// walk up one row at a time still meets the bound. The readout's observed value
/// is the row the step would read next.
fn refuse_past_migrate_rows(len: usize) -> Result<(), StoreError> {
    if len >= MIGRATE_ROWS {
        let would_read = len.saturating_add(1);
        return Err(StoreError::bounded(
            ferroan_diag::MONEY_MIGRATE_ROWS,
            MIGRATE_ROWS as u64,
            would_read as u64,
            format!(
                "a version step would read {would_read} rows, \
                 over its {MIGRATE_ROWS}-row bound"
            ),
        ));
    }
    Ok(())
}

/// `Regex.Replace(value, @"@.+$", "")`, as a cut at the first `@`.
///
/// `None` means the pin's regex did not match and the row is one whose `user`
/// is already a bare UUID, which both the conversion loop (443) and the delete
/// loop (466) skip. See the module doc for the newline divergence.
fn strip_at_suffix(value: &str) -> Option<&str> {
    value.find('@').map(|at| &value[..at])
}

/// The three cells `UpdateBalancesTable1` reads out of a Rev.1 `balances` row.
struct BalanceRow {
    user: String,
    balance: i64,
    status: Option<i64>,
}

/// `UpdateBalancesTable1` 412–485.
///
/// A Rev.1 `balances` row whose `user` carried an `@` suffix is a grid
/// principal rather than a UUID. Its balance is folded into the row the
/// stripped id already has, or a new one is made for it, and the raw row is
/// then deleted.
///
/// The pin materialises every row first and reads the array twice — once to
/// convert, once to delete — and stops converting on the first row whose
/// write reported false, deleting nothing at all unless every conversion
/// succeeded (456, 461). This collects the same rows under
/// [`MIGRATE_ROWS`] and does the same two passes.
async fn update_balances_table1(pool: &MySqlPool) -> Result<(), StoreError> {
    let mut rows: Vec<BalanceRow> = Vec::new();
    let sql = format!(
        "SELECT `user`, `balance`, `status` FROM {}",
        schema::BALANCES
    );
    let mut stream = sqlx::query(&sql).fetch(pool);
    while let Some(row) = stream.try_next().await? {
        refuse_past_migrate_rows(rows.len())?;
        rows.push(BalanceRow {
            user: row.try_get("user")?,
            balance: row.try_get("balance")?,
            status: row.try_get("status")?,
        });
    }

    let mut updated = true;
    for row in &rows {
        let Some(uuid) = strip_at_suffix(&row.user) else {
            continue;
        };
        let amount = to_int(row.balance, "balances.balance")?;
        // `getBalance` answers -2 rather than throwing (1002–1006), so its
        // sentinel is what the pin's `balance >= 0` at 447 compares.
        // `getBalance` 991 sits outside its own `try`, so a statement the pool
        // cannot run throws here exactly as it does at 446; the -2 a *row* fails
        // to read as still arrives as a sentinel.
        let balance = get_balance(pool, uuid).await?;
        if balance.pin_sentinel() >= 0 {
            let total = amount.checked_add(balance.pin_sentinel()).ok_or_else(|| {
                StoreError::Input(format!(
                    "folding the balance of `{uuid}` into `{}` overflows an int",
                    row.user
                ))
            })?;
            updated = update_balance(pool, uuid, total).await?;
        } else {
            // `addUser(uuid, amount, int.Parse(row[i,2]), 0)` at 454, with
            // `balances_rev` still at the version found: the migration has not
            // written Rev.4 yet, so the three-column insert is the pin's own.
            let status = to_int(
                row.status.ok_or_else(|| {
                    StoreError::Input(format!(
                        "the `status` of `{}` is NULL, which the pin's int.Parse rejects",
                        row.user
                    ))
                })?,
                "balances.status",
            )?;
            updated = add_user(pool, uuid, amount, status, 0, 0).await?;
        }
        if !updated {
            break;
        }
    }

    if updated {
        for row in &rows {
            if strip_at_suffix(&row.user).is_none() {
                continue;
            }
            // The delete binds the raw cell, suffix included (470).
            sqlx::query(&format!("DELETE FROM {} WHERE user = ?", schema::BALANCES))
                .bind(&row.user)
                .execute(pool)
                .await?;
        }
        apply_alter(pool, schema::BALANCES, 1).await?;
    }
    Ok(())
}

/// The four cells `UpdateUserInfoTable1` reads out of a Rev.1 `userinfo` row.
struct UserInfoRow {
    user: String,
    sim_ip: String,
    avatar: String,
    psw_hash: String,
}

/// `UpdateUserInfoTable1` 522–594.
///
/// The same shape as [`update_balances_table1`], with one difference the pin
/// keeps: a stripped id that already has a `userinfo` row is left alone and
/// does not clear `updatedb` (568–575), so a table holding both a bare id and
/// its `@`-suffixed twin still gets the twin deleted.
///
/// `rev` is `userinfo_rev` at this point, the version found, which is what
/// [`add_user_info`] branches on.
async fn update_user_info_table1(pool: &MySqlPool, rev: i32) -> Result<(), StoreError> {
    let mut rows: Vec<UserInfoRow> = Vec::new();
    let sql = format!(
        "SELECT `user`, `simip`, `avatar`, `pass` FROM {}",
        schema::USER_INFO
    );
    let mut stream = sqlx::query(&sql).fetch(pool);
    while let Some(row) = stream.try_next().await? {
        refuse_past_migrate_rows(rows.len())?;
        rows.push(UserInfoRow {
            user: row.try_get("user")?,
            sim_ip: row.try_get("simip")?,
            avatar: row.try_get("avatar")?,
            psw_hash: row.try_get("pass")?,
        });
    }

    let mut updated = true;
    for row in &rows {
        let Some(uuid) = strip_at_suffix(&row.user) else {
            continue;
        };
        // `fetchUserInfo` catches everything and answers null (1694–1697), so
        // a read that fails here reads as "no row" and the pin adds one. The
        // warning keeps the failure visible; the migration still proceeds.
        // Unlike the balances step there is no `break` (551–576), so every
        // row is visited and `updated` ends up holding the last write's answer.
        let existing = match fetch_user_info(pool, uuid).await {
            Ok(existing) => existing,
            Err(error) => {
                tracing::warn!(
                    target = "ferroan::money",
                    %error,
                    "the userinfo migration could not read `{uuid}`; the pin reads it as absent"
                );
                None
            }
        };
        if existing.is_some() {
            continue;
        }
        updated = add_user_info(
            pool,
            &UserInfo {
                user_id: uuid.to_owned(),
                sim_ip: row.sim_ip.clone(),
                avatar: row.avatar.clone(),
                psw_hash: row.psw_hash.clone(),
                ..UserInfo::default()
            },
            rev,
        )
        .await?;
    }

    if updated {
        for row in &rows {
            if strip_at_suffix(&row.user).is_none() {
                continue;
            }
            sqlx::query(&format!("DELETE FROM {} WHERE user = ?", schema::USER_INFO))
                .bind(&row.user)
                .execute(pool)
                .await?;
        }
        apply_alter(pool, schema::USER_INFO, 1).await?;
    }
    Ok(())
}

/// `UpdateTransactionsTable6` 694–741.
///
/// Rev.6 stored the grid principal in `sender` and `receiver`; this rewrites
/// both to the bare UUID. The `WHERE` binds the raw `UUID` cell, which the
/// rewrite does not touch (723).
async fn update_transactions_table6(pool: &MySqlPool) -> Result<(), StoreError> {
    let mut rows: Vec<(String, String, String)> = Vec::new();
    let sql = format!("SELECT UUID,sender,receiver FROM {}", schema::TRANSACTIONS);
    let mut stream = sqlx::query(&sql).fetch(pool);
    while let Some(row) = stream.try_next().await? {
        refuse_past_migrate_rows(rows.len())?;
        rows.push((
            row.try_get("UUID")?,
            row.try_get("sender")?,
            row.try_get("receiver")?,
        ));
    }

    for (uuid, sender, receiver) in &rows {
        sqlx::query(&format!(
            "UPDATE {table} SET sender = ? , receiver = ? WHERE UUID = ?",
            table = schema::TRANSACTIONS
        ))
        .bind(strip_at_suffix(sender).unwrap_or(sender.as_str()))
        .bind(strip_at_suffix(receiver).unwrap_or(receiver.as_str()))
        .bind(uuid)
        .execute(pool)
        .await?;
    }
    apply_alter(pool, schema::TRANSACTIONS, 6).await
}

/// `UpdateTransactionsTable10` 804–848.
///
/// A birth gift was type `1000`; this rewrites every one to `900`. The pin
/// guards the whole read and rewrite on its `SELECT COUNT(*)` being above zero
/// (814); streaming and testing the collected ids is the same condition.
async fn update_transactions_table10(pool: &MySqlPool) -> Result<(), StoreError> {
    let mut ids: Vec<String> = Vec::new();
    let sql = format!(
        "SELECT UUID FROM `{table}` WHERE type=1000",
        table = schema::TRANSACTIONS
    );
    let mut stream = sqlx::query(&sql).fetch(pool);
    while let Some(row) = stream.try_next().await? {
        refuse_past_migrate_rows(ids.len())?;
        ids.push(row.try_get("UUID")?);
    }

    for id in &ids {
        sqlx::query(&format!(
            "UPDATE `{table}` SET type=900 WHERE UUID=?",
            table = schema::TRANSACTIONS
        ))
        .bind(id)
        .execute(pool)
        .await?;
    }
    apply_alter(pool, schema::TRANSACTIONS, 10).await
}

/// `UpdateTotalSalesTable1` 872–887.
///
/// The `ALTER` comes first here, unlike the other data steps: `time` is added
/// and the table rebuilt from `transactions` before the schema is widened.
async fn update_total_sales_table1(pool: &MySqlPool) -> Result<(), StoreError> {
    apply_alter(pool, schema::TOTAL_SALES, 1).await?;
    delete_total_sales_table(pool).await?;
    init_total_sales_table(pool).await
}

/// A cell the pin reads as text and then parses, as an `int`.
///
/// `int.Parse` throws outside the `int` range and so does this.
fn to_int(value: i64, column: &str) -> Result<i32, StoreError> {
    i32::try_from(value)
        .map_err(|_| StoreError::Input(format!("{column} holds {value}, which is outside an int")))
}
#[cfg(test)]
mod tests {
    use super::{SPAN_BALANCES, SPAN_TOTAL_SALES, SPAN_TRANSACTIONS, SPAN_USER_INFO};
    use super::{refuse_past_migrate_rows, steps, strip_at_suffix};
    use crate::limits::MIGRATE_ROWS;

    /// The steps `Initialise` would run for a table found at `version`.
    fn run(version: i32, span: (i32, i32)) -> Vec<i32> {
        match steps(version, span) {
            Some(range) => range.collect(),
            None => Vec::new(),
        }
    }

    /// The pin writes one `case` per version and no `default`, so a version with
    /// no case runs nothing and a version inside the span runs every case from
    /// its own to the last.
    #[test]
    fn a_version_outside_its_tables_span_runs_no_step() {
        assert_eq!(run(1, SPAN_BALANCES), vec![1, 2, 3]);
        assert_eq!(run(2, SPAN_BALANCES), vec![2, 3]);
        assert_eq!(run(3, SPAN_BALANCES), vec![3]);
        assert!(run(0, SPAN_BALANCES).is_empty());
        assert!(run(4, SPAN_BALANCES).is_empty());

        // `Initialise` 160–254 has no `case 1:` and no `case 12:`, so a Rev.1
        // transactions table is never migrated and a Rev.12 one is already new.
        assert!(run(1, SPAN_TRANSACTIONS).is_empty());
        assert!(run(12, SPAN_TRANSACTIONS).is_empty());
        assert_eq!(run(2, SPAN_TRANSACTIONS).len(), 10);
        assert_eq!(run(11, SPAN_TRANSACTIONS), vec![11]);

        assert_eq!(run(1, SPAN_USER_INFO), vec![1, 2]);
        assert!(run(3, SPAN_USER_INFO).is_empty());

        assert_eq!(run(1, SPAN_TOTAL_SALES), vec![1, 2]);
        assert!(run(3, SPAN_TOTAL_SALES).is_empty());
    }

    /// `Regex.Replace(value, @"@.+$", "")` as a cut at the first `@`.
    #[test]
    fn the_grid_principal_suffix_is_cut_at_the_first_at() {
        assert_eq!(strip_at_suffix("abc@example.test"), Some("abc"));
        assert_eq!(strip_at_suffix("abc@"), Some("abc"));
        assert_eq!(strip_at_suffix("a@b@c"), Some("a"));
        assert_eq!(strip_at_suffix("abc"), None);
        assert_eq!(strip_at_suffix(""), None);
        // The pin's regex declines to cut when the character after the `@` is a
        // line terminator. Ferroan cuts anyway; see the module doc.
        assert_eq!(strip_at_suffix("abc@\nrest"), Some("abc"));
    }

    /// `money.migrate-rows`, on the row that crosses it and on one past it.
    #[test]
    fn the_row_bound_refuses_the_step_at_the_bound_and_past_it() {
        assert!(refuse_past_migrate_rows(0).is_ok());
        assert!(refuse_past_migrate_rows(MIGRATE_ROWS - 1).is_ok());
        assert!(refuse_past_migrate_rows(MIGRATE_ROWS).is_err());
        assert!(refuse_past_migrate_rows(MIGRATE_ROWS + 1).is_err());
    }
}
