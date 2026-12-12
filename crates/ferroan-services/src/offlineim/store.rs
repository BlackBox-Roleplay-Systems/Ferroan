// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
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
//   Source/OpenSim.Data/IOfflineIMData.cs
//   Source/OpenSim.Data.SQLite/SQLiteOfflineIMData.cs
//   Source/OpenSim.Data.MySQL/MySQLOfflineIMData.cs
//   Source/OpenSim.Data.PGSQL/PGSQLOfflineIMData.cs
//   Source/OpenSim.Data.SQLite/SQLiteGenericTableHandler.cs
//   Source/OpenSim.Data.MySQL/MySQLGenericTableHandler.cs
//   Source/OpenSim.Data.PGSQL/PGSQLGenericTableHandler.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `im_offline` rows on SQLite, MySQL and PostgreSQL.
//!
//! The three pinned stores are generic table handlers over one realm, so the
//! column list is the `OfflineIMData` declaration: `PrincipalID`, `FromID`, and
//! the `Message` entry of its data dictionary. `ID` and `TMStamp` belong to the
//! table and are never written here. The realm is the table name and is checked
//! as an identifier before it reaches a statement.
//!
//! SQLite and MySQL write with `REPLACE INTO`, which on this table is a plain
//! insert: both key it on `ID` alone and index the two identifier columns
//! without a unique constraint, so there is nothing for `REPLACE` to replace.
//! PostgreSQL runs the generic handler's update-then-insert, and its primary key
//! is `(ID, PrincipalID, FromID)`, so the update's `WHERE` is the two identifier
//! columns the row carries. A second message from the same sender to the same
//! recipient therefore replaces the first on PostgreSQL and adds a row on the
//! other two. That is the pin's behaviour, recorded in
//! `docs/TRANQUILLITY_BUGS.md`, and this store reproduces it so a shared table
//! and a mixed grid agree.
//!
//! No statement orders the rows. `GetMessages` hands them to the reply in the
//! order the database returns, which is what the pin does and what
//! `fixtures/offlineim` records.

use ferroan_db::Pool;
use sqlx::Row;
use uuid::Uuid;

use super::message::MESSAGE_BYTE_CAP;

/// Rows one `METHOD=GET` holds for a principal. The pin reads every row the
/// table holds for that principal and builds the reply from all of them, so the
/// count reaches the allocation, the decode loop and the reply length unbounded.
/// Ferroan refuses past this, as `avatar.rows` and `groups.membership-rows` do.
/// At the shipped default every write the service makes is inside it, because
/// `[Messaging] MaxOfflineIMs` defaults to 25, so the cap fires only on rows
/// another writer left. The write cap is operator-set and unclamped, though:
/// `parse_max` takes any `i64`, so a value above this one lets the service's
/// own writes pass the read cap, and every later `GET` for such a principal is
/// refused with `METHOD=DELETE` the only way back. Clamping the write cap to
/// this one is the remedy and it is not taken here, because the pin serves that
/// configuration and a clamp would refuse stores the pin stores; the
/// interaction is recorded in the `offlineim.rows` row of LIMITS.md, and the
/// choice between that clamp and raising the read bound is D224.
///
/// The value is `ferroan_http::MAX_FIELDS` (4,096) and not a number of its own,
/// and the coupling is written down in the `offlineim.rows` row of
/// [LIMITS.md](../../../../docs/LIMITS.md) so the bound cannot move silently: a
/// change to the HTTP parser's field cap changes this one with it, and the
/// readout's `cap` and `got` move with it too. Giving the row cap its own
/// constant is the alternative, and it is a decision about whether the two
/// should be free to drift apart rather than a fix for a wrong value.
pub(crate) const MAX_ROWS: usize = ferroan_http::MAX_FIELDS;

