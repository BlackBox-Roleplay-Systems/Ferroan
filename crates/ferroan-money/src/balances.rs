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

//! Balances: `getBalance`, `updateBalance`, `addUser`, `withdrawMoney` and
//! `giveMoney` (`MySQLMoneyManager.cs` 980–1162).
//!
//! # The two accounts that are not users
//!
//! The System account is the zero UUID's text, compared as a **string** at
//! 982, 1020, 1039, 1085 and 1132 and never parsed, so a caller that sends
//! another spelling of the same id — upper case, braces, a trailing space — is
//! not the System account and takes the ordinary branch. That comparison is
//! kept. The System account has no `balances` row: `getBalance` answers
//! 999,999,999 without reading, and `updateBalance` and `addUser` answer `true`
//! without writing.
//!
//! # The sufficiency clause
//!
//! `withdrawMoney` 1098–1102 and `giveMoney` 1145–1149 are each one statement
//! joining `transactions` to `balances`. The pin's join predicate is
//! `WHERE UUID = ?tranid AND user = sender AND user = ?userid`, which says
//! nothing about the balance, so two transfers from one balance both read a
//! sufficient balance in `MoneyDBService.DoTransfer` 483–486 and both debit:
//! the balance goes negative and the money is gone. The brief for this item
//! asks for that case to be a test, so [`withdraw_money`] carries
//! `AND balance >= ?`, which the join's locking read re-evaluates against
//! the latest committed row, and the second debit affects no row and reports
//! `false`.
//!
//! That is a divergence from the pin, and the only one here. It is recorded
//! under `docs/tranquillity-bugs/`. It does not close every hole: a negative
//! amount still mints money, because `balance >= -5` passes and
//! `balance - -5` credits. The pin guards the sign one layer up, at
//! `MoneyDBService.DoTransfer` 486, and Q38b ports that layer; the store keeps
//! the pin's silence about it.
//!
//! # `BEGIN;` around one statement
//!
//! Both methods build `"BEGIN;UPDATE ...;COMMIT;"`. MySQL autocommits every
//! statement outside an explicit transaction and implicitly commits before and
//! after this kind of statement inside one, so the wrapper changes nothing
//! observable, and each method here is one statement that is atomic on its own.
//! The executor parameter is generic over the pool or over a transaction a
//! caller holds, so a transfer that spans a debit and a credit — which the pin
//! does *not* make atomic, and which is the second hole in the entry above — can
//! be made one unit by the caller that needs it. That executor is the bound
//! `sqlx::Executor<'a, Database = sqlx::MySql>`, written out at every signature
//! below rather than named by a type alias: Rust will not let an alias stand in
//! for a trait bound, and a `dyn` alias would erase the pool's own type.
//!
//! # Changed rows, not matched rows
//!
//! Every method here answers from `ExecuteNonQuery() > 0`, which for MySQL is
//! the count of rows whose values *changed*, not the count that matched: a
//! write of the value a row already holds reports `false`. sqlx reports the
//! same count, so [`update_balance`], [`add_user`], [`withdraw_money`] and
//! [`give_money`] keep the pin's answers. The oracle witnesses it.

use sqlx::Row;
use uuid::Uuid;

use crate::error::StoreError;
use crate::limits::{UUID_CHARS, check_width};
use crate::schema::{BALANCES, TRANSACTIONS};
use crate::types::{Balance, SYSTEM_ID, Status};

