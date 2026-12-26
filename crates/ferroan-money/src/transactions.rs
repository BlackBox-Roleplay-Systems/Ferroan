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

//! Transactions: `addTransaction`, `updateTransactionStatus`, `SetTransExpired`,
//! `ValidateTransfer`, the two `FetchTransaction` overloads and
//! `getTransactionNum` (`MySQLMoneyManager.cs` 1347–1613).
//!
//! # States
//!
//! `transactions.status` is `tinyint(1)` and four values are named in
//! `TransactionData.cs` 161–167: `SUCCESS_STATUS` 0, `PENDING_STATUS` 1,
//! `FAILED_STATUS` 2 and `ERROR_STATUS` 9. The column has no constraint and
//! every method here takes a plain `int`, so a value outside those four is
//! storable and reads back; [`crate::types::Status::from_i32`] returns `None`
//! for one rather than guessing, and [`TransactionData::status`] is that lookup.
//!
//! `addTransaction` binds whatever status the caller's [`TransactionData`]
//! holds, and [`TransactionData::default`] holds 0, which is `SUCCESS_STATUS`:
//! a transaction the pin built and never marked is a *successful* one. That is
//! why `FetchTransaction(UUID)` 1465–1466 returns a default-filled object for a
//! transaction id with no row, and why `MoneyDBService.DoTransfer` 481 tests
//! for `PENDING_STATUS` before it moves any money.
//!
//! # What is bound, and what is not
//!
//! Every value goes in as a bound parameter, as the brief for this item asks.
//! The pin does that too, with one exception worth naming: the table names in
//! these statements are the pin's private fields, never reassigned, so they are
//! constants here and interpolating one is not a route to the SQL. The pin
//! names its placeholders (`?transID`, `?sender`, …) and sqlx's MySQL driver
//! takes them positionally, so each statement here writes `?` and binds in the
//! pin's own order; the order is the only thing the name carried.
//!
//! `addTransaction` binds `-1` for `senderBalance` and `receiverBalance`
//! whatever the balances were (1366–1367). The real figures are written later,
//! by `withdrawMoney` and `giveMoney`, and a transaction that never completes
//! keeps `-1` in both — which is what [`crate::types::TransactionData`]'s
//! `sender_balance` doc records, and what makes `-1` a value a stored balance
//! can also hold.
//!
//! # Two nulls the pin distinguishes and this crate cannot
//!
//! `FetchTransaction(UUID)` 1491–1497 reads a `NULL` `objectUUID` as the zero
//! UUID's text and a `NULL` `objectName` or `description` as empty, and casts
//! the other text columns bare, so a `NULL` there leaves the field `null`. A
//! Rust `String` cannot be null; this crate reads a `NULL` in one of those
//! columns as empty and a `NULL` in an integer column as an error. Every one of
//! those columns is `NOT NULL` in every revision that has it, so the difference
//! shows only against a table a hand wrote.

use futures_util::TryStreamExt;
use sqlx::Row;
use sqlx::mysql::MySqlPool;
use uuid::Uuid;

use crate::error::StoreError;
use crate::limits::{COMMON_NAME_CHARS, TEXT_CHARS, TRANS_PAGE_ROWS, UUID_CHARS, check_width};
use crate::schema::TRANSACTIONS;
use crate::types::TransactionData;

