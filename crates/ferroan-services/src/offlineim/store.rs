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
//! insert: neither has a unique key over the two identifier columns
//! (`IM_Store.migrations` version 5 keys `ID` alone and indexes the other two).
//! PostgreSQL runs the generic handler's update-then-insert, and its primary key
//! is `(ID, PrincipalID, FromID)` (version 3), so the update's `WHERE` is the
//! two identifier columns the row carries. The pin's own update also assigns
//! those two columns to the values the `WHERE` already fixes, which changes
//! nothing; this store assigns only `Message`. A second message from the same
//! sender to the same recipient therefore replaces the first on PostgreSQL and
//! adds a row on the other two. That divergence is TB334 in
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

/// Stored rows one `METHOD=GET` reads for a principal. The pin reads every row
/// the table holds and the service builds its reply from all of them, with no
/// count bound (`OfflineIMService.cs` 107–114). Ferroan refuses past this, as
/// `avatar.rows` and `groups.membership-rows` do. Every write the service makes
/// is inside it: `[Messaging] MaxOfflineIMs` defaults to 25, and `open.rs`
/// refuses a cap above this bound rather than admit a write no read could
/// deliver, so the bound fires only on rows another writer left or on a cap
/// lowered after they landed.
pub(crate) const MAX_ROWS: usize = ferroan_http::MAX_FIELDS;