/// `getBalance` 980–1015.
///
/// The System account answers [`Balance::System`] without reading. A statement
/// the pool cannot run is [`StoreError::Db`], because the pin's `ExecuteReader`
/// sits outside its `try` and the exception escapes; a row that cannot be read
/// as an `int` is [`Balance::Unreadable`], the pin's `-2` at 1005. No row
/// matching is [`Balance::Absent`], the pin's `-1` at 984.
pub async fn get_balance<'a, E>(exec: E, user_id: &str) -> Result<Balance, StoreError>
where
    E: sqlx::Executor<'a, Database = sqlx::MySql>,
{
    if user_id == SYSTEM_ID {
        return Ok(Balance::System);
    }
    let row = sqlx::query(&format!(
        "SELECT balance FROM {table} WHERE user = ?",
        table = BALANCES
    ))
    .bind(user_id)
    .fetch_optional(exec)
    .await?;
    let Some(row) = row else {
        return Ok(Balance::Absent);
    };
    // `Convert.ToInt32` of a cell outside an `int` throws, and the pin's
    // `catch` turns that into -2.
    match row.try_get::<i64, _>("balance") {
        Ok(balance) => match i32::try_from(balance) {
            Ok(amount) => Ok(Balance::Amount(amount)),
            Err(_) => {
                tracing::warn!(
                    target = "ferroan::money",
                    balance,
                    "a `balances.balance` cell is outside an int; the pin answers -2"
                );
                Ok(Balance::Unreadable)
            }
        },
        Err(error) => {
            tracing::warn!(
                target = "ferroan::money",
                %error,
                user_id,
                "a `balances.balance` cell could not be read; the pin answers -2"
            );
            Ok(Balance::Unreadable)
        }
    }
}

/// `updateBalance` 1018–1034: overwrite the balance.
///
/// Not an increment. `crate::migrate::update_balances_table1` (459) adds the old
/// balance to the new amount before calling it, and no other caller in the pin
/// does. The System account has no row, so the pin answers `true` without
/// writing.
pub async fn update_balance<'a, E>(exec: E, user_id: &str, amount: i32) -> Result<bool, StoreError>
where
    E: sqlx::Executor<'a, Database = sqlx::MySql>,
{
    if user_id == SYSTEM_ID {
        return Ok(true);
    }
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "balances.user",
        user_id,
    )?;
    let result = sqlx::query(&format!(
        "UPDATE {table} SET balance = ? WHERE user = ?",
        table = BALANCES
    ))
    .bind(amount)
    .bind(user_id)
    .execute(exec)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// `addUser` 1037–1068: insert a balance row.
///
/// `rev` is the pin's `balances_rev`, which `Initialise` assigns from the
/// revision it *found* and never updates (47, 110). At 4 or more the
/// four-column insert runs and `r#type` is written; below it the three-column
/// insert runs, `r#type` is dropped and the column keeps its `DEFAULT 0`. A
/// fresh install `CREATE`s at Rev.4 and leaves `balances_rev` at 0, so it takes
/// the short branch against a table that has the column. Both are the pin's
/// behaviour, carried over; see `docs/tranquillity-bugs/`.
pub async fn add_user<'a, E>(
    exec: E,
    user_id: &str,
    balance: i32,
    status: i32,
    r#type: i32,
    rev: i32,
) -> Result<bool, StoreError>
where
    E: sqlx::Executor<'a, Database = sqlx::MySql>,
{
    if user_id == SYSTEM_ID {
        return Ok(true);
    }
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "balances.user",
        user_id,
    )?;
    // One `format!` per branch, bound before the query borrows it: the
    // statement text outlives the call, so a temporary here would not.
    let sql = if rev >= 4 {
        format!(
            "INSERT INTO {table} (`user`,`balance`,`status`,`type`) VALUES (? ,? ,? ,?);",
            table = BALANCES
        )
    } else {
        format!(
            "INSERT INTO {table} (`user`,`balance`,`status`) VALUES (? ,? ,?);",
            table = BALANCES
        )
    };
    let mut query = sqlx::query(&sql).bind(user_id).bind(balance).bind(status);
    if rev >= 4 {
        query = query.bind(r#type);
    }
    let result = query.execute(exec).await?;
    Ok(result.rows_affected() > 0)
}

