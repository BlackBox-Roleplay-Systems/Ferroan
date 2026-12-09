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
//   Source/OpenSim.Data/DBGuids.cs (FromDB)
//   Source/OpenSim.Data.SQLite/SQLiteOfflineIMData.cs
//   Source/OpenSim.Data.MySQL/MySQLOfflineIMData.cs
//   Source/OpenSim.Data.PGSQL/PGSQLOfflineIMData.cs
//   Source/OpenSim.Data.SQLite/SQLiteGenericTableHandler.cs
//   Source/OpenSim.Data.MySQL/MySQLGenericTableHandler.cs
//   Source/OpenSim.Data.PGSQL/PGSQLGenericTableHandler.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: GPL-3.0-or-later

//! `im_offline` rows on SQLite, MySQL and PostgreSQL.
//!
//! The three pinned stores are generic table handlers over one realm, so the
//! column list is the `OfflineIMData` declaration: `PrincipalID`, `FromID`, and
//! the `Message` entry of its data dictionary. `ID` and `TMStamp` belong to the
//! table and are never written here. The realm is the table name and is checked
//! as an identifier before it reaches a statement.
//!
//! SQLite and MySQL write with `REPLACE INTO`, which on this table is a plain
//! insert: neither has a unique key over the two identifier columns
//! (`IM_Store.migrations` version 5 keys `ID` alone and indexes the other two).
//! PostgreSQL runs the generic handler's update-then-insert, and its primary key
//! is `(ID, PrincipalID, FromID)` (version 3), so the update's `WHERE` is the
//! two identifier columns the row carries. The pin's own update also assigns
//! those two columns to the values the `WHERE` already fixes, which changes
//! nothing; this store assigns only `Message`. A second message from the same
//! sender to the same recipient therefore replaces the first on PostgreSQL and
//! adds a row on the other two. That divergence is TB258 in
//! `docs/TRANQUILLITY_BUGS.md`, and this store reproduces it so a table shared
//! by a C# and a Rust Robust, and a mixed grid, agree.
//!
//! No statement orders the rows. `GetMessages` hands them to the reply in the
//! order the database returns, which is what the pin does and what
//! `fixtures/offlineim/service.json` records in the order of its `im-N` keys.
//!
//! The two identifier columns are `char(36)` on SQLite and MySQL and `uuid` on
//! PostgreSQL. The pin reads a text column through `DBGuid.FromDB`, which runs
//! `UUID.TryParse` and returns the nil id when it fails; `id_from_text` does the
//! same, and `fixtures/offlineim/parsers.json` records what the pinned parser
//! accepts. The service never reads those two values back out of a row it has
//! just queried, so the fallback is not observable in a reply; it keeps a row
//! this store cannot read from failing the whole set the way it would in C#.

use ferroan_db::{Backend, Pool};
use sqlx::Row;
use uuid::Uuid;

use super::message::MESSAGE_BYTE_CAP;