/// Stored bytes one `METHOD=GET` returns for a principal. [`MAX_ROWS`] and
/// [`MESSAGE_BYTE_CAP`] bound each dimension of that read and neither bounds
/// their product, which is what the rows and the reply built from them hold.
/// Sixty-four MiB is 2.6 MiB per message at the default `[Messaging]
/// MaxOfflineIMs` of 25, and the pin has no aggregate bound. `store_message`
/// refuses a write that would take a principal past the same number, so this
/// fires on a table another writer filled and not on one the service wrote.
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
    #[error("one principal holds {got} messages, past the {cap} message cap")]
    Rows { cap: usize, got: usize },
    #[error("one principal holds {got} stored bytes, past the {cap} byte cap")]
    Bytes { cap: usize, got: usize },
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
    ///
    /// The pin reads every row the table holds for the principal, so three
    /// bounds sit on this read and none of them is in the reference:
    /// [`MAX_ROWS`] on the count, [`MESSAGE_BYTE_CAP`] on one stored text and
    /// [`MAX_GET_BYTES`] on their product. The query asks for one row more than
    /// the row cap allows, which is how the refusal knows to fire; it then
    /// counts the table once more, so the readout is what the table held and not
    /// the cap plus one the `LIMIT` returned. The query returns the column's
    /// stored length beside the text and asks for the text through a `CASE`
    /// that answers NULL past the cap, so a row past the per-row cap is
    /// refused before the driver transfers those bytes at all, let alone
    /// decodes them into a string. The rows stream rather than arrive whole,
    /// and the total is checked as each one lands.
    pub(crate) async fn get(&self, principal: Uuid) -> Result<Vec<OfflineRow>, StoreError> {
        use futures_util::TryStreamExt;

        let backend = self.backend();
        let text = principal.to_string();
        let sql = format!(
            "SELECT {}, {} FROM {} WHERE {} = {} LIMIT {}",
            columns(backend),
            length_column(backend),
            qtable(backend, &self.realm),
            qcol(backend, "PrincipalID"),
            marker(backend, 1),
            MAX_ROWS + 1
        );
        let mut out = Vec::new();
        let mut total = 0usize;
        // sqlx ties a column decode to the concrete row type, so each backend
        // expands the stream on its own (the shape `avatar/store.rs` uses for
        // the same reason). The three bounds are the same everywhere; only the
        // row build differs, because the two identifier columns are text on
        // SQLite and MySQL and `uuid` on PostgreSQL.
        macro_rules! collect {
            ($pool:expr, $bind:expr, $row:ident, $message:ident, $build:expr) => {{
                let mut stream = sqlx::query(&sql).bind($bind).fetch($pool);
                let mut past = false;
                while let Some($row) = stream.try_next().await? {
                    if out.len() == MAX_ROWS {
                        // The `LIMIT` stopped the stream at one row past the cap.
                        // Leave the loop to refuse rather than refusing here: the
                        // stream holds the connection it reads on and the count
                        // the readout needs holds one of its own, so refusing
                        // inside the loop would ask the pool for a second
                        // connection while holding the first.
                        past = true;
                        break;
                    }
                    let stored: Option<i64> = $row
                        .try_get("message_bytes")
                        .map_err(|error| bad_column("message_bytes", error))?;
                    let stored = stored.unwrap_or_default().max(0) as usize;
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
                    let $message: String = $row
                        .try_get("Message")
                        .map_err(|error| bad_column("Message", error))?;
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
                if past {
                    // The `LIMIT` stopped the stream at one row past the cap, so
                    // what the stream saw is the cap plus one and not what the
                    // table holds. The readout is for an operator, who needs to
                    // know how far past the bound the table is, so it is counted
                    // once more. A count that fails leaves the refusal and the cap
                    // plus one as the readout: the refusal is the outcome and the
                    // count is the diagnostic.
                    //
                    // Dropping the stream first is what keeps that fallback from
                    // being the usual answer. The stream holds the connection it
                    // reads on, so counting inside the loop asks the pool for a
                    // second one while holding the first, and eight concurrent
                    // over-cap reads exhaust its `MAX_POOL_CONNECTIONS`. Each
                    // count then waits out `ACQUIRE_TIMEOUT` (10 s,
                    // `ferroan_db::limits`) and fails, which the `unwrap_or`
                    // above turns into the cap plus one: every such request costs
                    // ten seconds and reports a number an operator cannot tell
                    // apart from a table holding exactly the cap plus one.
                    drop(stream);
                    let held = self.count(principal).await.unwrap_or(MAX_ROWS as i64 + 1);
                    let held = held.max(0) as usize;
                    ferroan_diag::refuse(
                        ferroan_diag::OFFLINEIM_ROWS,
                        ferroan_diag::Kind::Hard,
                        MAX_ROWS as u64,
                        held as u64,
                        "offlineim",
                    );
                    return Err(StoreError::Rows {
                        cap: MAX_ROWS,
                        got: held,
                    });
                }
            }};
        }
        match backend {
            Backend::Sqlite => collect!(
                self.sqlite()?,
                &text,
                row,
                message,
                OfflineRow {
                    principal_id: id_from_text(cell(&row, "PrincipalID")?),
                    from_id: id_from_text(cell(&row, "FromID")?),
                    message,
                }
            ),
            Backend::Mysql => collect!(
                self.mysql()?,
                &text,
                row,
                message,
                OfflineRow {
                    principal_id: id_from_text(cell(&row, "PrincipalID")?),
                    from_id: id_from_text(cell(&row, "FromID")?),
                    message,
                }
            ),
            Backend::Postgres => collect!(
                self.postgres()?,
                principal,
                row,
                message,
                OfflineRow {
                    principal_id: cell(&row, "PrincipalID")?,
                    from_id: cell(&row, "FromID")?,
                    message,
                }
            ),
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

    /// The stored bytes one principal holds, and zero for none.
    ///
    /// `METHOD=GET` refuses a set past [`MAX_GET_BYTES`], so `store_message`
    /// asks this before it writes. A row this service wrote and a later read
    /// then refused would hold that principal's whole set until the two-week
    /// expiry removed it, because `GetMessages` decodes every row before it
    /// deletes any — the state the per-row cap's write-side guard was added to
    /// prevent, on the dimension that guard does not bound.
    pub(crate) async fn stored_bytes(&self, principal: Uuid) -> Result<i64, StoreError> {
        let backend = self.backend();
        let sql = format!(
            "SELECT {} FROM {} WHERE {} = {}",
            total_expression(backend),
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
        message_column(backend),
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
    row.try_get(name).map_err(|error| bad_column(name, error))
}

/// `DBGuid.FromDB`'s string branch: `UUID.TryParse`, and the nil id when the
/// text is not one. This store writes those two columns and a C# server writes
/// them in the canonical form, so a refusal is a row this store cannot read
/// rather than a value a reply carries; the service never reads them back.
fn id_from_text(text: String) -> Uuid {
    super::uuid_text::try_parse(&text).unwrap_or_else(Uuid::nil)
}

fn bad_column(name: &str, error: sqlx::Error) -> StoreError {
    StoreError::Row(format!("{name}: {error}"))
}

/// The stored length of one row's `Message`, beside the text, so a row another
/// writer left past [`MESSAGE_BYTE_CAP`] is refused; [`message_column`] is what
/// keeps the driver from transferring those bytes before the refusal fires.
/// Each dialect counts the column's own bytes: SQLite's
/// `length` counts characters, so the cast to a blob is what makes it count
/// bytes, and PostgreSQL's `octet_length` returns an `integer` where the other
/// two return a `bigint`, hence the cast there.
fn length_expression(backend: Backend) -> &'static str {
    match backend {
        Backend::Postgres => r#"octet_length("Message")"#,
        Backend::Sqlite => "length(CAST(`Message` AS BLOB))",
        Backend::Mysql => "CAST(LENGTH(`Message`) AS SIGNED)",
    }
}

/// The stored length of one row as a select-list column, named for the reader
/// that takes it beside the text. PostgreSQL's `octet_length` is an `integer`,
/// which is not what `i64` decodes from, so it is widened there; `SUM` of it is
/// already a `bigint`, so [`total_expression`] needs no cast on that backend.
fn length_column(backend: Backend) -> String {
    match backend {
        Backend::Postgres => format!(r#"{}::bigint AS message_bytes"#, length_expression(backend)),
        _ => format!("{} AS message_bytes", length_expression(backend)),
    }
}

/// One row's `Message` as a select-list column, bounded on the wire: the
/// `CASE` answers NULL for a cell past [`MESSAGE_BYTE_CAP`], so the driver
/// never transfers the bytes of a row the read refuses, and the refusal
/// carries the cell's own length from `message_bytes` beside it. A cell at
/// the cap passes, which is exactly where the `stored > MESSAGE_BYTE_CAP`
/// refusal stops, and the length column is still computed unconditionally, so
/// a NULL cell stays NULL for the text decode to refuse as it does today.
fn message_column(backend: Backend) -> String {
    format!(
        "CASE WHEN {len} <= {cap} THEN {col} END AS {col}",
        len = length_expression(backend),
        cap = MESSAGE_BYTE_CAP,
        col = qcol(backend, "Message")
    )
}

/// The sum of one principal's stored lengths, and zero for none. MySQL returns a
/// `SUM` as a `DECIMAL`, which is not what `i64` decodes from, so it is cast back
/// to a signed integer there and left alone on the other two, where `SUM` of an
/// integer expression is already one.
fn total_expression(backend: Backend) -> String {
    let sum = format!("COALESCE(SUM({}), 0)", length_expression(backend));
    match backend {
        Backend::Mysql => format!("CAST({sum} AS SIGNED)"),
        _ => sum,
    }
}
