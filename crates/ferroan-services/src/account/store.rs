// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! SQLite `UserAccounts` rows.
//!
//! The column list is fixed in this file. `SQLiteGenericTableHandler` fills a
//! shared name list and then publishes it (TB8, `835d6cfe77`). sqlx has no
//! equivalent list, so a query cannot observe a half-built one.
//!
//! `REPLACE` omits `active`, which makes SQLite apply the default `TRUE`.
//! `UserCountry` is written on every store (Pin5, migration 5, TB13). An
//! omitted country is the empty default. `GetUsersWhere` returns the matching
//! rows (TB12): a non-zero scope is wrapped with the zero scope, and the id
//! list is bound. The search `LIKE` is the SQLite ASCII case-insensitive
//! operator. Equality stays case-sensitive.

use ferroan_db::Pool;
use sqlx::Row;
use uuid::Uuid;

use super::model::{Account, GOD_ID, ZERO_ID};
use super::search::search_words;
use super::urls::{service_urls_db, service_urls_from_db};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("this account service only opens a SQLite store")]
    NotSqlite,
    #[error("account database: {0}")]
    Db(#[from] sqlx::Error),
    #[error("account row is not readable: {0}")]
    Row(String),
    #[error("account table name is not an identifier")]
    Realm,
    /// What an inventory plugin raised. `CreateUser` has no `catch` between
    /// `StoreUserAccount` (791) and the inventory block (827-848), so the pin's
    /// own driver's exception reaches the caller with the account row already
    /// stored, and this variant is the same escape.
    #[error("inventory plugin: {0}")]
    Inventory(#[from] crate::inventory::StoreError),
    /// What an avatar plugin raised, for the same reason at 1010 and 1023.
    #[error("avatar plugin: {0}")]
    Avatar(#[from] crate::avatar::StoreError),
    /// The null the pin dereferences. `GetFolderForType` answers null when the
    /// principal has no root folder, and `CreateDefaultAppearanceEntries` reads
    /// `bodyPartsFolder.ID` at 870 without a test, so `NullReferenceException`
    /// escapes `CreateUser`. Ferroan answers an error instead and the row at
    /// 791 stays; `D-Q813b` records this divergence and its four raise sites.
    #[error("no {0} folder for the new principal, where the pin dereferences a null answer")]
    MissingFolder(&'static str),
    /// `EstablishAppearance` reads `m_AvatarService.GetAppearance` at 1010 with no
    /// null test, so the pin raises there when the ini names no avatar plugin and
    /// the account names a model. The recording has no case for that shape — its
    /// `no-avatar-service` case leaves the model empty, so it reaches
    /// `CreateDefaultAppearanceEntries`, which does test at 962 — and Ferroan
    /// answers it as this error: the account row stays and the call fails, which
    /// is the shape the pin's exception leaves. `D-Q813b` records it.
    #[error("the account names a model and this process serves no avatar plugin")]
    NoAvatarPlugin,
    /// The pin's own `throw new Exception("Model does not have wearables")` at
    /// 1045, whose message the `catch` at 1025-1029 logs. Both variants below and
    /// this one sit inside the `try` at 1019-1029, so the message is the only
    /// part of them that leaves the service and it is carried verbatim.
    #[error("Model does not have wearables")]
    NoWearables,
    /// `throw new Exception("Cannot locate new clothing folder(s)")` at 1051, the
    /// null the pin *throws* on rather than dereferencing: 1048 asks
    /// `GetFolderForType` for the destination's Clothing folder and 1051 refuses
    /// the transfer when the answer is null. No recorded case reaches it, because
    /// `CreateUser` has already made the principal's inventory by then and
    /// `EnsureSystemFolder` created the Clothing folder with it; a model whose
    /// appearance names a folder the destination does not have is the shape left.
    #[error("Cannot locate new clothing folder(s)")]
    NoClothingFolder,
}

pub struct AccountStore {
    pool: Pool,
    realm: String,
}

impl AccountStore {
    pub fn pool_occupancy(&self) -> (u32, u32) {
        self.pool.occupancy()
    }

    /// A handle that closes this store's pool outliving it, as
    /// [`crate::inventory::InventoryStore::closer`] is for that store. The
    /// account pool is the one a service opens from configuration rather than
    /// takes, so the caller that hands the store to a service has no other way
    /// to close it (`AccountHttp::closer` reaches it through this).
    pub(crate) fn closer(&self) -> ferroan_db::PoolCloser {
        self.pool.closer()
    }

    pub fn new(pool: Pool, realm: &str) -> Result<Self, StoreError> {
        if pool.sqlite().is_none() {
            return Err(StoreError::NotSqlite);
        }
        if !is_identifier(realm) {
            return Err(StoreError::Realm);
        }
        Ok(Self {
            pool,
            realm: realm.to_string(),
        })
    }

    fn pool(&self) -> &sqlx::sqlite::SqlitePool {
        // INFALLIBLE: new() returns StoreError::NotSqlite when sqlite() is None.
        #[allow(clippy::expect_used)]
        self.pool.sqlite().expect("checked in new")
    }

    /// Insert the grid god account when that principal is absent.
    ///
    /// The C# service does this on the first instance. Each database is
    /// checked on its own; there is no process-wide flag.
    pub async fn ensure_god(&self, created: i32) -> Result<(), StoreError> {
        let mut tx = self.pool().begin().await?;
        let existing = sqlx::query(&format!(
            "SELECT 1 FROM \"{}\" WHERE PrincipalID = ?",
            self.realm
        ))
        .bind(GOD_ID)
        .fetch_optional(&mut *tx)
        .await?;
        if existing.is_none() {
            sqlx::query(&format!(
                "REPLACE INTO \"{}\" \
                 (PrincipalID, ScopeID, FirstName, LastName, Email, Created, UserLevel, UserFlags, ServiceURLs) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                self.realm
            ))
            .bind(GOD_ID)
            .bind(ZERO_ID)
            .bind("GRID")
            .bind("SERVICES")
            .bind("")
            .bind(i64::from(created))
            .bind(240_i64)
            .bind(0_i64)
            .bind("")
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn get_where(&self, pairs: &[(&str, &str)]) -> Result<Vec<Account>, StoreError> {
        for (column, _) in pairs {
            if !is_known_column(column) {
                return Err(StoreError::Row(format!("unknown column {column}")));
            }
        }
        let sql = match pairs.len() {
            1 => format!(
                "SELECT {COLUMNS} FROM \"{}\" WHERE \"{}\" = ?",
                self.realm, pairs[0].0
            ),
            2 => format!(
                "SELECT {COLUMNS} FROM \"{}\" WHERE \"{}\" = ? AND \"{}\" = ?",
                self.realm, pairs[0].0, pairs[1].0
            ),
            3 => format!(
                "SELECT {COLUMNS} FROM \"{}\" WHERE \"{}\" = ? AND \"{}\" = ? AND \"{}\" = ?",
                self.realm, pairs[0].0, pairs[1].0, pairs[2].0
            ),
            _ => return Ok(Vec::new()),
        };
        let rows = match pairs.len() {
            1 => {
                sqlx::query(&sql)
                    .bind(pairs[0].1)
                    .fetch_all(self.pool())
                    .await?
            }
            2 => {
                sqlx::query(&sql)
                    .bind(pairs[0].1)
                    .bind(pairs[1].1)
                    .fetch_all(self.pool())
                    .await?
            }
            _ => {
                sqlx::query(&sql)
                    .bind(pairs[0].1)
                    .bind(pairs[1].1)
                    .bind(pairs[2].1)
                    .fetch_all(self.pool())
                    .await?
            }
        };
        rows.iter().map(account_from_row).collect()
    }

    pub async fn search(&self, scope_id: Uuid, query: &str) -> Result<Vec<Account>, StoreError> {
        let words = search_words(query.trim());
        if words.is_empty() || words.len() > 2 {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT {COLUMNS} FROM \"{}\" WHERE (ScopeID = ? OR ScopeID = '{ZERO_ID}') \
             AND (FirstName LIKE ? OR LastName LIKE ?)",
            self.realm
        );
        let scope = scope_id.to_string();
        let rows = if words.len() == 1 {
            let pattern = format!("{}%", words[0]);
            sqlx::query(&sql)
                .bind(scope)
                .bind(pattern.clone())
                .bind(pattern)
                .fetch_all(self.pool())
                .await?
        } else {
            sqlx::query(&sql)
                .bind(scope)
                .bind(format!("{}%", words[0]))
                .bind(format!("{}%", words[1]))
                .fetch_all(self.pool())
                .await?
        };
        rows.iter().map(account_from_row).collect()
    }

    /// SQLite `GetUsersWhere` for `PrincipalID in (...)`.
    ///
    /// A non-zero scope also matches the zero scope, as the store wraps the
    /// condition. Identifiers are bound; they are not interpolated.
    pub async fn get_by_ids(
        &self,
        scope_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Account>, StoreError> {
        let mut unique = Vec::new();
        for id in ids {
            if !unique.contains(id) {
                unique.push(*id);
            }
        }
        if unique.is_empty() {
            return Ok(Vec::new());
        }
        let marks = "?,".repeat(unique.len());
        let marks = marks.trim_end_matches(',');
        let sql = if scope_id.is_nil() {
            format!(
                "SELECT {COLUMNS} FROM \"{}\" WHERE PrincipalID IN ({marks})",
                self.realm
            )
        } else {
            format!(
                "SELECT {COLUMNS} FROM \"{}\" WHERE (ScopeID = ? OR ScopeID = '{ZERO_ID}') \
                 AND (PrincipalID IN ({marks}))",
                self.realm
            )
        };
        let mut query = sqlx::query(&sql);
        if !scope_id.is_nil() {
            query = query.bind(scope_id.to_string());
        }
        for id in &unique {
            query = query.bind(id.to_string());
        }
        let rows = query.fetch_all(self.pool()).await?;
        rows.iter().map(account_from_row).collect()
    }

    /// `StoreUserAccount`. `UserCountry` is always named so `REPLACE` does not
    /// reset it to the empty default.
    pub async fn store_account(&self, account: &Account) -> Result<bool, StoreError> {
        let title = account
            .user_title
            .as_ref()
            .filter(|text| !text.is_empty())
            .cloned();
        let country = account.user_country.clone().unwrap_or_default();
        let urls = service_urls_db(&account.service_urls);
        let done = if let Some(title) = title {
            sqlx::query(&format!(
                "REPLACE INTO \"{}\" (PrincipalID, ScopeID, FirstName, LastName, Email, ServiceURLs, \
                 Created, UserLevel, UserFlags, DisplayName, NameChanged, UserTitle, UserCountry) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                self.realm
            ))
            .bind(account.principal_id.to_string())
            .bind(account.scope_id.to_string())
            .bind(&account.first_name)
            .bind(&account.last_name)
            .bind(&account.email)
            .bind(urls)
            .bind(i64::from(account.created))
            .bind(i64::from(account.user_level))
            .bind(i64::from(account.user_flags))
            .bind(account.display_name.clone())
            .bind(i64::from(account.name_changed))
            .bind(title)
            .bind(country)
            .execute(self.pool())
            .await?
        } else {
            sqlx::query(&format!(
                "REPLACE INTO \"{}\" (PrincipalID, ScopeID, FirstName, LastName, Email, ServiceURLs, \
                 Created, UserLevel, UserFlags, DisplayName, NameChanged, UserCountry) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                self.realm
            ))
            .bind(account.principal_id.to_string())
            .bind(account.scope_id.to_string())
            .bind(&account.first_name)
            .bind(&account.last_name)
            .bind(&account.email)
            .bind(urls)
            .bind(i64::from(account.created))
            .bind(i64::from(account.user_level))
            .bind(i64::from(account.user_flags))
            .bind(account.display_name.clone())
            .bind(i64::from(account.name_changed))
            .bind(country)
            .execute(self.pool())
            .await?
        };
        Ok(done.rows_affected() > 0)
    }
}

const COLUMNS: &str = "PrincipalID, ScopeID, FirstName, LastName, Email, ServiceURLs, Created, \
     UserLevel, UserFlags, UserTitle, UserCountry, DisplayName, NameChanged";

fn is_known_column(name: &str) -> bool {
    matches!(
        name,
        "PrincipalID" | "ScopeID" | "FirstName" | "LastName" | "Email"
    )
}

fn is_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    name.len() <= 64 && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn account_from_row(row: &sqlx::sqlite::SqliteRow) -> Result<Account, StoreError> {
    let principal = text(row, "PrincipalID")?;
    let scope = text(row, "ScopeID")?;
    let principal_id = Uuid::parse_str(&principal).map_err(|_| StoreError::Row(principal))?;
    let scope_id = Uuid::parse_str(&scope).unwrap_or(Uuid::nil());
    let created = required_i32(row, "Created")?;
    Ok(Account {
        first_name: text(row, "FirstName")?,
        last_name: text(row, "LastName")?,
        email: text(row, "Email")?,
        principal_id,
        scope_id,
        user_level: optional_i32(row, "UserLevel")?,
        user_flags: optional_i32(row, "UserFlags")?,
        user_title: Some(text(row, "UserTitle")?),
        user_country: Some(text(row, "UserCountry")?),
        local_to_grid: true,
        service_urls: service_urls_from_db(&text(row, "ServiceURLs")?),
        created,
        display_name: Some(text(row, "DisplayName")?),
        name_changed: optional_u32(row, "NameChanged")?,
    })
}

fn text(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<String, StoreError> {
    let value: Option<String> = row
        .try_get(name)
        .map_err(|error| StoreError::Row(error.to_string()))?;
    Ok(value.unwrap_or_default())
}

fn required_i32(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<i32, StoreError> {
    let value: Option<i64> = row
        .try_get(name)
        .map_err(|error| StoreError::Row(error.to_string()))?;
    let Some(value) = value else {
        return Err(StoreError::Row(format!("{name} is missing")));
    };
    i32::try_from(value).map_err(|_| StoreError::Row(format!("{name} is out of range")))
}

fn optional_i32(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<i32, StoreError> {
    let value: Option<i64> = row
        .try_get(name)
        .map_err(|error| StoreError::Row(error.to_string()))?;
    match value {
        Some(value) => Ok(i32::try_from(value).unwrap_or(0)),
        None => Ok(0),
    }
}

fn optional_u32(row: &sqlx::sqlite::SqliteRow, name: &str) -> Result<u32, StoreError> {
    let value: Option<i64> = row
        .try_get(name)
        .map_err(|error| StoreError::Row(error.to_string()))?;
    match value {
        Some(value) => Ok(u32::try_from(value).unwrap_or(0)),
        None => Ok(0),
    }
}
