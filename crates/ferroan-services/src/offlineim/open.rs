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
//   Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs
//   Addons/OpenSim.Addons.OfflineIM/Remote/OfflineIMServiceRobustConnector.cs
//   Source/OpenSim.Framework/ServiceAuth/ServiceAuth.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `[Messaging]` and `[DatabaseService]` keys `ferroan-robust` reads.
//!
//! `OfflineIMService`'s constructor reads `[DatabaseService]` first and then
//! lets every key `[Messaging]` names override it, including an empty one:
//! Nini's `GetString(key, current)` falls back only when the key is absent.
//! `Realm` defaults to `im_offline` and `MaxOfflineIMs` to 25, and both are
//! read from `[Messaging]` alone. An empty provider is the pin's
//! "No StorageProvider configured".
//!
//! The service auth comes from `ServiceAuth.Create(config, "Messaging")`, which
//! reads `AllowllHTTPRequestIn` from `[Network]` and then `[Messaging]`. As in
//! the other services here, `https_main` and an `AuthType` this build does not
//! implement refuse to start rather than being ignored.
//!
//! The first service this process opens runs `DeleteOld`, the two-week expiry,
//! because the pin's `m_Initialized` is static. A store that fails leaves the
//! flag clear, as the pin's does when `DeleteOld` throws.

use std::sync::Arc;

use ferroan_config::Config;
use ferroan_db::{Backend, Pool};

use super::http::OfflineImHttp;
use super::service::OfflineImService;
use super::store::{MAX_ROWS, OfflineImStore};

