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
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Data.MySQL.MoneyData/TransactionData.cs,
//   Source/OpenSim.Data.MySQL.MoneyData/IMoneyManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Data.MySQL.MoneyData/MySQLMoneyManager.cs
//   Source/OpenSim.Data.MySQL.MoneyData/TransactionData.cs
//   Source/OpenSim.Data.MySQL.MoneyData/IMoneyManager.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The money server's store: Tranquillity's four MySQL tables, their version
//! steps, balances, transactions, the user table and total sales.
//!
//! # What the pin ships, and what that means here
//!
//! `Source/` holds one money data provider, `OpenSim.Data.MySQL.MoneyData`, and
//! one money server, `OpenSim.Server.MoneyServer`; no other database module in
//! the pin implements `IMoneyManager`. So this crate is MySQL-only: a pool
//! opened over another backend is [`StoreError::Backend`], and there is no
//! fallback to reach.
//!
//! The port is of two files, `MySQLMoneyManager.cs` (1724 lines) and
//! `TransactionData.cs`, at the revision in `docs/REFERENCES.md`. Every method
//! of `IMoneyManager` — fourteen, `IMoneyManager.cs` 34–64 — is here, plus the
//! seven the class declares that the interface does not and that this crate
//! ports: `updateBalance`, `initTotalSalesTable`, `addTotalSale`,
//! `updateTotalSale`, `setTotalSale`, `deleteTotalSalesTable` and `CheckTables`
//! 910–943, because `Initialise` and `CreateTotalSalesTable` call them.
//! `Reconnect` 949–966 is the eighth and is not ported: it swallows its own
//! exception at 961–964 and does nothing but log, and sqlx's pool reconnects
//! by itself.
//!
//! # The shape
//!
//! [`MoneyStore`] is the pin's manager: one pool, the two revision fields
//! `Initialise` leaves behind, and the fourteen methods of `IMoneyManager` plus
//! the ones `Initialise` needs. Each method is a thin call into the module that
//! holds the pin's statement, so a reader can go from a method to the C# line
//! it came from without going through a trait.
//!
//! The statements themselves are free functions over [`balances`], each taking
//! `sqlx::Executor<'a, Database = sqlx::MySql>`, which an alias cannot stand in
//! for. That is the one place this crate is not a line-for-line port: the pin
//! has one long-lived `MySqlConnection` and every method uses it, so a transfer
//! that spans a debit and a credit is two statements on one connection with no
//! transaction between them, and a crash in the middle leaves the sender
//! debited and the transaction pending. `MoneyDBService.DoTransfer` 488–497
//! is that hole, and it is recorded under `docs/tranquillity-bugs/`; the
//! executor parameter is what lets Q38b close it without changing a statement.
//!
//! # Money
//!
//! Two of the pin's holes move money, and this crate closes the one that is in
//! its own statements:
//!
//! - `withdrawMoney` 1098–1102 says nothing about the balance, so two
//!   concurrent transfers from one balance both pass `DoTransfer` 486's check
//!   and both debit. [`balances::withdraw_money`] carries
//!   `AND balance >= ?`, which the join's locking read re-evaluates, so
//!   the second debit affects no row. A test for exactly that case is in
//!   `crates/ferroan-money/src/mysql_tests.rs`.
//! - `DoTransfer` 488–494 debits the sender and then, finding the receiver has
//!   no `balances` row, returns `false` and leaves the debit in place. That is
//!   one layer up and Q38b ports it; the store reproduces the statements and
//!   records the hole.
//!
//! A negative amount still mints money through either method, because
//! `balance >= -5` passes and `balance - -5` credits. The pin guards the sign
//! at `DoTransfer` 486 and the store keeps that division.
//!
//! # Bounds
//!
//! Every width and count the pin does not bound has its own file under
//! `docs/limits/` and reports through `ferroan_diag` before it refuses:
//! `money.uuid-chars`, `money.common-name-chars`, `money.text-chars`,
//! `money.avatar-chars`, `money.simip-chars`, `money.trans-page-rows` and
//! `money.migrate-rows`. The widths are the pin's own column widths, counted in
//! characters because every one of these tables is `CHARSET=utf8`.
//!
//! # Credentials
//!
//! `userinfo.pass` holds a password hash. Nothing in this crate logs a value,
//! and a refusal names a column and its width rather than what was in it. The
//! pin does not manage to do that: `Initialise` 78 puts the whole connection
//! string — password included — into the exception it throws when the
//! connection fails, and the outer `catch` at 83–86 re-wraps it with
//! `e.ToString()`, so the string travels out of the constructor inside a
//! second exception. The manager logs nothing on that path; the only
//! `LogError` in `Initialise` is 287, on the separate table-check `try` at
//! 88–289. It is recorded under `docs/tranquillity-bugs/` and not reproduced.

