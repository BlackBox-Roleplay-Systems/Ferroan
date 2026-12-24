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

//! The user table: `addUserInfo`, `fetchUserInfo` and `updateUserInfo`
//! (`MySQLMoneyManager.cs` 1621–1722).
//!
//! # The revision field decides the columns
//!
//! [`add_user_info`] takes the pin's `userinfo_rev` and branches on it being at
//! least 3: at 3 or more it writes seven columns and the `type`, `class` and
//! `serverurl` arguments reach the table; below it it writes four and those
//! three arguments are dropped, leaving the columns at their `DEFAULT 0`,
//! `DEFAULT 0` and `DEFAULT ''`. `Initialise` assigns the field from the
//! revision it *found* and never updates it (48, 145), so a table migrated from
//! Rev.1 to Rev.3 keeps writing four columns, and a fresh install — which
//! `CREATE`s at Rev.3 — keeps writing four columns forever. That is the pin's
//! behaviour and is carried over; see `docs/tranquillity-bugs/`.
//!
//! # `avatar` and `type` are written once
//!
//! [`update_user_info`] sets `simip`, `pass`, `class` and `serverurl` and
//! nothing else (1710). An avatar's name and its type are never changed after
//! the row is made, however the caller's [`UserInfo`] differs. That is the
//! pin's statement, kept.
//!
//! # What the pin reads as absent
//!
//! [`fetch_user_info`] answers `None` for a table that does not have the
//! Rev.3 columns, because the pin's `Convert.ToInt32(r["type"])` at 1682 throws
//! on a missing column and its `catch` at 1686–1692 returns `null`. A statement
//! the pool cannot run is an error, because the pin's `ExecuteReader` at 1672
//! sits outside that `try`. A row whose `user` cell does not equal the id asked
//! for is `None` too, which is the pin's own check at 1698 and which no row can
//! fail, since the `WHERE` is on that column.
//!
//! `addUserInfo` 1628 returns `false` without writing when `Avatar` is `null`.
//! A Rust `String` is never null, so that guard has no counterpart here; a
//! caller that wants it tests [`UserInfo::avatar`] itself.

use sqlx::Row;
use sqlx::mysql::MySqlPool;

use crate::error::StoreError;
use crate::limits::{AVATAR_CHARS, SIM_IP_CHARS, TEXT_CHARS, UUID_CHARS, check_width};
use crate::schema::USER_INFO;
use crate::types::UserInfo;

/// `addUserInfo` 1621–1657: insert a user row.
///
/// `rev` is the pin's `userinfo_rev`; see the module doc.
pub async fn add_user_info(
    pool: &MySqlPool,
    user_info: &UserInfo,
    rev: i32,
) -> Result<bool, StoreError> {
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "userinfo.user",
        &user_info.user_id,
    )?;
    check_width(
        ferroan_diag::MONEY_SIM_IP_CHARS,
        SIM_IP_CHARS,
        "userinfo.simip",
        &user_info.sim_ip,
    )?;
    check_width(
        ferroan_diag::MONEY_AVATAR_CHARS,
        AVATAR_CHARS,
        "userinfo.avatar",
        &user_info.avatar,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "userinfo.pass",
        &user_info.psw_hash,
    )?;

    // One `format!` per branch, bound before the query borrows it.
    let sql = if rev >= 3 {
        format!(
            "INSERT INTO {table}(`user`,`simip`,`avatar`,`pass`,`type`,`class`,`serverurl`) VALUES\
             (?,?,?,?,?,?,?);",
            table = USER_INFO
        )
    } else {
        format!(
            "INSERT INTO {table}(`user`,`simip`,`avatar`,`pass`) VALUES(?,?,?,?);",
            table = USER_INFO
        )
    };
    let mut query = sqlx::query(&sql)
        .bind(&user_info.user_id)
        .bind(&user_info.sim_ip)
        .bind(&user_info.avatar)
        .bind(&user_info.psw_hash);
    if rev >= 3 {
        check_width(
            ferroan_diag::MONEY_TEXT_CHARS,
            TEXT_CHARS,
            "userinfo.serverurl",
            &user_info.server_url,
        )?;
        query = query
            .bind(user_info.r#type)
            .bind(user_info.class)
            .bind(&user_info.server_url);
    }
    let result = query.execute(pool).await?;
    Ok(result.rows_affected() > 0)
}