/// Stored bytes one `METHOD=GET` returns for a principal. [`MAX_ROWS`] and
/// [`MESSAGE_BYTE_CAP`] bound each dimension and neither bounds their product,
/// which is what the rows and the reply built from them hold. Sixty-four MiB is
/// 2.6 MiB per message at the default `[Messaging] MaxOfflineIMs` of 25, and
/// the pin reads every row with no aggregate bound, so this fires on a table
/// another writer filled or on one where every message is near the per-row cap.
pub(crate) const MAX_GET_BYTES: usize = 64 * 1024 * 1024;

/// One `im_offline` row as the service reads and writes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OfflineRow {
    pub principal_id: Uuid,
    pub from_id: Uuid,
    /// The stored XML, exactly as the column holds it.
    pub message: String,
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("offline IM database is not sqlite, mysql or postgres")]
    Backend,
    #[error("offline IM database: {0}")]
    Db(#[from] sqlx::Error),
    #[error("offline IM row is not readable: {0}")]
    Row(String),
    #[error("offline IM table name is not an identifier")]
    Realm,
    #[error("the stored message is {got} bytes, past the {cap} byte cap")]
    Message { cap: usize, got: usize },
    #[error("one principal holds {got} messages, past the {cap} message cap")]
    Rows { cap: usize, got: usize },
    #[error("one principal holds {got} stored bytes, past the {cap} byte cap")]
    Bytes { cap: usize, got: usize },
}

pub struct OfflineImStore {
    pool: Pool,
    realm: String,
}

impl OfflineImStore {
    pub(crate) fn pool_occupancy(&self) -> (u32, u32) {
        self.pool.occupancy()
    }

    pub(crate) fn closer(&self) -> ferroan_db::PoolCloser {
        self.pool.closer()
    }

    pub(crate) fn new(pool: Pool, realm: &str) -> Result<Self, StoreError> {
        if !crate::sql_ident(realm) {
            return Err(StoreError::Realm);
        }
        if pool.sqlite().is_none() && pool.mysql().is_none() && pool.postgres().is_none() {
            return Err(StoreError::Backend);
        }
        Ok(Self {
            pool,
            realm: realm.to_string(),
        })
    }

