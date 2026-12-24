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

//! Total sales: `initTotalSalesTable`, `deleteTotalSalesTable`, `addTotalSale`,
//! `updateTotalSale` and `setTotalSale` (`MySQLMoneyManager.cs` 1170–1339).
//!
//! None of the five is on the pin's `IMoneyManager` interface: the money
//! server never calls them, and they run only from `CreateTotalSalesTable` 404
//! and from `UpdateTotalSalesTable1` 872–887, both inside `Initialise`. They
//! are here because the tables are.
//!
//! # Rebuilding the table
//!
//! [`init_total_sales_table`] aggregates `transactions` by receiver, object and
//! type, keeping the rows whose sender is not the receiver and not the System
//! account and whose status is `SUCCESS_STATUS`, and feeds each group to
//! [`set_total_sale`], which either adds to the row already there or inserts
//! one. The aggregate runs over every successful transaction the grid has ever
//! recorded, so the row bound in `crates/ferroan-money/src/limits.rs` applies
//! to it as it does to the version steps.
//!
//! [`set_total_sale`] takes the **older** of the stored `time` and the incoming
//! one (1329): `if (dbtm < tmstamp) tmstamp = dbtm;`. A rebuild therefore moves
//! a row's timestamp back, never forward, and the `time` column ends up holding
//! the first sale of the group rather than the last. That is the pin's
//! comparison, kept.
//!
//! # Two divergences in the aggregate, neither of them a value
//!
//! The pin runs its aggregate twice — once with `SQL_CALC_FOUND_ROWS` and
//! `ExecuteNonQuery`, then `SELECT FOUND_ROWS()`, then the rows — and the count
//! only sizes its `string[,]`. Ferroan streams the rows under that bound, so
//! neither `FOUND_ROWS()` nor the first run is sent; `SQL_CALC_FOUND_ROWS`
//! stays in the statement text because MySQL 8.4.13 still answers it (measured
//! on the oracle's container) and the text stays comparable to the pin's.
//!
//! `SUM(amount)` is written `CAST(SUM(amount) AS SIGNED)`. `transactions.amount`
//! is `int(10)`, so the sum is an integer-valued `DECIMAL` and the cast changes
//! no value; sqlx cannot decode a `DECIMAL` cell without a decimal dependency
//! the workspace does not carry, and the pin reads the cell through
//! `MySqlDataReader.GetString` and `Convert.ToInt32` rather than as a decimal
//! either. `COUNT(*)` is already `LONGLONG` and `MIN(time)` the column's own
//! `INT`, so neither needs a cast.
//!
//! The aggregate's six cells are read **positionally**, as the pin reads them
//! (`row[i, 0]` … `row[i, 5]`), because two of them — `COUNT(*)` and the cast
//! sum — carry no column name worth binding a read to.
//!
//! # A NULL `objectUUID` breaks the rebuild
//!
//! `transactions.objectUUID` is `varchar(36) DEFAULT NULL` from Rev.3, and
//! [`init_total_sales_table`] groups by it. A group whose key is `NULL` finds no
//! row in [`set_total_sale`]'s `WHERE objectUUID = ?` — `NULL = NULL` is not
//! true — so it takes the insert branch, and `totalsales.objectUUID` is
//! `NOT NULL`, so the insert fails and with it the whole rebuild and, through
//! `Initialise` 285–289, the manager. No transaction the store writes can reach
//! it: `addTransaction` coalesces a null `ObjectUUID` to the zero UUID's text
//! (1352). A row older than that, or one a hand wrote, can.

use futures_util::TryStreamExt;
use sqlx::Row;
use sqlx::mysql::MySqlPool;
use uuid::Uuid;

use crate::error::StoreError;
use crate::limits::{MIGRATE_ROWS, UUID_CHARS, check_width};
use crate::schema::{TOTAL_SALES, TRANSACTIONS};
use crate::types::{Status, UUID_ZERO};

/// One group of [`init_total_sales_table`]'s aggregate.
struct Sale {
    receiver: String,
    object_uuid: Option<String>,
    r#type: i64,
    count: i64,
    amount: i64,
    time: i64,
}