/// `fetchUserInfo` 1660–1700: one user row, or `None`.
///
/// The `pass` cell is a password hash. Nothing in this crate logs it, and
/// nothing in this crate writes it to a readout: the bounds in
/// `crates/ferroan-money/src/limits.rs` count characters and refuse, and the
/// refusal names the column and its width, never the value.
pub async fn fetch_user_info(
    pool: &MySqlPool,
    user_id: &str,
) -> Result<Option<UserInfo>, StoreError> {
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "userinfo.user",
        user_id,
    )?;
    let row = sqlx::query(&format!(
        "SELECT * FROM {table} WHERE user = ?;",
        table = USER_INFO
    ))
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };

    // Everything below is inside the pin's `try`, so a cell that will not read
    // is `null` and not an exception. A table at Rev.1 or Rev.2 has no `type`,
    // `class` or `serverurl` column, and reading a column the statement did not
    // return is that throw.
    match decode_user_info(&row) {
        Ok(user_info) if user_info.user_id == user_id => Ok(Some(user_info)),
        Ok(_) => {
            tracing::warn!(
                target = "ferroan::money",
                "a `userinfo` row whose user is not the id asked for; the pin answers null"
            );
            Ok(None)
        }
        Err(error) => {
            tracing::warn!(
                target = "ferroan::money",
                %error,
                "a `userinfo` row could not be read; the pin answers null"
            );
            Ok(None)
        }
    }
}

/// One `userinfo` row, as `fetchUserInfo` 1675–1685 builds it.
///
/// Every cell is read by name, so a table at a revision without the Rev.3
/// columns fails here and [`fetch_user_info`] answers `None`, which is the
/// pin's `catch`. The integer cells are read as `i64` and converted, as
/// `Convert.ToInt32` does.
fn decode_user_info(row: &sqlx::mysql::MySqlRow) -> Result<UserInfo, StoreError> {
    let user_id: String = row.try_get("user")?;
    let sim_ip: String = row.try_get("simip")?;
    let avatar: String = row.try_get("avatar")?;
    let psw_hash: String = row.try_get("pass")?;
    let r#type: i64 = row.try_get("type")?;
    let class: i64 = row.try_get("class")?;
    let server_url: String = row.try_get("serverurl")?;
    Ok(UserInfo {
        user_id,
        sim_ip,
        avatar,
        psw_hash,
        r#type: to_int(r#type, "userinfo.type")?,
        class: to_int(class, "userinfo.class")?,
        server_url,
    })
}

/// A cell the pin reads with `Convert.ToInt32`, as an `int`.
fn to_int(value: i64, column: &str) -> Result<i32, StoreError> {
    i32::try_from(value)
        .map_err(|_| StoreError::Input(format!("{column} holds {value}, outside an int")))
}

/// `updateUserInfo` 1703–1722: rewrite a user row's four mutable columns.
///
/// `simip`, `pass`, `class` and `serverurl` and nothing else. `avatar` and
/// `type` are not in the statement, so a changed avatar name or avatar type is
/// dropped. The pin's own statement, kept; see the module doc.
pub async fn update_user_info(pool: &MySqlPool, user_info: &UserInfo) -> Result<bool, StoreError> {
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "userinfo.user",
        &user_info.user_id,
    )?;
    check_width(
        ferroan_diag::MONEY_SIM_IP_CHARS,
        SIM_IP_CHARS,
        "userinfo.simip",
        &user_info.sim_ip,
    )?;
    check_width(
        ferroan_diag::MONEY_UUID_CHARS,
        UUID_CHARS,
        "userinfo.pass",
        &user_info.psw_hash,
    )?;
    check_width(
        ferroan_diag::MONEY_TEXT_CHARS,
        TEXT_CHARS,
        "userinfo.serverurl",
        &user_info.server_url,
    )?;

    let result = sqlx::query(&format!(
        "UPDATE {table} SET simip=?,pass=?,class=?,serverurl=? WHERE user=?;",
        table = USER_INFO
    ))
    .bind(&user_info.sim_ip)
    .bind(&user_info.psw_hash)
    .bind(user_info.class)
    .bind(&user_info.server_url)
    .bind(&user_info.user_id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