/// `addTransaction` 1347–1383: insert one transaction row.
///
/// The pin coalesces three null fields before binding — `ObjectUUID` to the
/// zero UUID's text, `ObjectName` and `Description` to empty (1352–1354). A
/// Rust `String` is never null and [`TransactionData::default`] already holds
/// those three values, so there is nothing to coalesce; the check is on width.
///
/// `senderBalance` and `receiverBalance` are bound as `-1`, not from the
/// argument (1366–1367).
pub async fn add_transaction(
    pool: &MySqlPool,
    transaction: &TransactionData,
) -> Result<bool, StoreError> {
    let trans_uuid = transaction.trans_uuid.to_string();
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.UUID",
        &trans_uuid,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.sender",
        &transaction.sender,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.receiver",
        &transaction.receiver,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.objectUUID",
        &transaction.object_uuid,
    )?;
    check_width(
        ferroan_diag::MONEY_TEXT_CHARS,
        TEXT_CHARS,
        "transactions.objectName",
        &transaction.object_name,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.regionHandle",
        &transaction.region_handle,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.regionUUID",
        &transaction.region_uuid,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.secure",
        &transaction.secure_code,
    )?;
    check_width(
        ferroan_diag::MONEY_COMMON_NAME_CHARS,
        COMMON_NAME_CHARS,
        "transactions.commonName",
        &transaction.common_name,
    )?;
    check_width(
        ferroan_diag::MONEY_TEXT_CHARS,
        TEXT_CHARS,
        "transactions.description",
        &transaction.description,
    )?;

    let result = sqlx::query(&format!(
        "INSERT INTO {table} \
         (`UUID`,`sender`,`receiver`,`amount`,`senderBalance`,`receiverBalance`,`objectUUID`,`objectName`,\
          `regionHandle`,`regionUUID`,`type`,`time`,`secure`,`status`,`commonName`,`description`) VALUES\
          (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        table = TRANSACTIONS
    ))
    .bind(&trans_uuid)
    .bind(&transaction.sender)
    .bind(&transaction.receiver)
    .bind(transaction.amount)
    .bind(-1i32)
    .bind(-1i32)
    .bind(&transaction.object_uuid)
    .bind(&transaction.object_name)
    .bind(&transaction.region_handle)
    .bind(&transaction.region_uuid)
    .bind(transaction.r#type)
    .bind(transaction.time)
    .bind(&transaction.secure_code)
    .bind(transaction.status)
    .bind(&transaction.common_name)
    .bind(&transaction.description)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `updateTransactionStatus` 1386–1401: set a transaction's status and
/// description.
///
/// `description` is `varchar(255) DEFAULT NULL`, so an empty description is
/// written as empty and not as `NULL`; the pin binds the `string` it is given
/// and so does this.
pub async fn update_transaction_status(
    pool: &MySqlPool,
    trans_uuid: Uuid,
    status: i32,
    description: &str,
) -> Result<bool, StoreError> {
    check_width(
        ferroan_diag::MONEY_TEXT_CHARS,
        TEXT_CHARS,
        "transactions.description",
        description,
    )?;
    let result = sqlx::query(&format!(
        "UPDATE {table} SET status = ?, description = ? WHERE UUID = ?",
        table = TRANSACTIONS
    ))
    .bind(status)
    .bind(description)
    .bind(trans_uuid.to_string())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `SetTransExpired` 1404–1421: mark every transaction still pending at
/// `dead_time` as failed, with the description `expired`.
///
/// The four bound values are the pin's own: `FAILED_STATUS`, the literal
/// `"expired"`, the caller's `deadTime` and `PENDING_STATUS`. Nothing here is
/// bounded by the caller's argument beyond the deadline itself.
pub async fn set_trans_expired(pool: &MySqlPool, dead_time: i32) -> Result<bool, StoreError> {
    let result = sqlx::query(&format!(
        "UPDATE {table} SET status = ?, description = ? WHERE time <= ? AND status = ?",
        table = TRANSACTIONS
    ))
    .bind(crate::types::Status::Failed.as_i32())
    .bind("expired")
    .bind(dead_time)
    .bind(crate::types::Status::Pending.as_i32())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `ValidateTransfer` 1430–1460: whether a transaction's `secure` cell equals
/// the code the caller holds.
///
/// A transaction id with no row answers `false`: `r.Read()` is false and `bRet`
/// stays at its initial value. A `secure` cell that cannot be read as a string
/// leaves the pin's local at `string.Empty` (1449), so an empty code matches it;
/// this reads the cell as `Option<String>` and keeps that comparison, since a
/// `NULL` `secure` is not reachable — the column is `NOT NULL` from Rev.4 — but
/// an empty one is.
///
/// A statement the pool cannot run is an error here, as it is in the pin: this
/// method has no `catch` around its `ExecuteReader`.
pub async fn validate_transfer(
    pool: &MySqlPool,
    secure_code: &str,
    trans_uuid: Uuid,
) -> Result<bool, StoreError> {
    let row = sqlx::query(&format!(
        "SELECT secure FROM {table} WHERE UUID = ?",
        table = TRANSACTIONS
    ))
    .bind(trans_uuid.to_string())
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(false);
    };
    let secure: Option<String> = row.try_get("secure")?;
    Ok(secure.as_deref() == Some(secure_code))
}

/// `FetchTransaction(UUID)` 1463–1512: one transaction by its id.
///
/// Three outcomes, and the first two are the pin's one object:
///
/// - a row matched and every cell decoded, `Ok(Some(row))`;
/// - no row matched, `Ok(Some(TransactionData::absent(trans_uuid)))` — the
///   pin's `new TransactionData()` with only `TransUUID` assigned (1464–1466),
///   which reads as `SUCCESS_STATUS` and as an empty sender, receiver and
///   object, and which `MoneyDBService.DoTransfer` 481 rejects by testing for
///   `PENDING_STATUS`;
/// - a cell could not be decoded, an `Err` and not a `None`. The pin's `catch`
///   at 1498–1504 logs, closes the reader and returns `null`, and six callers
///   fetch the answer: five test it for `null` and do nothing (`MoneyDBService`
///   481 and 550, `MoneyTransactionsXmlRpcController.cs` 400, 513 and 647), and
///   the sixth reads it unguarded at 856. This reports the row instead, as
///   `fetch_transactions` does for the same `decode_row`, because an `Err` names
///   the cell and a `null` names nothing, and AGENTS.md §6 asks for structured
///   errors on database rows. The path needs a table the schema did not make:
///   `amount`, `senderBalance`, `receiverBalance`, `type` and `time` are `int`
///   and `status` is `tinyint(1)` (361–371, and no `bigint` anywhere in
///   `OpenSim.Data.MySQL.MoneyData`), so the narrowing cannot fail against one,
///   and an absent column is a table never brought to Rev.12, which
///   [`crate::MoneyStore::open`] does before it hands back a store.
///
/// A statement the pool cannot run is [`StoreError::Db`], escaping the pin's
/// `try` as an exception there.
///
/// Nothing above answers `None`, so the `Option` in this signature is a branch
/// no caller can reach: [`crate::MoneyStore::fetch_transaction`] passes it
/// through and the two `mysql_tests.rs` call sites turn it into an error message
/// that cannot print. Narrowing it to `Result<TransactionData, StoreError>` is
/// the change this wants, and Q38a reports it to the manager rather than making
/// it, the item's gates having been run on the signature as it stands.
pub async fn fetch_transaction(
    pool: &MySqlPool,
    trans_uuid: Uuid,
) -> Result<Option<TransactionData>, StoreError> {
    let row = sqlx::query(&format!(
        "SELECT * FROM {table} WHERE UUID = ?",
        table = TRANSACTIONS
    ))
    .bind(trans_uuid.to_string())
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(Some(TransactionData::absent(trans_uuid)));
    };
    decode_row(&row).map(Some)
}

/// `FetchTransaction(string, int, int, uint, uint)` 1515–1579: one user's
/// transactions in a time range, oldest first.
///
/// `num` is the pin's `retNum`, which caps how many rows the read takes. The
/// pin loops `for (int i = 0; i < retNum; i++)` and keeps every row it reads,
/// with no cap on `retNum` itself; its only caller, `MoneyDBService` 443,
/// passes 1. Ferroan refuses a page over [`TRANS_PAGE_ROWS`] rows.
///
/// A range with fewer rows than `num` answers with those rows, and an empty
/// range with an empty list, exactly as the pin's `List.ToArray()` does.
///
/// A cell that cannot be decoded is [`StoreError::Db`]. The pin logs and
/// returns `null`, discarding the rows it had already decoded; Ferroan reports
/// the row that failed, because a `null` is not a page a caller can use and
/// this crate's caller can tell it from an empty one.
pub async fn fetch_transactions(
    pool: &MySqlPool,
    user_id: &str,
    start_time: i32,
    end_time: i32,
    index: u32,
    num: u32,
) -> Result<Vec<TransactionData>, StoreError> {
    if num > TRANS_PAGE_ROWS {
        return Err(StoreError::bounded(
            ferroan_diag::MONEY_TRANS_PAGE_ROWS,
            u64::from(TRANS_PAGE_ROWS),
            u64::from(num),
            format!("a transaction page of {num} rows is over its {TRANS_PAGE_ROWS}-row bound"),
        ));
    }
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.sender",
        user_id,
    )?;

    let sql = format!(
        "SELECT * FROM {table} \
         WHERE time>=? AND time<=? AND (sender=? OR receiver=?) \
         ORDER BY time ASC LIMIT ?,?",
        table = TRANSACTIONS
    );
    let mut stream = sqlx::query(&sql)
        .bind(start_time)
        .bind(end_time)
        .bind(user_id)
        .bind(user_id)
        .bind(index)
        .bind(num)
        .fetch(pool);

    let mut rows = Vec::new();
    while rows.len() < usize::try_from(num).unwrap_or(usize::MAX) {
        let Some(row) = stream.try_next().await? else {
            break;
        };
        rows.push(decode_row(&row)?);
    }
    Ok(rows)
}