/// One `im_offline` row as the service reads and writes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OfflineRow {
    pub principal_id: Uuid,
    pub from_id: Uuid,
    /// The stored XML, exactly as the column holds it.
    pub message: String,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum StoreError {
    #[error("this offline IM store is not {0}")]
    Backend(&'static str),
    #[error("offline IM database: {0}")]
    Db(#[from] sqlx::Error),
    #[error("offline IM row is not readable: {0}")]
    Row(String),
    #[error("offline IM table name is not an identifier")]
    Realm,
    #[error("the stored message is {got} bytes, past the {cap} byte cap")]
    Message { cap: usize, got: usize },
}

pub(crate) struct OfflineImStore {
    pool: Pool,
    realm: String,
}

impl OfflineImStore {
    pub(crate) const fn backend(&self) -> Backend {
        self.pool.backend()
    }

    /// Test-only: the realm this store writes, and the pool behind it, for a row
    /// the service has no method to write.
    #[cfg(test)]
    pub(crate) fn realm(&self) -> &str {
        &self.realm
    }

    #[cfg(test)]
    pub(crate) fn pool(&self) -> &Pool {
        &self.pool
    }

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
        Ok(Self {
            pool,
            realm: realm.to_string(),
        })
    }

    fn sqlite(&self) -> Result<&sqlx::SqlitePool, StoreError> {
        self.pool.sqlite().ok_or(StoreError::Backend("sqlite"))
    }

    fn mysql(&self) -> Result<&sqlx::MySqlPool, StoreError> {
        self.pool.mysql().ok_or(StoreError::Backend("mysql"))
    }

    fn postgres(&self) -> Result<&sqlx::PgPool, StoreError> {
        self.pool.postgres().ok_or(StoreError::Backend("postgres"))
    }

    /// `IOfflineIMData.Get("PrincipalID", principalID.ToString())`.
    pub(crate) async fn get(&self, principal: Uuid) -> Result<Vec<OfflineRow>, StoreError> {
        let backend = self.backend();
        let sql = format!(
            "SELECT {} FROM {} WHERE {} = {}",
            columns(backend),
            qtable(backend, &self.realm),
            qcol(backend, "PrincipalID"),
            marker(backend, 1)
        );
        let mut out = Vec::new();
        // The two identifier columns are text on SQLite and MySQL and `uuid` on
        // PostgreSQL, so the row read differs and each backend gets its own
        // expansion (the shape `avatar/store.rs` uses for the same reason).
        macro_rules! collect_text {
            ($pool:expr) => {{
                let rows = sqlx::query(&sql)
                    .bind(principal.to_string())
                    .fetch_all($pool)
                    .await?;
                out.reserve(rows.len());
                for row in &rows {
                    out.push(OfflineRow {
                        principal_id: id_from_text(cell(row, "PrincipalID")?),
                        from_id: id_from_text(cell(row, "FromID")?),
                        message: bounded(cell(row, "Message")?)?,
                    });
                }
            }};
        }
        macro_rules! collect_uuid {
            ($pool:expr) => {{
                let rows = sqlx::query(&sql).bind(principal).fetch_all($pool).await?;
                out.reserve(rows.len());
                for row in &rows {
                    out.push(OfflineRow {
                        principal_id: cell(row, "PrincipalID")?,
                        from_id: cell(row, "FromID")?,
                        message: bounded(cell(row, "Message")?)?,
                    });
                }
            }};
        }
        match backend {
            Backend::Sqlite => collect_text!(self.sqlite()?),
            Backend::Mysql => collect_text!(self.mysql()?),
            Backend::Postgres => collect_uuid!(self.postgres()?),
        }
        Ok(out)
    }

    /// `IOfflineIMData.GetCount("PrincipalID", principalID.ToString())`. The pin
    /// counts the rows the same `WHERE` would read, so a row whose stored text is
    /// too long still counts here and is refused on the read.
    pub(crate) async fn count(&self, principal: Uuid) -> Result<i64, StoreError> {
        let backend = self.backend();
        let sql = format!(
            "SELECT COUNT(*) FROM {} WHERE {} = {}",
            qtable(backend, &self.realm),
            qcol(backend, "PrincipalID"),
            marker(backend, 1)
        );
        match backend {
            Backend::Sqlite => Ok(sqlx::query_scalar(&sql)
                .bind(principal.to_string())
                .fetch_one(self.sqlite()?)
                .await?),
            Backend::Mysql => Ok(sqlx::query_scalar(&sql)
                .bind(principal.to_string())
                .fetch_one(self.mysql()?)
                .await?),
            Backend::Postgres => Ok(sqlx::query_scalar(&sql)
                .bind(principal)
                .fetch_one(self.postgres()?)
                .await?),
        }
    }

    /// `IOfflineIMData.Store(data)`.
    pub(crate) async fn store(&self, row: &OfflineRow) -> Result<bool, StoreError> {
        let backend = self.backend();
        let principal = row.principal_id.to_string();
        let from = row.from_id.to_string();
        match backend {
            Backend::Postgres => {
                // PGSQLGenericTableHandler.Store updates on the table's unique
                // index columns and inserts when that changed nothing. The pin's
                // SET clause names every column the row carries, the two
                // identifier columns among them, and this reproduces that
                // statement rather than a shorter one: the recorded reply order
                // on PostgreSQL follows the physical order of the rows, and an
                // update that does not name an indexed column can stay in its
                // page while one that does is written elsewhere.
                let update = format!(
                    r#"UPDATE {} SET "PrincipalID" = $2, "FromID" = $3, "Message" = $1 WHERE "PrincipalID" = $2 AND "FromID" = $3"#,
                    self.realm
                );
                let changed = sqlx::query(&update)
                    .bind(&row.message)
                    .bind(row.principal_id)
                    .bind(row.from_id)
                    .execute(self.postgres()?)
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
                    .execute(self.postgres()?)
                    .await?
                    .rows_affected();
                Ok(inserted > 0)
            }
            Backend::Sqlite | Backend::Mysql => {
                // MySQLGenericTableHandler and SQLiteGenericTableHandler both
                // build `replace into {realm} (`<fields>`,`Message`) values (...)`.
                let sql = format!(
                    "REPLACE INTO {} (`PrincipalID`,`FromID`,`Message`) VALUES (?,?,?)",
                    qtable(backend, &self.realm)
                );
                let affected = if backend == Backend::Sqlite {
                    sqlx::query(&sql)
                        .bind(&principal)
                        .bind(&from)
                        .bind(&row.message)
                        .execute(self.sqlite()?)
                        .await?
                        .rows_affected()
                } else {
                    sqlx::query(&sql)
                        .bind(&principal)
                        .bind(&from)
                        .bind(&row.message)
                        .execute(self.mysql()?)
                        .await?
                        .rows_affected()
                };
                Ok(affected > 0)
            }
        }
    }

    /// `IOfflineIMData.Delete(field, val)` for one of the two identifier
    /// columns. `OfflineIMService` names only those two, so no column name comes
    /// from a caller.
    pub(crate) async fn delete(&self, column: Column, value: Uuid) -> Result<bool, StoreError> {
        let backend = self.backend();
        let sql = format!(
            "DELETE FROM {} WHERE {} = {}",
            qtable(backend, &self.realm),
            qcol(backend, column.name()),
            marker(backend, 1)
        );
        let affected = match backend {
            Backend::Sqlite => sqlx::query(&sql)
                .bind(value.to_string())
                .execute(self.sqlite()?)
                .await?
                .rows_affected(),
            Backend::Mysql => sqlx::query(&sql)
                .bind(value.to_string())
                .execute(self.mysql()?)
                .await?
                .rows_affected(),
            Backend::Postgres => sqlx::query(&sql)
                .bind(value)
                .execute(self.postgres()?)
                .await?
                .rows_affected(),
        };
        Ok(affected > 0)
    }

    /// `IOfflineIMData.DeleteOld()`, the two-week expiry each provider states in
    /// its own dialect: MySQL's `NOW() - INTERVAL 2 WEEK`, PostgreSQL's
    /// `CURRENT_DATE - INTERVAL '2 week'`, and SQLite's `datetime('now',
    /// '-14 days')`, which `SQLiteOfflineIMData` adds because the table's
    /// `TMStamp` default is `CURRENT_TIMESTAMP` in the same text form.
    pub(crate) async fn delete_old(&self) -> Result<u64, StoreError> {
        let backend = self.backend();
        let sql = match backend {
            Backend::Sqlite => format!(
                "DELETE FROM {} WHERE TMStamp < datetime('now', '-14 days')",
                qtable(backend, &self.realm)
            ),
            Backend::Mysql => format!(
                "DELETE FROM {} WHERE TMStamp < NOW() - INTERVAL 2 WEEK",
                qtable(backend, &self.realm)
            ),
            Backend::Postgres => format!(
                r#"DELETE FROM {} WHERE "TMStamp" < CURRENT_DATE - INTERVAL '2 week'"#,
                self.realm
            ),
        };
        let affected = match backend {
            Backend::Sqlite => sqlx::query(&sql)
                .execute(self.sqlite()?)
                .await?
                .rows_affected(),
            Backend::Mysql => sqlx::query(&sql)
                .execute(self.mysql()?)
                .await?
                .rows_affected(),
            Backend::Postgres => sqlx::query(&sql)
                .execute(self.postgres()?)
                .await?
                .rows_affected(),
        };
        Ok(affected)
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

fn columns(backend: Backend) -> String {
    [
        qcol(backend, "PrincipalID"),
        qcol(backend, "FromID"),
        qcol(backend, "Message"),
    ]
    .join(", ")
}

fn marker(backend: Backend, index: usize) -> String {
    match backend {
        Backend::Postgres => format!("${index}"),
        _ => "?".to_string(),
    }
}

fn qcol(backend: Backend, name: &str) -> String {
    match backend {
        Backend::Postgres => format!("\"{name}\""),
        _ => format!("`{name}`"),
    }
}

fn qtable(backend: Backend, realm: &str) -> String {
    match backend {
        Backend::Postgres => realm.to_string(),
        _ => format!("`{realm}`"),
    }
}

/// One column of a row, which `DBGuid.FromDB` reads as its declared type: text
/// for a `char(36)` column and a `Guid` for a `uuid` one. A `NULL` column is an
/// error here, not the nil id: the migration declares all three `NOT NULL`.
fn cell<'a, R, T>(row: &'a R, name: &'a str) -> Result<T, StoreError>
where
    R: Row,
    &'a str: sqlx::ColumnIndex<R>,
    T: sqlx::Decode<'a, <R as Row>::Database> + sqlx::Type<<R as Row>::Database>,
{
    row.try_get(name)
        .map_err(|error| StoreError::Row(format!("{name}: {error}")))
}

/// `DBGuid.FromDB`'s string branch: `UUID.TryParse`, and the nil id when the
/// text is not one. This store writes those two columns and a C# server writes
/// them in the canonical form, so a refusal is a row this store cannot read
/// rather than a value a reply carries; the service never reads them back.
fn id_from_text(text: String) -> Uuid {
    super::uuid_text::try_parse(&text).unwrap_or_else(Uuid::nil)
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