    /// `IOfflineIMData.Get("PrincipalID", principalID.ToString())`.
    ///
    /// The query asks for one row more than [`MAX_ROWS`] allows so that a read
    /// can tell a table at the cap from one past it while streaming, without
    /// counting the whole set first. The refusal reports that one row more — the
    /// count past the cap — and not what the table held, which the query never
    /// reaches; [`ferroan_diag::OFFLINEIM_ROWS`] carries the same pair. The read
    /// returns the stored length beside the text, so a row another writer left
    /// past [`MESSAGE_BYTE_CAP`] is refused before those bytes are decoded into a
    /// string. The rows stream rather than arrive whole, and the total the reply
    /// is built from is checked against [`MAX_GET_BYTES`] as each one lands.
    pub(crate) async fn get(&self, principal: Uuid) -> Result<Vec<OfflineRow>, StoreError> {
        use futures_util::TryStreamExt;

        let text = principal.to_string();
        let mut out = Vec::new();
        let mut total = 0usize;
        // SQLite and MySQL rows are different types and sqlx ties the column
        // decode to the concrete one, so each backend expands this on its own.
        // The three bounds are the same everywhere; only the last argument is,
        // because PostgreSQL's identifier columns are `uuid` while the other
        // two are `char(36)` text the two pinned row readers disagree on, and
        // [`CellRule`] is the argument that says which reader a row went
        // through.
        macro_rules! collect_rows {
            ($pool:expr, $sql:expr, $bind:expr, $row:ident, $message:ident, $build:expr) => {{
                let mut stream = sqlx::query($sql).bind($bind).fetch($pool);
                while let Some($row) = stream.try_next().await? {
                    if out.len() == MAX_ROWS {
                        ferroan_diag::refuse(
                            ferroan_diag::OFFLINEIM_ROWS,
                            ferroan_diag::Kind::Hard,
                            MAX_ROWS as u64,
                            (MAX_ROWS + 1) as u64,
                            "offlineim",
                        );
                        return Err(StoreError::Rows {
                            cap: MAX_ROWS,
                            got: MAX_ROWS + 1,
                        });
                    }
                    let stored: Option<i64> = $row.try_get("message_bytes").map_err(bad_row)?;
                    let stored = stored.unwrap_or(0).max(0) as usize;
                    if stored > MESSAGE_BYTE_CAP {
                        ferroan_diag::refuse(
                            ferroan_diag::OFFLINEIM_MESSAGE_BYTES,
                            ferroan_diag::Kind::Hard,
                            MESSAGE_BYTE_CAP as u64,
                            stored as u64,
                            "offlineim",
                        );
                        return Err(StoreError::Message {
                            cap: MESSAGE_BYTE_CAP,
                            got: stored,
                        });
                    }
                    let $message: String = $row.try_get("Message").map_err(bad_row)?;
                    total = total.saturating_add($message.len());
                    if total > MAX_GET_BYTES {
                        ferroan_diag::refuse(
                            ferroan_diag::OFFLINEIM_GET_BYTES,
                            ferroan_diag::Kind::Hard,
                            MAX_GET_BYTES as u64,
                            total as u64,
                            "offlineim",
                        );
                        return Err(StoreError::Bytes {
                            cap: MAX_GET_BYTES,
                            got: total,
                        });
                    }
                    out.push($build);
                }
            }};
        }
        if let Some(pool) = self.pool.postgres() {
            let sql = format!(
                r#"SELECT "PrincipalID", "FromID", octet_length("Message")::bigint AS message_bytes, "Message" FROM {} WHERE "PrincipalID" = $1 LIMIT {}"#,
                self.realm,
                MAX_ROWS + 1
            );
            collect_rows!(
                pool,
                &sql,
                principal,
                row,
                message,
                OfflineRow {
                    principal_id: row.try_get("PrincipalID").map_err(bad_row)?,
                    from_id: row.try_get("FromID").map_err(bad_row)?,
                    // The query's `octet_length` counts the column's own encoding
                    // while `sqlx` hands the text back as UTF-8, so on a database
                    // whose encoding is not UTF-8 the two lengths can disagree and
                    // the column's check can pass a decoded text past the cap. The
                    // same cap is therefore checked on the decoded text here too,
                    // as `read_one` already checks it for the other two backends.
                    message: bounded(message)?,
                }
            );
            return Ok(out);
        }
        if let Some(pool) = self.pool.sqlite() {
            let sql = format!(
                "SELECT `PrincipalID`, `FromID`, length(CAST(`Message` AS BLOB)) AS message_bytes, `Message` FROM `{}` WHERE `PrincipalID` = ? LIMIT {}",
                self.realm,
                MAX_ROWS + 1
            );
            collect_rows!(
                pool,
                &sql,
                &text,
                row,
                message,
                read_one(
                    row.try_get::<String, _>("PrincipalID").map_err(bad_row)?,
                    row.try_get::<String, _>("FromID").map_err(bad_row)?,
                    message,
                    CellRule::Sqlite,
                )?
            );
            return Ok(out);
        }
        if let Some(pool) = self.pool.mysql() {
            let sql = format!(
                "SELECT `PrincipalID`, `FromID`, CAST(LENGTH(`Message`) AS SIGNED) AS message_bytes, `Message` FROM `{}` WHERE `PrincipalID` = ? LIMIT {}",
                self.realm,
                MAX_ROWS + 1
            );
            collect_rows!(
                pool,
                &sql,
                &text,
                row,
                message,
                read_one(
                    row.try_get::<String, _>("PrincipalID").map_err(bad_row)?,
                    row.try_get::<String, _>("FromID").map_err(bad_row)?,
                    message,
                    CellRule::Mysql,
                )?
            );
            return Ok(out);
        }
        Err(StoreError::Backend)
    }