pub mod balances;
pub mod error;
pub mod limits;
pub mod migrate;
pub mod schema;
pub mod totalsales;
pub mod transactions;
pub mod types;
pub mod userinfo;

#[cfg(test)]
mod mysql_tests;
#[cfg(test)]
mod tests;

pub use error::StoreError;
pub use migrate::Revisions;
pub use types::{AvatarType, Balance, Status, TransactionData, UserInfo};

use sqlx::mysql::MySqlPool;

/// The pin's `MySQLMoneyManager`: one pool, the two revision fields
/// `Initialise` leaves behind, and the store's operations.
///
/// Construct one with [`MoneyStore::open`] or [`MoneyStore::from_pool`]; both
/// run [`migrate::initialise`], so the tables exist and are at the revision
/// this build knows before any method is called.
#[derive(Debug)]
pub struct MoneyStore {
    pool: ferroan_db::Pool,
    revisions: Revisions,
}

impl MoneyStore {
    /// Connect to `connection_string` and bring the four tables up to date.
    ///
    /// The pool is opened with [`ferroan_db::Pool::connect`] and not
    /// [`ferroan_db::Pool::open`]: `open` requires a `migrations` row naming
    /// every store it is given, and the money store has none. Its version lives
    /// in each table's `TABLE_COMMENT`.
    pub async fn open(connection_string: &str) -> Result<Self, StoreError> {
        let pool = ferroan_db::Pool::connect(ferroan_db::Backend::Mysql, connection_string).await?;
        Self::from_pool(pool).await
    }

    /// Take an open pool and bring the four tables up to date.
    pub async fn from_pool(pool: ferroan_db::Pool) -> Result<Self, StoreError> {
        let mysql = pool
            .mysql()
            .ok_or_else(|| StoreError::Backend(pool.backend()))?;
        let revisions = migrate::initialise(mysql).await?;
        Ok(Self { pool, revisions })
    }

    /// The pool every statement runs over.
    pub fn pool(&self) -> &ferroan_db::Pool {
        &self.pool
    }

    /// The MySQL pool, or [`StoreError::Backend`] if there is another one.
    pub fn mysql(&self) -> Result<&MySqlPool, StoreError> {
        self.pool
            .mysql()
            .ok_or_else(|| StoreError::Backend(self.pool.backend()))
    }

    /// The backend this store's pool holds.
    pub const fn backend(&self) -> ferroan_db::Backend {
        self.pool.backend()
    }

    /// Connections in the pool, then how many of those are idle.
    pub fn occupancy(&self) -> (u32, u32) {
        self.pool.occupancy()
    }

    /// A handle that closes the pool for every holder of it.
    pub fn closer(&self) -> ferroan_db::PoolCloser {
        self.pool.closer()
    }

    /// The two revision fields `Initialise` left, 47–48.
    ///
    /// Both hold the revision the table was *found* at, not the one it is
    /// migrated to; see [`migrate`]'s module doc. [`Self::add_user`] and
    /// [`Self::add_user_info`] branch on them.
    pub const fn revisions(&self) -> Revisions {
        self.revisions
    }

    /// `getBalance` 980–1015.
    pub async fn get_balance(&self, user_id: &str) -> Result<Balance, StoreError> {
        balances::get_balance(self.mysql()?, user_id).await
    }

    /// `updateBalance` 1018–1034: overwrite a balance.
    pub async fn update_balance(&self, user_id: &str, amount: i32) -> Result<bool, StoreError> {
        balances::update_balance(self.mysql()?, user_id, amount).await
    }

    /// `addUser` 1037–1068: insert a balance row, with the `type` column or
    /// without it as [`Revisions::balances`] decides.
    pub async fn add_user(
        &self,
        user_id: &str,
        balance: i32,
        status: i32,
        r#type: i32,
    ) -> Result<bool, StoreError> {
        balances::add_user(
            self.mysql()?,
            user_id,
            balance,
            status,
            r#type,
            self.revisions.balances,
        )
        .await
    }

    /// `withdrawMoney` 1078–1115: debit the sender, mark the transaction
    /// pending.
    pub async fn withdraw_money(
        &self,
        trans_uuid: uuid::Uuid,
        sender_id: &str,
        amount: i32,
    ) -> Result<bool, StoreError> {
        balances::withdraw_money(self.mysql()?, trans_uuid, sender_id, amount).await
    }

    /// `giveMoney` 1125–1162: credit the receiver, mark the transaction
    /// successful.
    pub async fn give_money(
        &self,
        trans_uuid: uuid::Uuid,
        receiver_id: &str,
        amount: i32,
    ) -> Result<bool, StoreError> {
        balances::give_money(self.mysql()?, trans_uuid, receiver_id, amount).await
    }

    /// `addTransaction` 1347–1383.
    pub async fn add_transaction(&self, transaction: &TransactionData) -> Result<bool, StoreError> {
        transactions::add_transaction(self.mysql()?, transaction).await
    }

