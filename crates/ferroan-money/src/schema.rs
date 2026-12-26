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

//! The four tables the pin's money server uses, and the `CREATE TABLE` text it
//! gives each of them.
//!
//! The table names are the pin's private fields, defaulting to these four strings
//! and never reassigned anywhere in `MySQLMoneyManager.cs` (43–46), so they are
//! compile-time constants here and interpolating one into a statement is not a
//! way for a caller to reach the SQL. Nothing in the pin makes them configurable:
//! the manager's two constructors take a connection string and a
//! host/database/user/password/port/cpooling list, and no table name is among
//! them (54–64).
//!
//! The revision each table carries is its `TABLE_COMMENT`, `Rev.<n>`, written by
//! the `CREATE` and read back by `CheckTables` from `INFORMATION_SCHEMA.TABLES`.
//!
//! A fresh `CREATE` and a migrated table do not end up with the same column
//! order. The `CREATE` statements below write `transactions` in the order a
//! Rev.12 install has; the `ALTER ... ADD ... AFTER ...` chain at 622–866 builds
//! that order from Rev.2's seven columns by a different route, so a table the pin
//! migrated has its columns in another order. Anything that compares the two
//! compares by column name.

/// `Table_of_Balances` (43).
pub const BALANCES: &str = "balances";

/// `Table_of_UserInfo` (46).
pub const USER_INFO: &str = "userinfo";

/// `Table_of_Transactions` (44).
pub const TRANSACTIONS: &str = "transactions";

/// `Table_of_TotalSales` (45).
pub const TOTAL_SALES: &str = "totalsales";

/// The revision `CreateBalancesTable` writes (324).
pub const BALANCES_REV: i32 = 4;

/// The revision `CreateUserInfoTable` writes (346).
pub const USER_INFO_REV: i32 = 3;

/// The revision `CreateTransactionsTable` writes (377).
pub const TRANSACTIONS_REV: i32 = 12;

/// The revision `CreateTotalSalesTable` writes (399).
pub const TOTAL_SALES_REV: i32 = 3;

/// The four tables, in the order `Initialise` 88–284 checks them.
pub const TABLES: [&str; 4] = [BALANCES, USER_INFO, TRANSACTIONS, TOTAL_SALES];

/// `CreateBalancesTable` 312–328, byte for byte.
pub fn create_balances() -> String {
    format!(
        "CREATE TABLE `{BALANCES}` (\
         `user` varchar(36) NOT NULL,\
         `balance` int(10) NOT NULL,\
         `status` tinyint(2) DEFAULT NULL,\
         `type`   tinyint(2)  NOT NULL DEFAULT 0,\
         PRIMARY KEY(`user`))\
         Engine=InnoDB DEFAULT CHARSET=utf8 \
         COMMENT='Rev.{BALANCES_REV}';"
    )
}

/// `CreateUserInfoTable` 331–350, byte for byte.
pub fn create_user_info() -> String {
    format!(
        "CREATE TABLE `{USER_INFO}` (\
         `user` varchar(36) NOT NULL,\
         `simip` varchar(64) NOT NULL,\
         `avatar` varchar(50) NOT NULL,\
         `pass`  varchar(36) NOT NULL DEFAULT '',\
         `type`  tinyint(2)  NOT NULL DEFAULT 0,\
         `class` tinyint(2)  NOT NULL DEFAULT 0,\
         `serverurl` varchar(255) NOT NULL DEFAULT '',\
         PRIMARY KEY(`user`))\
         Engine=InnoDB DEFAULT CHARSET=utf8 \
         COMMENT='Rev.{USER_INFO_REV}';"
    )
}

/// `CreateTransactionsTable` 353–381, byte for byte. Note the missing space
/// between the table name and the opening parenthesis, which the other three
/// have.
pub fn create_transactions() -> String {
    format!(
        "CREATE TABLE `{TRANSACTIONS}`(\
         `UUID` varchar(36) NOT NULL,\
         `sender` varchar(36) NOT NULL,\
         `receiver` varchar(36) NOT NULL,\
         `amount` int(10) NOT NULL,\
         `senderBalance`   int(10) NOT NULL DEFAULT -1,\
         `receiverBalance` int(10) NOT NULL DEFAULT -1,\
         `objectUUID` varchar(36)  DEFAULT NULL,\
         `objectName` varchar(255) DEFAULT NULL,\
         `regionHandle` varchar(36) NOT NULL,\
         `regionUUID`   varchar(36) NOT NULL,\
         `type` int(10) NOT NULL,\
         `time` int(11) NOT NULL,\
         `secure` varchar(36) NOT NULL,\
         `status` tinyint(1)  NOT NULL,\
         `commonName` varchar(128) NOT NULL,\
         `description` varchar(255) DEFAULT NULL,\
         PRIMARY KEY(`UUID`))\
         Engine=InnoDB DEFAULT CHARSET=utf8 \
         COMMENT='Rev.{TRANSACTIONS_REV}';"
    )
}

/// `CreateTotalSalesTable` 384–403, byte for byte. The pin calls
/// `initTotalSalesTable()` at 404, after the `CREATE`; that is not part of the
/// statement and [`crate::totalsales::init_total_sales_table`] runs it
/// separately.
pub fn create_total_sales() -> String {
    format!(
        "CREATE TABLE `{TOTAL_SALES}` (\
         `UUID` varchar(36) NOT NULL,\
         `user` varchar(36) NOT NULL,\
         `objectUUID` varchar(36)  NOT NULL,\
         `type` int(10) NOT NULL,\
         `TotalCount`  int(10) NOT NULL DEFAULT 0,\
         `TotalAmount` int(10) NOT NULL DEFAULT 0,\
         `time` int(11) NOT NULL,\
         PRIMARY KEY(`UUID`))\
         Engine=InnoDB DEFAULT CHARSET=utf8 \
         COMMENT='Rev.{TOTAL_SALES_REV}';"
    )
}

/// `CREATE TABLE` text for `table`, or `None` for a name this store does not
/// create.
pub fn create_statement(table: &str) -> Option<String> {
    match table {
        BALANCES => Some(create_balances()),
        USER_INFO => Some(create_user_info()),
        TRANSACTIONS => Some(create_transactions()),
        TOTAL_SALES => Some(create_total_sales()),
        _ => None,
    }
}