    /// `IOfflineIMData.GetCount("PrincipalID", principalID.ToString())`.
    pub(crate) async fn count(&self, principal: Uuid) -> Result<i64, StoreError> {
        let text = principal.to_string();
        if let Some(pool) = self.pool.postgres() {
            let sql = format!(
                r#"SELECT COUNT(*) AS kept FROM {} WHERE "PrincipalID" = $1"#,
                self.realm
            );
            let row = sqlx::query(&sql).bind(principal).fetch_one(pool).await?;
            return row.try_get::<i64, _>("kept").map_err(bad_row);
        }
        if self.pool.sqlite().is_some() || self.pool.mysql().is_some() {
            let sql = format!(
                "SELECT COUNT(*) AS kept FROM `{}` WHERE `PrincipalID` = ?",
                self.realm
            );
            if let Some(pool) = self.pool.sqlite() {
                let row = sqlx::query(&sql).bind(&text).fetch_one(pool).await?;
                return row.try_get::<i64, _>("kept").map_err(bad_row);
            }
            if let Some(pool) = self.pool.mysql() {
                let row = sqlx::query(&sql).bind(&text).fetch_one(pool).await?;
                return row.try_get::<i64, _>("kept").map_err(bad_row);
            }
        }
        Err(StoreError::Backend)
    }

    /// `IOfflineIMData.Store(data)`.
    pub(crate) async fn store(&self, row: &OfflineRow) -> Result<bool, StoreError> {
        let text = row.principal_id.to_string();
        let from = row.from_id.to_string();
        if let Some(pool) = self.pool.postgres() {
            // PGSQLGenericTableHandler.Store updates on the columns of the
            // realm's unique index that the row carries and inserts when that
            // changed nothing. GetConstraints reads them from pg_index, so for
            // im_offline they are (ID, PrincipalID, FromID); ID is not a field of
            // OfflineIMData and so never reaches the WHERE, leaving the two
            // identifier columns as the whole of it.
            let update = format!(
                r#"UPDATE {} SET "Message" = $1 WHERE "PrincipalID" = $2 AND "FromID" = $3"#,
                self.realm
            );
            let changed = sqlx::query(&update)
                .bind(&row.message)
                .bind(row.principal_id)
                .bind(row.from_id)
                .execute(pool)
                .await?
                .rows_affected();
            if changed > 0 {
                return Ok(true);
            }
            let insert = format!(
                r#"INSERT INTO {} ("PrincipalID","FromID","Message") VALUES ($1,$2,$3)"#,
                self.realm
            );
            let inserted = sqlx::query(&insert)
                .bind(row.principal_id)
                .bind(row.from_id)
                .bind(&row.message)
                .execute(pool)
                .await?
                .rows_affected();
            return Ok(inserted > 0);
        }
        if self.pool.sqlite().is_some() || self.pool.mysql().is_some() {
            let sql = format!(
                "REPLACE INTO `{}` (`PrincipalID`,`FromID`,`Message`) VALUES (?,?,?)",
                self.realm
            );
            let affected = if let Some(pool) = self.pool.sqlite() {
                sqlx::query(&sql)
                    .bind(&text)
                    .bind(&from)
                    .bind(&row.message)
                    .execute(pool)
                    .await?
                    .rows_affected()
            } else if let Some(pool) = self.pool.mysql() {
                sqlx::query(&sql)
                    .bind(&text)
                    .bind(&from)
                    .bind(&row.message)
                    .execute(pool)
                    .await?
                    .rows_affected()
            } else {
                return Err(StoreError::Backend);
            };
            return Ok(affected > 0);
        }
        Err(StoreError::Backend)
    }