/// `withdrawMoney` 1078–1115: debit the sender and mark the transaction
/// pending.
///
/// The System account has no balance to debit, so the pin writes
/// `senderBalance = 0` and the pending status to the transaction alone.
///
/// The ordinary branch joins `transactions` to `balances` on
/// `balances.user = transactions.sender`, so a sender with no row matches
/// nothing and the answer is `false`. `AND balance >= ?` is Ferroan's;
/// see the module doc.
///
/// `ExecuteNonQuery() > 0` over the pin's `BEGIN;UPDATE;COMMIT;` batch reports
/// the UPDATE's changed rows, which is what `rows_affected()` reports here.
/// The oracle runs the pin's own method and records what it answers.
pub async fn withdraw_money<'a, E>(
    exec: E,
    trans_uuid: Uuid,
    sender_id: &str,
    amount: i32,
) -> Result<bool, StoreError>
where
    E: sqlx::Executor<'a, Database = sqlx::MySql>,
{
    let result = if sender_id == SYSTEM_ID {
        sqlx::query(&format!(
            "UPDATE {table} SET senderBalance = 0, status = ? WHERE UUID = ?",
            table = TRANSACTIONS
        ))
        .bind(Status::Pending.as_i32())
        .bind(trans_uuid.to_string())
        .execute(exec)
        .await?
    } else {
        check_width(
            ferroan_diag::MONEY_UUID_CHARS,
            UUID_CHARS,
            "transactions.sender",
            sender_id,
        )?;
        // The pin names its placeholders (`?amount`, `?status`, `?tranid`,
        // `?userid`) and MySqlConnector matches a name to a parameter. sqlx's
        // MySQL driver does not: a `?` is a parameter and the names are a syntax
        // error, so the statement writes bare `?` and the six binds below follow
        // the six placeholders in the order MySQL reads them — the two `amount`
        // of the SET clause, the status, the transaction id, the sender and the
        // sufficiency clause's own `amount`. The module doc's rule, and the one
        // `crates/ferroan-money/src/transactions.rs` states for its own.
        sqlx::query(&format!(
            "UPDATE {transactions},{balances} \
             SET senderBalance = balance - ?, {transactions}.status = ?, \
             balance = balance - ? \
             WHERE UUID = ? AND user = sender AND user = ? \
             AND balance >= ?",
            transactions = TRANSACTIONS,
            balances = BALANCES
        ))
        .bind(amount)
        .bind(Status::Pending.as_i32())
        .bind(amount)
        .bind(trans_uuid.to_string())
        .bind(sender_id)
        .bind(amount)
        .execute(exec)
        .await?
    };
    Ok(result.rows_affected() > 0)
}

/// `giveMoney` 1125–1162: credit the receiver and mark the transaction
/// successful.
///
/// The mirror of [`withdraw_money`]: the pin's statement is
/// `receiverBalance = balance + ?amount` and the successful status, and the
/// five binds below follow its five placeholders in order. The System branch
/// credits nothing and writes `receiverBalance = 0`.
pub async fn give_money<'a, E>(
    exec: E,
    trans_uuid: Uuid,
    receiver_id: &str,
    amount: i32,
) -> Result<bool, StoreError>
where
    E: sqlx::Executor<'a, Database = sqlx::MySql>,
{
    let result = if receiver_id == SYSTEM_ID {
        sqlx::query(&format!(
            "UPDATE {table} SET receiverBalance = 0, status = ? WHERE UUID = ?",
            table = TRANSACTIONS
        ))
        .bind(Status::Success.as_i32())
        .bind(trans_uuid.to_string())
        .execute(exec)
        .await?
    } else {
        check_width(
            ferroan_diag::MONEY_UUID_CHARS,
            UUID_CHARS,
            "transactions.receiver",
            receiver_id,
        )?;
        // Bare `?` for the same reason as [`withdraw_money`]: five parameters,
        // bound in the order the statement reads them.
        sqlx::query(&format!(
            "UPDATE {transactions},{balances} \
             SET receiverBalance = balance + ?, {transactions}.status = ?, \
             balance = balance + ? \
             WHERE UUID = ? AND user = receiver AND user = ?",
            transactions = TRANSACTIONS,
            balances = BALANCES
        ))
        .bind(amount)
        .bind(Status::Success.as_i32())
        .bind(amount)
        .bind(trans_uuid.to_string())
        .bind(receiver_id)
        .execute(exec)
        .await?
    };
    Ok(result.rows_affected() > 0)
}