    /// `updateTransactionStatus` 1386–1401.
    pub async fn update_transaction_status(
        &self,
        trans_uuid: uuid::Uuid,
        status: i32,
        description: &str,
    ) -> Result<bool, StoreError> {
        transactions::update_transaction_status(self.mysql()?, trans_uuid, status, description)
            .await
    }

    /// `SetTransExpired` 1404–1421.
    pub async fn set_trans_expired(&self, dead_time: i32) -> Result<bool, StoreError> {
        transactions::set_trans_expired(self.mysql()?, dead_time).await
    }

    /// `ValidateTransfer` 1430–1460.
    pub async fn validate_transfer(
        &self,
        secure_code: &str,
        trans_uuid: uuid::Uuid,
    ) -> Result<bool, StoreError> {
        transactions::validate_transfer(self.mysql()?, secure_code, trans_uuid).await
    }

    /// `FetchTransaction(UUID)` 1463–1512.
    pub async fn fetch_transaction(
        &self,
        trans_uuid: uuid::Uuid,
    ) -> Result<Option<TransactionData>, StoreError> {
        transactions::fetch_transaction(self.mysql()?, trans_uuid).await
    }

    /// `FetchTransaction(string, int, int, uint, uint)` 1515–1579.
    pub async fn fetch_transactions(
        &self,
        user_id: &str,
        start_time: i32,
        end_time: i32,
        index: u32,
        num: u32,
    ) -> Result<Vec<TransactionData>, StoreError> {
        transactions::fetch_transactions(self.mysql()?, user_id, start_time, end_time, index, num)
            .await
    }

    /// `getTransactionNum` 1582–1613.
    pub async fn get_transaction_num(
        &self,
        user_id: &str,
        start_time: i32,
        end_time: i32,
    ) -> Result<i32, StoreError> {
        transactions::get_transaction_num(self.mysql()?, user_id, start_time, end_time).await
    }

    /// `addUserInfo` 1621–1657, with the `type`, `class` and `serverurl`
    /// columns or without them as [`Revisions::user_info`] decides.
    pub async fn add_user_info(&self, user_info: &UserInfo) -> Result<bool, StoreError> {
        userinfo::add_user_info(self.mysql()?, user_info, self.revisions.user_info).await
    }

    /// `fetchUserInfo` 1660–1700.
    pub async fn fetch_user_info(&self, user_id: &str) -> Result<Option<UserInfo>, StoreError> {
        userinfo::fetch_user_info(self.mysql()?, user_id).await
    }

    /// `updateUserInfo` 1703–1722. It does not write `avatar` or `type`.
    pub async fn update_user_info(&self, user_info: &UserInfo) -> Result<bool, StoreError> {
        userinfo::update_user_info(self.mysql()?, user_info).await
    }

    /// `initTotalSalesTable` 1170–1219: rebuild `totalsales` from
    /// `transactions`.
    pub async fn init_total_sales_table(&self) -> Result<(), StoreError> {
        totalsales::init_total_sales_table(self.mysql()?).await
    }

    /// `deleteTotalSalesTable` 1222–1235.
    pub async fn delete_total_sales_table(&self) -> Result<(), StoreError> {
        totalsales::delete_total_sales_table(self.mysql()?).await
    }

    /// `addTotalSale` 1238–1264.
    pub async fn add_total_sale(
        &self,
        user_uuid: &str,
        object_uuid: Option<&str>,
        r#type: i32,
        count: i32,
        amount: i32,
        tmstamp: i32,
    ) -> Result<bool, StoreError> {
        totalsales::add_total_sale(
            self.mysql()?,
            user_uuid,
            object_uuid,
            r#type,
            count,
            amount,
            tmstamp,
        )
        .await
    }

    /// `updateTotalSale` 1267–1287.
    pub async fn update_total_sale(
        &self,
        sale_uuid: uuid::Uuid,
        count: i32,
        amount: i32,
        tmstamp: i32,
    ) -> Result<bool, StoreError> {
        totalsales::update_total_sale(self.mysql()?, sale_uuid, count, amount, tmstamp).await
    }

    /// `setTotalSale` 1290–1339.
    pub async fn set_total_sale(
        &self,
        user_uuid: &str,
        object_uuid: Option<&str>,
        r#type: i32,
        count: i32,
        amount: i32,
        tmstamp: i32,
    ) -> Result<bool, StoreError> {
        totalsales::set_total_sale(
            self.mysql()?,
            user_uuid,
            object_uuid,
            r#type,
            count,
            amount,
            tmstamp,
        )
        .await
    }

    /// `CheckTables` 910–943, on the store's own pool.
    pub async fn check_tables(
        &self,
    ) -> Result<std::collections::BTreeMap<String, String>, StoreError> {
        migrate::check_tables(self.mysql()?).await
    }
}