#[derive(Debug, thiserror::Error)]
pub enum OfflineImError {
    #[error("{0}")]
    Config(&'static str),
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Db(#[from] ferroan_db::DbError),
}

const SECTION: &str = "Messaging";
const DATABASE_SECTION: &str = "DatabaseService";
const DEFAULT_REALM: &str = "im_offline";
const DEFAULT_MAX: i64 = 25;

/// The connector the pin's grid file names, commented out by default
/// (`GridServer.ini.example` 130, under the comment "Uncomment this if you want
/// offline IM to work"), and the section it is configured from (`[Messaging]`,
/// 732–736).
const CONNECTOR: &str = "OpenSim.Addons.OfflineIM.dll:OfflineIMServiceRobustConnector";

impl OfflineImHttp {
    /// When this process serves `POST /offlineim`. The pin's
    /// `GridServiceConnectorLoader.LoadConnectors` (43–68) reads
    /// `[Startup] ServiceConnectors`, appends every non-empty `[ServiceList]`
    /// value, splits the result on `,`, on a space and on the newlines, and
    /// loads the module after each entry's port prefix. The stock grid file
    /// leaves the offline IM connector commented, so there the `[Messaging]`
    /// section alone does not publish the route, as it does not in Tranquillity.
    /// An ini with no connector list at all and the section does publish it,
    /// which is the rule the appearance and XBakes connectors follow here.
    ///
    /// The connector's port prefix is `${Const|PrivatePort}`, which is
    /// `[Network] port`, so the route is served on this process's listener and
    /// not on a second one.
    pub fn selected(config: &Config) -> bool {
        let startup = config.get("Startup", "ServiceConnectors");
        let has_list = config.section_names().any(|name| name == "ServiceList");
        if startup.is_none() && !has_list {
            return config.section_names().any(|name| name == SECTION);
        }
        startup
            .into_iter()
            .chain(config.keys("ServiceList").map(|(_, value)| value))
            .flat_map(|list| list.split([',', ' ', '\n', '\r', '\t']))
            .any(|entry| {
                let module = entry.split_once('/').map_or(entry, |(_, module)| module);
                module == CONNECTOR
            })
    }
}

impl OfflineImHttp {
    pub async fn open(config: &Config) -> Result<Self, OfflineImError> {
        let service = open_service(config).await?;
        let reject_shard =
            crate::auth::config_bool_either(config, SECTION, "AllowllHTTPRequestIn", false)
                .map_err(|error| OfflineImError::Message(error.to_string()))?;
        Ok(Self::new(Arc::new(service), !reject_shard))
    }
}

/// The `[Messaging]` service on its own, without the connector around it.
///
/// `Robust` builds one `OfflineIMService` and hands the same instance to every
/// service that takes one, and the hypergrid groups service is one of them
/// (`HGGroupsService.cs` 48-51, Q37f1). Ferroan has no composition root, so the
/// groups service opens a second pool to the database through here; the
/// two-week expiry stays once per process because [`DELETE_OLD_RUN`] is a static
/// and this is the same function either way.
pub(crate) async fn open_service(config: &Config) -> Result<OfflineImService, OfflineImError> {
    // [DatabaseService], then every key [Messaging] names.
    let mut provider = config
        .get(DATABASE_SECTION, "StorageProvider")
        .unwrap_or("")
        .to_string();
    let mut connection = config
        .get(DATABASE_SECTION, "ConnectionString")
        .unwrap_or("")
        .to_string();
    if let Some(text) = config.get(SECTION, "StorageProvider") {
        provider = text.to_string();
    }
    if let Some(text) = config.get(SECTION, "ConnectionString") {
        connection = text.to_string();
    }
    let realm = config.get(SECTION, "Realm").unwrap_or(DEFAULT_REALM);
    let max = match config.get(SECTION, "MaxOfflineIMs") {
        Some(text) => parse_max(text)?,
        None => DEFAULT_MAX,
    };
    if provider.is_empty() {
        return Err(OfflineImError::Config("No StorageProvider configured"));
    }
    if connection.is_empty() {
        return Err(OfflineImError::Config("No ConnectionString configured"));
    }
    crate::auth::refuse_transport(config, SECTION)
        .map_err(|error| OfflineImError::Message(error.to_string()))?;
    let backend = backend_of(&provider)?;
    let pool = Pool::open(backend, &connection, &["IM_Store"]).await?;
    let store = OfflineImStore::new(pool, realm)
        .map_err(|error| OfflineImError::Message(error.to_string()))?;
    let service = OfflineImService::new(store, max);
    if !DELETE_OLD_RUN.load(std::sync::atomic::Ordering::SeqCst) {
        // OfflineIMService runs DeleteOld on the first construction of the
        // process and only then sets its static flag.
        service
            .delete_old()
            .await
            .map_err(|error| OfflineImError::Message(error.to_string()))?;
        DELETE_OLD_RUN.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    Ok(service)
}

/// The pin's `m_Initialized`: the two-week expiry runs once per process.
static DELETE_OLD_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Test-only: let a second process-level expiry run be observed.
#[cfg(test)]
pub(crate) fn reset_delete_old() {
    DELETE_OLD_RUN.store(false, std::sync::atomic::Ordering::SeqCst);
}

/// `[Messaging] MaxOfflineIMs`. Nini's `GetInt` on a value that is not a number
/// was not established at the pin; Ferroan refuses to start rather than guess
/// between the default and an exception. A negative value is kept, as the pin
/// keeps it: every store is then refused at the cap.
///
/// A value above [`MAX_ROWS`] is refused too, and that half is Ferroan's and not
/// the pin's. The pin reads every row a principal holds (`OfflineIMService.cs`
/// 103–114), so any cap is servable there; this one refuses a read past
/// [`MAX_ROWS`], so a cap above it would admit writes no `METHOD=GET` could ever
/// deliver, and since `GetMessages` decodes the whole set before it deletes any,
/// those rows would stay until the two-week expiry removed them. That is the
/// state the per-row write guard exists to prevent, reached through the
/// configuration instead of through a document. Clamping was the other option and
/// was not taken: it would leave the service answering at a count the ini does
/// not name, with the only signal a diagnostics line.
fn parse_max(text: &str) -> Result<i64, OfflineImError> {
    let value: i64 = text.trim().parse().map_err(|_| {
        OfflineImError::Message("Messaging MaxOfflineIMs is not a whole number".to_string())
    })?;
    if let Ok(cap) = usize::try_from(value)
        && cap > MAX_ROWS
    {
        return Err(OfflineImError::Message(format!(
            "Messaging MaxOfflineIMs is {value}, above the {MAX_ROWS} rows one \
             read returns; lower it, or the service stores messages it cannot deliver"
        )));
    }
    Ok(value)
}

fn backend_of(provider: &str) -> Result<Backend, OfflineImError> {
    if provider.contains("SQLite") {
        Ok(Backend::Sqlite)
    } else if provider.contains("MySQL") {
        Ok(Backend::Mysql)
    } else if provider.contains("PGSQL") || provider.contains("Postgres") {
        Ok(Backend::Postgres)
    } else {
        Err(OfflineImError::Config(
            "this offline IM service opens SQLite, MySQL and PostgreSQL stores",
        ))
    }
}
