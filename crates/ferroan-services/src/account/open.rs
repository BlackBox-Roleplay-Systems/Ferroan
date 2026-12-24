// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `[UserAccountService]` keys `ferroan-robust` reads.
//!
//! Storage provider and connection string follow `UserAccountServiceBase`:
//! the account section wins, and an empty value falls through to
//! `[DatabaseService]`. Only SQLite is opened, against a file already at
//! UserAccount version 4. `AuthType = BasicHttpAuthentication` and
//! `https_main = true` refuse to start.
//!
//! The five plugin keys the pin reads at `UserAccountService.cs` 64-82 are split
//! in two. `GridService`, `AuthenticationService` and `GridUserService` are still
//! refused rather than skipped, because those plugins belong to later rows.
//! `InventoryService` and `AvatarService` are served, and [`super::plugins`] takes
//! them: the key is checked for a module name this build can serve, and the
//! handle comes from the caller, which already opened that service, because
//! opening a second pool here would put two connections on one store behind one
//! principal. A key this build cannot serve, or one it can serve with no handle
//! to go with it, refuses the startup by name.

use std::sync::Arc;

use ferroan_config::Config;
use ferroan_db::{Backend, Pool};

use super::http::AccountHttp;
use super::plugins::AccountPlugins;
use super::service::{AccountService, SystemClock};
use super::store::AccountStore;

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("{0}")]
    Config(&'static str),
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Db(#[from] ferroan_db::DbError),
    #[error(transparent)]
    Store(#[from] super::store::StoreError),
}

const SECTION: &str = "UserAccountService";
/// The three plugin keys whose services belong to later rows, refused by name as
/// they always were.
const LATER_PLUGINS: &[&str] = &["GridService", "AuthenticationService", "GridUserService"];

/// Read one of the two plugin keys Q813b serves in process, as the module name
/// `class` it must carry. `LoadPlugin<T>` (64-82) takes an `assembly.dll:Class`
/// string, so a bare class name is accepted the way `LocalServiceModule`'s is,
/// and anything else — a connector DLL, a remote stub, a misspelling — is
/// refused by name.
fn served_plugin<'a>(
    config: &'a Config,
    key: &str,
    class: &str,
) -> Result<Option<&'a str>, AccountError> {
    match nonempty(config, SECTION, key) {
        None => Ok(None),
        Some(value) if value == class || value.ends_with(&format!(":{class}")) => Ok(Some(value)),
        Some(value) => Err(AccountError::Message(format!(
            "{key} is set to {value}; this build serves {class} in process and no connector"
        ))),
    }
}

/// The ini names a plugin and the process holds no handle for it. The pin
/// loads the DLL here and this build cannot: the service is opened once, by
/// whoever serves it, and a second pool on one store is not opened to supply
/// the plugin.
fn handle_missing(key: &str) -> AccountError {
    AccountError::Message(format!(
        "[UserAccountService] {key} is set and this process was handed no handle for it"
    ))
}

impl AccountHttp {
    /// Open against the two in-process handles the caller already holds, or
    /// `None` for a plugin the ini does not name.
    pub async fn open(config: &Config) -> Result<Self, AccountError> {
        Self::open_with(config, None, None).await
    }