    /// `IOfflineIMData.Delete(field, val)` for one of the two identifier
    /// columns. The service names only those two, so no column name comes from
    /// a caller.
    pub(crate) async fn delete(&self, column: Column, value: Uuid) -> Result<bool, StoreError> {
        let text = value.to_string();
        if let Some(pool) = self.pool.postgres() {
            let sql = format!(
                r#"DELETE FROM {} WHERE "{}" = $1"#,
                self.realm,
                column.name()
            );
            let affected = sqlx::query(&sql)
                .bind(value)
                .execute(pool)
                .await?
                .rows_affected();
            return Ok(affected > 0);
        }
        if self.pool.sqlite().is_some() || self.pool.mysql().is_some() {
            let sql = format!("DELETE FROM `{}` WHERE `{}` = ?", self.realm, column.name());
            if let Some(pool) = self.pool.sqlite() {
                let affected = sqlx::query(&sql)
                    .bind(&text)
                    .execute(pool)
                    .await?
                    .rows_affected();
                return Ok(affected > 0);
            }
            if let Some(pool) = self.pool.mysql() {
                let affected = sqlx::query(&sql)
                    .bind(&text)
                    .execute(pool)
                    .await?
                    .rows_affected();
                return Ok(affected > 0);
            }
        }
        Err(StoreError::Backend)
    }

    /// `IOfflineIMData.DeleteOld()`, the two-week expiry each provider states in
    /// its own dialect.
    pub(crate) async fn delete_old(&self) -> Result<u64, StoreError> {
        let sql = if self.pool.sqlite().is_some() {
            format!(
                "DELETE FROM `{}` WHERE TMStamp < datetime('now', '-14 days')",
                self.realm
            )
        } else if self.pool.mysql().is_some() {
            format!(
                "DELETE FROM `{}` WHERE TMStamp < NOW() - INTERVAL 2 WEEK",
                self.realm
            )
        } else if self.pool.postgres().is_some() {
            format!(
                r#"DELETE FROM {} WHERE "TMStamp" < CURRENT_DATE - INTERVAL '2 week'"#,
                self.realm
            )
        } else {
            return Err(StoreError::Backend);
        };
        if let Some(pool) = self.pool.sqlite() {
            return Ok(sqlx::query(&sql).execute(pool).await?.rows_affected());
        }
        if let Some(pool) = self.pool.mysql() {
            return Ok(sqlx::query(&sql).execute(pool).await?.rows_affected());
        }
        if let Some(pool) = self.pool.postgres() {
            return Ok(sqlx::query(&sql).execute(pool).await?.rows_affected());
        }
        Err(StoreError::Backend)
    }
}

/// The two columns `OfflineIMService` deletes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Principal,
    From,
}

impl Column {
    fn name(self) -> &'static str {
        match self {
            Self::Principal => "PrincipalID",
            Self::From => "FromID",
        }
    }
}

fn bad_row(error: sqlx::Error) -> StoreError {
    StoreError::Row(error.to_string())
}

/// One row's three columns, after the identifier check and the byte bound.
/// The rule is the backend's: the two text backends hold the same `char(36)`
/// spellings under two pinned readers that disagree on the grammar and on
/// what a refusal means, and [`CellRule`] is the last argument that says
/// which reader a row went through.
fn read_one(
    principal: String,
    from: String,
    message: String,
    rule: CellRule,
) -> Result<OfflineRow, StoreError> {
    let principal_id = match rule {
        CellRule::Sqlite => try_parse_cell(&principal),
        CellRule::Mysql => strict_d_cell(&principal, "PrincipalID")?,
    };
    let from_id = match rule {
        CellRule::Sqlite => try_parse_cell(&from),
        CellRule::Mysql => strict_d_cell(&from, "FromID")?,
    };
    Ok(OfflineRow {
        principal_id,
        from_id,
        message: bounded(message)?,
    })
}