/// `initTotalSalesTable` 1170–1219: rebuild `totalsales` from `transactions`.
///
/// The rows are streamed and refused past `MIGRATE_ROWS`, then fed to
/// [`set_total_sale`] one at a time, as the pin's loop does.
pub async fn init_total_sales_table(pool: &MySqlPool) -> Result<(), StoreError> {
    let mut sales: Vec<Sale> = Vec::new();
    let sql = format!(
        "SELECT SQL_CALC_FOUND_ROWS receiver,objectUUID,type,COUNT(*),\
         CAST(SUM(amount) AS SIGNED),MIN(time) FROM {table} \
         WHERE sender != receiver AND status = ? AND sender != ? \
         GROUP BY receiver,objectUUID,type;",
        table = TRANSACTIONS
    );
    let mut stream = sqlx::query(&sql)
        .bind(Status::Success.as_i32())
        .bind(UUID_ZERO)
        .fetch(pool);

    while let Some(row) = stream.try_next().await? {
        if sales.len() >= MIGRATE_ROWS {
            let would_read = sales.len().saturating_add(1);
            return Err(StoreError::bounded(
                ferroan_diag::MONEY_MIGRATE_ROWS,
                MIGRATE_ROWS as u64,
                would_read as u64,
                format!(
                    "the sales rebuild would read {would_read} groups, \
                     over its {MIGRATE_ROWS}-row bound"
                ),
            ));
        }
        sales.push(Sale {
            receiver: row.try_get::<String, _>(0)?,
            object_uuid: row.try_get::<Option<String>, _>(1)?,
            r#type: row.try_get::<i64, _>(2)?,
            count: row.try_get::<i64, _>(3)?,
            amount: row.try_get::<i64, _>(4)?,
            time: row.try_get::<i64, _>(5)?,
        });
    }

    for sale in &sales {
        // `setTotalSale` takes the pin's `int`s, and the pin converts the
        // aggregate's cells with `Convert.ToInt32` (1211–1215); a group whose
        // count or sum is outside an `int` throws there and takes
        // `Initialise` with it.
        set_total_sale(
            pool,
            &sale.receiver,
            sale.object_uuid.as_deref(),
            to_int(sale.r#type, "transactions.type")?,
            to_int(sale.count, "the group's COUNT(*)")?,
            to_int(sale.amount, "the group's SUM(amount)")?,
            to_int(sale.time, "the group's MIN(time)")?,
        )
        .await?;
    }
    Ok(())
}

/// An aggregate cell the pin reads with `Convert.ToInt32`, as an `int`.
fn to_int(value: i64, column: &str) -> Result<i32, StoreError> {
    i32::try_from(value)
        .map_err(|_| StoreError::Input(format!("{column} holds {value}, outside an int")))
}

/// `deleteTotalSalesTable` 1222–1235: empty the table.
///
/// The pin adds a `?status` parameter to a statement that has no placeholder,
/// which MySqlConnector accepts and ignores. This binds nothing.
pub async fn delete_total_sales_table(pool: &MySqlPool) -> Result<(), StoreError> {
    sqlx::query(&format!("DELETE FROM {table}", table = TOTAL_SALES))
        .execute(pool)
        .await?;
    Ok(())
}

/// `addTotalSale` 1238–1264: insert one sales row.
///
/// The row's `UUID` is a fresh random one, from the pin's `UUID.Random()`. The
/// pin's commented-out guard at 1241–1242 — "only transactions with an object" —
/// is not in force and is not reproduced.
pub async fn add_total_sale(
    pool: &MySqlPool,
    user_uuid: &str,
    object_uuid: Option<&str>,
    r#type: i32,
    count: i32,
    amount: i32,
    tmstamp: i32,
) -> Result<bool, StoreError> {
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "totalsales.user",
        user_uuid,
    )?;
    if let Some(object_uuid) = object_uuid {
        check_width(
            ferroan_diag::MONEY_UUID_CHARS,
            UUID_CHARS,
            "totalsales.objectUUID",
            object_uuid,
        )?;
    }
    let sale_uuid = Uuid::new_v4().to_string();
    let result = sqlx::query(&format!(
        "INSERT INTO {table} \
         (`UUID`,`user`,`objectUUID`,`type`,`TotalCount`,`TotalAmount`,`time`) VALUES\
         (?,?,?,?,?,?,?)",
        table = TOTAL_SALES
    ))
    .bind(&sale_uuid)
    .bind(user_uuid)
    .bind(object_uuid)
    .bind(r#type)
    .bind(count)
    .bind(amount)
    .bind(tmstamp)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `updateTotalSale` 1267–1287: add to a sales row.
///
/// `TotalCount` and `TotalAmount` are incremented in the statement, so two
/// rebuilds of the same group do not overwrite each other's totals; `time` is
/// overwritten with whatever [`set_total_sale`] decided.
pub async fn update_total_sale(
    pool: &MySqlPool,
    sale_uuid: Uuid,
    count: i32,
    amount: i32,
    tmstamp: i32,
) -> Result<bool, StoreError> {
    let result = sqlx::query(&format!(
        "UPDATE {table} SET TotalCount = TotalCount + ?, TotalAmount = TotalAmount + ?, time = ? \
         WHERE UUID = ?;",
        table = TOTAL_SALES
    ))
    .bind(count)
    .bind(amount)
    .bind(tmstamp)
    .bind(sale_uuid.to_string())
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `setTotalSale` 1290–1339: add to, or make, the sales row for one receiver,
/// object and type.
///
/// A row already there is found by `(user, objectUUID, type)`, which is not
/// unique — `totalsales` has no index on those three — so the read takes the
/// first and the rest of the group keeps its own row. The pin has that too.
///
/// The stored `time` wins when it is older than the incoming one (1329). A
/// stored `UUID` that is not a UUID reads as the nil UUID, from the pin's
/// `UUID.TryParse` with `saleUUID = UUID.Zero` (1327–1328), and the update then
/// matches nothing and answers `false`.
pub async fn set_total_sale(
    pool: &MySqlPool,
    user_uuid: &str,
    object_uuid: Option<&str>,
    r#type: i32,
    count: i32,
    amount: i32,
    tmstamp: i32,
) -> Result<bool, StoreError> {
    let row = sqlx::query(&format!(
        "SELECT UUID,time FROM {table} WHERE user = ? AND objectUUID = ? AND type = ?;",
        table = TOTAL_SALES
    ))
    .bind(user_uuid)
    .bind(object_uuid)
    .bind(r#type)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return add_total_sale(pool, user_uuid, object_uuid, r#type, count, amount, tmstamp).await;
    };

    let stored: String = row.try_get("UUID")?;
    let db_time: i64 = row.try_get("time")?;
    let sale_uuid = Uuid::parse_str(&stored).unwrap_or_default();
    let db_time = i32::try_from(db_time).unwrap_or(i32::MAX);
    let tmstamp = if db_time < tmstamp { db_time } else { tmstamp };
    update_total_sale(pool, sale_uuid, count, amount, tmstamp).await
}