    /// [`Self::open`] with the handles `ferroan-robust` opened for
    /// `[InventoryService]` and `[AvatarService]`. Every store is the caller's:
    /// this function opens the account pool and nothing else.
    pub async fn open_with(
        config: &Config,
        inventory: Option<Arc<crate::inventory::InventoryService>>,
        avatar: Option<Arc<crate::avatar::AvatarService>>,
    ) -> Result<Self, AccountError> {
        let module = nonempty(config, SECTION, "LocalServiceModule")
            .ok_or(AccountError::Config("No LocalServiceModule in config file"))?;
        if module != "UserAccountService" && !module.ends_with(":UserAccountService") {
            return Err(AccountError::Config(
                "only OpenSim.Services.UserAccountService.dll:UserAccountService is served",
            ));
        }
        if https_main(config)? {
            return Err(AccountError::Config(
                "https_main is set and this build serves HTTP only",
            ));
        }
        let auth = auth_type(config);
        if auth != "None" && auth != "TrustedGridAuthentication" {
            return Err(AccountError::Message(format!(
                "AuthType {auth} is not implemented"
            )));
        }
        for key in LATER_PLUGINS {
            if nonempty(config, SECTION, key).is_some() {
                return Err(AccountError::Message(format!(
                    "{key} is set; this row does not load that plugin"
                )));
            }
        }
        let inventory_module = served_plugin(config, "InventoryService", "XInventoryService")?;
        let avatar_module = served_plugin(config, "AvatarService", "AvatarService")?;
        // 827 tests `m_InventoryService != null` and 962 tests
        // `m_AvatarService != null`, and both fields are null unless the ini
        // named the DLL at 76-82. A key the ini sets needs the handle this
        // process already holds for that service, because opening a second pool
        // here would put two connections on one store behind one principal; a
        // handle the caller handed in for a key the ini leaves unset is not
        // loaded, which is what the pin's null field does.
        if inventory_module.is_some() && inventory.is_none() {
            return Err(handle_missing("InventoryService"));
        }
        if avatar_module.is_some() && avatar.is_none() {
            return Err(handle_missing("AvatarService"));
        }
        let provider = nonempty(config, SECTION, "StorageProvider")
            .or_else(|| nonempty(config, "DatabaseService", "StorageProvider"))
            .ok_or(AccountError::Config("No StorageProvider configured"))?;
        if !provider.contains("SQLite") {
            return Err(AccountError::Config(
                "this account service only opens a SQLite store; MySQL and PostgreSQL wait for P1.A1 (#59)",
            ));
        }
        let connection = nonempty(config, SECTION, "ConnectionString")
            .or_else(|| nonempty(config, "DatabaseService", "ConnectionString"))
            .ok_or(AccountError::Config("No ConnectionString configured"))?;
        let realm = nonempty(config, SECTION, "Realm").unwrap_or("UserAccounts");
        let pool = Pool::open(Backend::Sqlite, connection, &["UserAccount"]).await?;
        let store = AccountStore::new(pool, realm)?;
        let plugins = AccountPlugins::in_process(
            inventory.filter(|_| inventory_module.is_some()),
            avatar.filter(|_| avatar_module.is_some()),
            // 84 reads the key with a false default, exactly here.
            config_bool(config, "CreateDefaultAvatarEntries", false)?,
        );
        let service = AccountService::open(store, Arc::new(SystemClock), plugins).await?;
        let allow_create_user = config_bool(config, "AllowCreateUser", false)?;
        let allow_set_account = config_bool(config, "AllowSetAccount", false)?;
        let reject_shard_header = !config_bool_either(config, "AllowllHTTPRequestIn", false)?;
        Ok(Self::new(
            service,
            allow_create_user,
            allow_set_account,
            reject_shard_header,
        ))
    }
}

fn auth_type(config: &Config) -> &str {
    let mut found = "None";
    for section in ["Network", SECTION] {
        if let Some(value) = nonempty(config, section, "AuthType") {
            found = value;
        }
    }
    found
}

fn https_main(config: &Config) -> Result<bool, AccountError> {
    config_bool_in(config, "Network", "https_main", false)
}

fn config_bool(config: &Config, key: &str, default: bool) -> Result<bool, AccountError> {
    config_bool_in(config, SECTION, key, default)
}

fn config_bool_either(config: &Config, key: &str, default: bool) -> Result<bool, AccountError> {
    let mut value = default;
    for section in ["Network", SECTION] {
        if config.get(section, key).is_some() {
            value = config_bool_in(config, section, key, value)?;
        }
    }
    Ok(value)
}

fn config_bool_in(
    config: &Config,
    section: &str,
    key: &str,
    default: bool,
) -> Result<bool, AccountError> {
    let Some(text) = config.get(section, key) else {
        return Ok(default);
    };
    if text.is_empty() {
        return Ok(default);
    }
    match text.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Ok(true),
        "false" | "no" | "off" => Ok(false),
        _ => Err(AccountError::Message(format!(
            "{section} {key} is not a boolean"
        ))),
    }
}

fn nonempty<'a>(config: &'a Config, section: &str, key: &str) -> Option<&'a str> {
    config.get(section, key).filter(|value| !value.is_empty())
}