/// Which pinned row reader a backend's identifier cells go through. The
/// pin's SQLite handler seeds `UUID.Zero` and runs `UUID.TryParse` on the
/// cell (`SQLiteGenericTableHandler.cs` 194–199), so a refusal reads as the
/// zero uuid and the row is still served; the MySQL handler runs
/// `DBGuid.FromDB` on the cell (`MySQLGenericTableHandler.cs` 240–242) under
/// the connector's Guid mode, which accepts only the strict 36-character D
/// form and throws a `FormatException` that fails the whole get.
/// PostgreSQL's identifier columns are `uuid` — the version 3 migration's
/// own type — and the cell cannot hold another spelling, so that branch
/// decodes the typed column and takes no rule.
/// `fixtures/offlineim/row-cells.json` records both matrices captured from
/// the pinned handlers, and the cross-read's row-cell leg replays them
/// against live servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CellRule {
    Sqlite,
    Mysql,
}

/// The strict hex forms both pinned readers spell a uuid with: 32 hex
/// digits, or 36 with a hyphen at 8, 13, 18 and 23 — either casing. What
/// each backend does with a cell that is not one of them is
/// [`try_parse_cell`]'s and [`strict_d_cell`]'s, and the two differ.
fn strict_hex_form(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let digit = |byte: u8| byte.is_ascii_hexdigit();
    if bytes.len() == 32 && bytes.iter().all(|byte| digit(*byte)) {
        return Some(text);
    }
    if bytes.len() != 36 {
        return None;
    }
    for (index, byte) in bytes.iter().enumerate() {
        if index == 8 || index == 13 || index == 18 || index == 23 {
            if *byte != b'-' {
                return None;
            }
        } else if !digit(*byte) {
            return None;
        }
    }
    Some(text)
}

/// The pin's SQLite row cell: `UUID uuid = UUID.Zero;` then
/// `UUID.TryParse(reader[name].ToString(), out uuid);` — U+0020 padding on
/// either side only, then the strict D or N form case-insensitively, and a
/// refusal reads as the ZERO uuid with the row still served. The capture
/// records which side of that refusal each of its 22 spellings falls on, and
/// the port's answer is the capture's `from` value on every one of them.
pub(super) fn try_parse_cell(text: &str) -> Uuid {
    match strict_hex_form(text.trim_matches(' ')) {
        Some(form) => Uuid::parse_str(form).unwrap_or_else(|_| Uuid::nil()),
        None => Uuid::nil(),
    }
}

/// The pin's MySQL row cell: `DBGuid.FromDB(reader[name])` under the
/// connector's default Guid mode, which accepts only the strict 36-character
/// D form on the raw text — no trim, and a simple-32 arrives space-padded by
/// the column and still throws. A refusal is a `FormatException` that fails
/// the whole get, so the port answers the same failure with a row error
/// naming the cell; the over-long spellings never reach a reader at all,
/// because `char(36)` refuses them at the column, and the capture records
/// those six where the seeding fails.
pub(super) fn strict_d_cell(text: &str, name: &str) -> Result<Uuid, StoreError> {
    match strict_hex_form(text) {
        Some(form) if form.len() == 36 => {
            Uuid::parse_str(form).map_err(|error| StoreError::Row(format!("{name}: {error}")))
        }
        _ => Err(StoreError::Row(format!(
            "{name}: the pinned connector refuses this CHAR(36) cell"
        ))),
    }
}

/// Bound the stored text before it is decoded or copied into a reply.
fn bounded(message: String) -> Result<String, StoreError> {
    if message.len() > MESSAGE_BYTE_CAP {
        ferroan_diag::refuse(
            ferroan_diag::OFFLINEIM_MESSAGE_BYTES,
            ferroan_diag::Kind::Hard,
            MESSAGE_BYTE_CAP as u64,
            message.len() as u64,
            "offlineim",
        );
        return Err(StoreError::Message {
            cap: MESSAGE_BYTE_CAP,
            got: message.len(),
        });
    }
    Ok(message)
}