/// `getTransactionNum` 1582–1613: how many transactions one user has in a time
/// range.
///
/// The pin starts at `-1` and only replaces it when the `COUNT(*)` row reads
/// and its cell converts; a cell that will not convert leaves it at `-1`
/// (1603–1606). A statement the pool cannot run throws out of the pin, since
/// its `ExecuteReader` is outside the `try`.
pub async fn get_transaction_num(
    pool: &MySqlPool,
    user_id: &str,
    start_time: i32,
    end_time: i32,
) -> Result<i32, StoreError> {
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "transactions.sender",
        user_id,
    )?;
    let row = sqlx::query(&format!(
        "SELECT COUNT(*) AS number FROM {table} \
         WHERE time>=? AND time<=? AND (sender=? OR receiver=?)",
        table = TRANSACTIONS
    ))
    .bind(start_time)
    .bind(end_time)
    .bind(user_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(-1);
    };
    match row.try_get::<i64, _>("number") {
        Ok(number) => Ok(i32::try_from(number).unwrap_or(-1)),
        Err(_) => Ok(-1),
    }
}

/// One `SELECT *` row of `transactions`, as the pin's two `FetchTransaction`
/// overloads build it, with one field the two do not.
///
/// The integer cells are read as `i64` and converted, which is what
/// `Convert.ToInt32` does and throws outside the `int` range; the pin's `catch`
/// turns that throw into `null`, so here it is [`StoreError::Db`]. `UUID.TryParse`
/// does not throw and leaves `UUID.Empty` on a cell that is not a UUID, so an
/// unparseable id reads as the nil UUID.
///
/// `secure` is the one difference. The table has sixteen columns and neither
/// `SELECT *` overload reads `secure`: `FetchTransaction(UUID)` names fourteen
/// of them at 1479–1496 and the five-argument form fifteen at 1539–1561, so a
/// fetched pin `TransactionData` keeps the `""` its field starts with at `TransactionData.cs`
/// 48, while this reads the stored cell. Nothing at the pin can observe the
/// difference: every `SecureCode` occurrence under `Source/` writes it —
/// `MoneyDBService.cs` 288, `MoneyTransactionsXmlRpcController.cs` 122, 249,
/// 375, 493 and 598, and the `INSERT`'s own binding at 1374 — and no wire
/// format carries it, so reading one column more is not a behaviour a viewer or
/// another server can see. The oracle's leg 1 asserts the pin side of it: that
/// `FetchTransaction` answers an empty `SecureCode`.
fn decode_row(row: &sqlx::mysql::MySqlRow) -> Result<TransactionData, StoreError> {
    let uuid: String = row.try_get("UUID")?;
    let object_uuid: Option<String> = row.try_get("objectUUID")?;
    let object_name: Option<String> = row.try_get("objectName")?;
    let description: Option<String> = row.try_get("description")?;
    let sender: Option<String> = row.try_get("sender")?;
    let receiver: Option<String> = row.try_get("receiver")?;
    let common_name: Option<String> = row.try_get("commonName")?;
    let region_handle: Option<String> = row.try_get("regionHandle")?;
    let region_uuid: Option<String> = row.try_get("regionUUID")?;

    Ok(TransactionData {
        trans_uuid: Uuid::parse_str(&uuid).unwrap_or_default(),
        sender: sender.unwrap_or_default(),
        receiver: receiver.unwrap_or_default(),
        amount: int(row.try_get("amount")?)?,
        sender_balance: int(row.try_get("senderBalance")?)?,
        receiver_balance: int(row.try_get("receiverBalance")?)?,
        object_uuid: object_uuid.unwrap_or_else(|| crate::types::UUID_ZERO.to_owned()),
        object_name: object_name.unwrap_or_default(),
        region_handle: region_handle.unwrap_or_default(),
        region_uuid: region_uuid.unwrap_or_default(),
        r#type: int(row.try_get("type")?)?,
        time: int(row.try_get("time")?)?,
        status: int(row.try_get("status")?)?,
        secure_code: row.try_get("secure")?,
        common_name: common_name.unwrap_or_default(),
        description: description.unwrap_or_default(),
    })
}

/// A `transactions` integer cell, as `Convert.ToInt32` reads it.
fn int(value: i64) -> Result<i32, StoreError> {
    i32::try_from(value).map_err(|_| {
        StoreError::Input(format!(
            "a `transactions` cell holds {value}, which is outside an int"
        ))
    })
}
