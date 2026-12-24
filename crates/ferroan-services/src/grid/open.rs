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
//   Source/OpenSim.Services.GridService/GridServiceBase.cs (the storage keys
//     38–77)
//   Source/OpenSim.Services.GridService/GridService.cs (the [GridService]
//     settings 65–86, with AllowHypergridMapSearch at 55 and 81 and
//     SuppressConsoleCommands at 67–85; SetExtraServiceURLs 144–233 and
//     GetExtraFeatures 1149–1152)
//   Source/OpenSim.Framework/GridInfo.cs (OSHHTPHost 187–273)
//   Source/OpenSim.Framework/ServiceAuth/ServiceAuth.cs (Create 39–67)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Opening the grid service from the `[GridService]` section.
//!
//! `GridServiceBase` reads `StorageProvider` and `ConnectionString` from
//! `[DatabaseService]` and lets a present `[GridService]` key override them,
//! empty included; `Realm` defaults to `regions`. The pin loads any
//! `IRegionData` plugin (`GridServiceBase.cs` 74) and the pin has three of
//! them — `NullRegionData.cs` 36, `MySQLRegionData.cs` 37 and
//! `PGSQLRegionData.cs` 42 — and no SQLite one, so a `StorageProvider` naming
//! `OpenSim.Data.PGSQL.dll` is a configuration the pin serves. This opener
//! serves the Null and MySQL stores Q29a ported and refuses every other
//! provider, the PostgreSQL regions store Q29b added to this crate included:
//! a departure from the pin, recorded in docs/found/Q29c.md, because the
//! row's acceptance clause is the Null provider and MySQL and wiring the
//! third store into the opener is not this row's. The pin's
//! `AuthenticationService` key loads an in-process authentication plugin,
//! which this build does not have, so a non-empty value refuses here rather
//! than being ignored — `No authentication possible` is then the
//! registration's answer, as with the pin's absent service
//! (docs/found/Q29c.md). `SuppressConsoleCommands` (67–85) gates the console
//! command registration in `ferroan-robust` and `SetExtraServiceURLs` (137),
//! which this opener runs for the extra features the service carries;
//! `AllowHypergridMapSearch` (55 and 81) and the four keys `HypergridLinker`'s
//! constructor reads (69–95) are P1.14a2a's, and the gate at 69–72 decides
//! whether this opener builds a transport at all
//! (D-Q37a2a-the-map-search-turns-on-with-the-linker).
//!
//! `SetExtraServiceURLs` (144–233) builds the extra-features dictionary the
//! constructor holds and `GetExtraFeatures` (1149–1152) answers. The pin's
//! dictionary is a static field written once per construction; one process
//! holds one grid service, so [`extra_features`] builds the same pairs in the
//! same insertion order for the service to carry.

use std::sync::Arc;

use ferroan_config::Config;
use ferroan_db::Pool;

use crate::dotnet::parse_i32;
use crate::regions::{MySqlRegionData, NullRegionData, RegionStore};

use super::gatekeeper_connector::connector_http;
use super::host_name::check_host_name;
use super::http::GridHttp;
use super::hypergrid_linker::HypergridLinker;
use super::service::{GridService, GridSettings, SystemClock};

/// The realm the pin defaults to.
pub const DEFAULT_REALM: &str = "regions";

#[derive(Debug, thiserror::Error)]
pub enum GridError {
    #[error("grid configuration: {0}")]
    Config(&'static str),
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Db(#[from] ferroan_db::DbError),
    #[error(transparent)]
    Store(#[from] crate::regions::RegionStoreError),
}

impl GridHttp {
    pub async fn open(config: &Config) -> Result<Self, GridError> {
        if !matches!(
            config.get("GridService", "LocalServiceModule"),
            Some(
                "GridService"
                    | "OpenSim.Services.GridService.dll"
                    | "OpenSim.Services.GridService.dll:GridService"
            )
        ) {
            return Err(GridError::Config(
                "expected LocalServiceModule OpenSim.Services.GridService.dll:GridService",
            ));
        }
        refuse_transport(config)?;
        authentication_service(config)?;
        // The pin's ServiceAuth.Create adds DisallowLlHttpRequest unless the
        // section or [Network] allows the script HTTP marker in, and the
        // latter section wins (Util.GetConfigVarFromSections).
        let allow_shard = either_bool(config, "AllowllHTTPRequestIn", false)?;

        let provider = setting(config, "StorageProvider").unwrap_or("");
        let mut pool = None;
        let store: Arc<dyn RegionStore> = match provider {
            "OpenSim.Data.Null.dll" | "OpenSim.Data.Null.dll:NullRegionData" => {
                // The connection string only decides the instance: the pin's
                // "!static" keeps its own map and every other value joins the
                // process instance, the first default one winning.
                match setting(config, "ConnectionString") {
                    Some("!static") => Arc::new(NullRegionData::local()),
                    _ => Arc::new(NullRegionData::shared()),
                }
            }
            "OpenSim.Data.MySQL.dll" | "OpenSim.Data.MySQL.dll:MySQLRegionData" => {
                let connection = setting(config, "ConnectionString")
                    .filter(|value| !value.is_empty())
                    .ok_or(GridError::Config("missing ConnectionString"))?;
                let realm = realm(config);
                let db = Pool::open(ferroan_db::Backend::Mysql, connection, &["GridStore"]).await?;
                let mysql = db
                    .mysql()
                    .ok_or(GridError::Config("expected a MySQL pool"))?;
                // MySqlRegionData holds a pool clone, which keeps the shared
                // inner alive after the wrapper drops; the handle keeps the
                // closer and the occupancy readout (docs/TESTING.md).
                let store = MySqlRegionData::new(mysql.clone(), &realm)?;
                pool = Some(db);
                Arc::new(store)
            }
            _ => {
                return Err(GridError::Config(
                    "expected a Null or MySQL StorageProvider",
                ));
            }
        };

        let settings = settings(config)?;
        // `GridService.cs` 137–138: the extra features are built only when the
        // console commands are not suppressed, and the two share the one key.
        let extra_features = if settings.suppress_console_commands {
            Vec::new()
        } else {
            extra_features(config)
        };
        let mut service = GridService::<dyn RegionStore, SystemClock>::new(
            Arc::clone(&store),
            Arc::new(SystemClock),
            settings,
            extra_features,
        );
        // `GridService.cs` 140: the linker is built from the same config and the
        // same store the service holds, and is not gated on
        // `SuppressConsoleCommands`. The transport is built only when the
        // gate at `HypergridLinker.cs` 69–72 is open, so a grid that never links
        // builds no HTTP client it would never send through. The pin has no
        // failure here — its constructor throws, and 545 dereferences the field
        // without a test — so a refusal from `HasHGConfig` (93–95) is this
        // opener's own, and the throw the pin's readers would make is recorded
        // under docs/tranquillity-bugs.
        if HypergridLinker::<dyn RegionStore>::enabled(config).map_err(GridError::Message)? {
            let http = connector_http().map_err(|error| GridError::Message(error.to_string()))?;
            if let Some(linker) = HypergridLinker::open(config, Arc::clone(&store), Arc::new(http))
                .map_err(GridError::Message)?
            {
                service = service.with_linker(Arc::new(linker));
            }
        }
        Ok(Self::with_pool(Arc::new(service), !allow_shard, pool))
    }
}

fn settings(config: &Config) -> Result<GridSettings, GridError> {
    let mut region_flags = Vec::new();
    for (key, value) in config.keys("GridService") {
        if key.starts_with("Region_") {
            region_flags.push((key.to_owned(), value.to_owned()));
        }
    }

    Ok(GridSettings {
        // `AllowHypergridMapSearch` (`GridService.cs` 55 and 81), which
        // `GetRegionByURI` (566) and `GetRegionsByURI` (688) test before they
        // search a remote map and link a region across.
        allow_hypergrid_map_search: section_bool(config, "AllowHypergridMapSearch", false)?,
        delete_on_unregister: section_bool(config, "DeleteOnUnregister", true)?,
        allow_duplicate_names: section_bool(config, "AllowDuplicateNames", false)?,
        default_region_flags: config
            .get("GridService", "DefaultRegionFlags")
            .unwrap_or("")
            .to_owned(),
        region_flags,
        // `GridService.cs` 85: the pin's `GetBoolean` on the one key, read the
        // same way as the two above; it gates the console commands here and
        // `SetExtraServiceURLs` in `open`.
        suppress_console_commands: section_bool(config, "SuppressConsoleCommands", false)?,
    })
}

/// `SetExtraServiceURLs` (`GridService.cs` 144–233): the extra-features
/// pairs, in the order the pin's dictionary writes them. The pin returns
/// without writing anything when either `[LoginService]` or `[GridService]` is
/// absent (149–150); `ExportSupported` (203) is the one unconditional key.
///
/// The multi-section reads are `Util.GetConfigVarFromSections`
/// (`Util.cs` 2154–2176): a present section answers its key — an empty value
/// included, which overwrites what an earlier section found — and an absent
/// section or key leaves the value standing. The `GatekeeperURIAlias` read
/// (205–206) names the section `"Const, Startup"` as one string, which no
/// parsed ini ever holds; the two sections behind it are the ones that answer,
/// and [TRANQUILLITY_BUGS.md](../../../TRANQUILLITY_BUGS.md) records the dead
/// entry.
pub fn extra_features(config: &Config) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let present = |name: &str| config.section_names().any(|section| section == name);
    if !present("LoginService") || !present("GridService") {
        return pairs;
    }

    // 154–156: SearchURL, verbatim.
    if let Some(value) = non_empty(config.get("LoginService", "SearchURL")) {
        pairs.push(("search-server-url".to_owned(), value.to_owned()));
    }

    // 158–166: MapTileURL, trimmed, and one that does not end with `/` gains
    // one — the comment at 161 says the viewer does not check.
    if let Some(value) = non_empty(config.get("LoginService", "MapTileURL")) {
        let mut value = value.trim().to_owned();
        if !value.ends_with('/') {
            value.push('/');
        }
        pairs.push(("map-server-url".to_owned(), value));
    }

    // 168–170: DestinationGuide, verbatim.
    if let Some(value) = non_empty(config.get("LoginService", "DestinationGuide")) {
        pairs.push(("destination-guide-url".to_owned(), value.to_owned()));
    }

    // 172–175: GatekeeperURI from [Startup] then [Hypergrid].
    let value = config_var(config, "GatekeeperURI", &["Startup", "Hypergrid"]);
    if !value.is_empty() {
        pairs.push(("GridURL".to_owned(), value));
    }

    // 177–183: GridName from [Const] then [Hypergrid], and the empty one falls
    // through to `gridname` in [GridInfo] then [GridInfoService]. The key
    // changes case between the two reads, and Nini's keys are case-sensitive,
    // so the two reads are different keys.
    let mut value = config_var(config, "GridName", &["Const", "Hypergrid"]);
    if value.is_empty() {
        value = config_var(config, "gridname", &["GridInfo", "GridInfoService"]);
    }
    if !value.is_empty() {
        pairs.push(("GridName".to_owned(), value));
    }

    // 185–191: the same two reads for GridNick.
    let mut value = config_var(config, "GridNick", &["Const", "Hypergrid"]);
    if value.is_empty() {
        value = config_var(config, "gridnick", &["GridInfo", "GridInfoService"]);
    }
    if !value.is_empty() {
        pairs.push(("GridNick".to_owned(), value));
    }

    // 193–201: GridStatus and GridStatusRSS from [GridInfo] then
    // [GridInfoService].
    let value = config_var(config, "GridStatus", &["GridInfo", "GridInfoService"]);
    if !value.is_empty() {
        pairs.push(("GridStatus".to_owned(), value));
    }
    let value = config_var(config, "GridStatusRSS", &["GridInfo", "GridInfoService"]);
    if !value.is_empty() {
        pairs.push(("GridStatusRSS".to_owned(), value));
    }

    // 203: ExportSupported, always, with the pin's own default. A present
    // empty value is written as the empty string: this key has no
    // `IsNullOrEmpty` test above it.
    pairs.push((
        "ExportSupported".to_owned(),
        config
            .get("GridService", "ExportSupported")
            .unwrap_or("true")
            .to_owned(),
    ));

    // 205–230: GatekeeperURIAlias, split on commas with no trimming — the
    // pin's read here passes each entry to `OSHHTPHost` as it stands (217),
    // unlike `GridInfo.cs` 416, which trims. The whitespace test at 208 is
    // `IsNullOrWhiteSpace`, wider than the `IsNullOrEmpty` the reads above
    // use. The comma follows each valid entry whose index stands below the
    // last (219–221), whatever the entries behind it answer: a refused entry
    // leaves the comma its valid predecessor wrote, so a list ending in a
    // refused alias carries a trailing comma — the recording's
    // `the grid extra features` step keeps one. A list with no valid entry
    // writes no key (225–228).
    let value = config_var(
        config,
        "GatekeeperURIAlias",
        &["Const, Startup", "Hypergrid", "GatekeeperService"],
    );
    if !value.trim().is_empty() {
        let aliases: Vec<&str> = value.split(',').collect();
        // `split` answers at least one entry, so the last index is sound.
        let last = aliases.len() - 1;
        let mut joined = String::new();
        for (index, alias) in aliases.iter().enumerate() {
            if let Some(uri) = http_host_uri(alias) {
                joined.push_str(&uri);
                if index < last {
                    joined.push(',');
                }
            }
        }
        if !joined.is_empty() {
            pairs.push(("GridURLAlias".to_owned(), joined));
        }
    }

    pairs
}

/// A present value that is not the empty string, as the pin's
/// `!string.IsNullOrEmpty(configVal)` tests read.
fn non_empty(value: Option<&str>) -> Option<&str> {
    value.filter(|text| !text.is_empty())
}

/// `Util.GetConfigVarFromSections<string>` (`Util.cs` 2154–2176) with an empty
/// default: the later sections overwrite, and a present empty value overwrites
/// what an earlier section found.
fn config_var(config: &Config, key: &str, sections: &[&str]) -> String {
    let mut value = String::new();
    for section in sections {
        if let Some(text) = config.get(section, key) {
            value = text.to_owned();
        }
    }
    value
}

/// `OSHHTPHost(string url, false)` (`GridInfo.cs` 187–273) without the DNS
/// resolve: the URI the constructor answers for a `GatekeeperURIAlias` entry,
/// or `None` when it refuses the entry.
///
/// The walk is the constructor's, in its order: the text is lower-cased, one
/// trailing `/` is dropped from the counted length, an `http`/`https` prefix
/// moves the start past it, the first `:` at or after the start splits host
/// and port, and the host is gated through `Uri.CheckHostName` — the pin
/// refuses `Unknown` and `Basic`, and the runtime never answers `Basic`
/// ([`check_host_name`] carries that, its `None` being `Unknown`). The port
/// must parse as an `Int32` (`Int32.TryParse`, the probed
/// [`parse_i32`]) inside 0..=65535. Every read the constructor would run off
/// the text — `url[4]` on a four-character `http`, the port search past the
/// end — is its caught exception, and the entry is refused.
///
/// The lower-casing is Rust's `to_lowercase` against the pin's
/// `ToLowerInvariant`; the two agree on ASCII and not necessarily outside it
/// (D163), and an alias that is a host name is ASCII in practice.
fn http_host_uri(url: &str) -> Option<String> {
    if url.is_empty() {
        return None;
    }
    // `url.ToLowerInvariant()` (199), and the walk counts UTF-16 code units
    // as C# indexes them (201–250).
    let units: Vec<u16> = url.to_lowercase().encode_utf16().collect();
    let mut urllen = units.len();
    if urllen > 0 && units[urllen - 1] == u16::from(b'/') {
        urllen -= 1;
    }

    let mut secure = false;
    let start;
    if units.len() >= 4
        && units[..4]
            == [
                u16::from(b'h'),
                u16::from(b't'),
                u16::from(b't'),
                u16::from(b'p'),
            ]
    {
        // `url[4]` (205) throws on a four-character text, and the search
        // below throws on a negative count; both are the pin's catch.
        if urllen < 5 {
            return None;
        }
        if units[4] == u16::from(b's') {
            start = 8;
            secure = true;
        } else {
            start = 7;
        }
        if start > urllen {
            return None;
        }
    } else {
        start = 0;
    }

    // `url.IndexOf(':', start, urllen - start)` (219).
    let found = units[start..urllen]
        .iter()
        .position(|unit| *unit == u16::from(b':'))
        .map(|offset| start + offset)
        .filter(|index| *index > 0);

    let (host_units, port_text): (&[u16], Option<&[u16]>) = match found {
        Some(index) => (&units[start..index], Some(&units[index + 1..urllen])),
        None => (&units[start..urllen], None),
    };
    // `Uri.CheckHostName` refuses `Unknown` and `Basic` (223, 236); the port
    // never answers `Basic`, so `None` is the only refusal.
    check_host_name(host_units)?;
    let host = String::from_utf16(host_units).ok()?;

    match port_text {
        Some(text) => {
            let port = parse_i32(&String::from_utf16_lossy(text))?;
            if !(0..=65535).contains(&port) {
                return None;
            }
            let scheme = if secure { "https" } else { "http" };
            Some(format!("{scheme}://{host}:{port}"))
        }
        None => {
            let (scheme, port) = if secure { ("https", 443) } else { ("http", 80) };
            Some(format!("{scheme}://{host}:{port}"))
        }
    }
}

/// `GridServiceBase`: a present `[GridService]` key wins, an empty one
/// included; otherwise `[DatabaseService]` answers; otherwise nothing.
fn setting<'a>(config: &'a Config, key: &str) -> Option<&'a str> {
    config
        .get("GridService", key)
        .or_else(|| config.get("DatabaseService", key))
}

fn realm(config: &Config) -> String {
    config
        .get("GridService", "Realm")
        .unwrap_or(DEFAULT_REALM)
        .to_owned()
}

/// `Util.GetConfigVarFromSections` over `[Network]` and the section: the
/// latter section overwrites, and an empty value counts as present.
fn either_bool(config: &Config, key: &str, default: bool) -> Result<bool, GridError> {
    let mut value = default;
    for section in ["Network", "GridService"] {
        let Some(text) = config.get(section, key) else {
            continue;
        };
        value = parse_bool(section, key, text)?;
    }
    Ok(value)
}

/// A `[GridService]`-only boolean, as the pin's `gridConfig.GetBoolean`
/// reads: an absent key is the default, and a present value - the empty one
/// included - must be one the pin's `GetBoolean` answers. The pin's
/// `ArgumentException` refusal fails the service start there; here it fails
/// the open, which is the same observable outcome for a grid client.
fn section_bool(config: &Config, key: &str, default: bool) -> Result<bool, GridError> {
    match config.get("GridService", key) {
        Some(text) => parse_bool("GridService", key, text),
        None => Ok(default),
    }
}

/// The pin's boolean acceptance, probed on .NET 10.0.114 with nini-core
/// 0.9.2.16, the version the pin's own restore resolves: `GetBoolean`
/// answers only a case-insensitive `true` or `false` with the U+0009-U+000D
/// and U+0020 edges Nini's own load trims, and throws `ArgumentException`
/// for `yes`, `no`, `on`, `off`, `1`, `0`, `2`, `-1`, `true x`, the empty
/// value, `xyz`, `T` and `F` alike; an absent key is the default. The
/// branch's former `yes`/`on` acceptance had the pin throwing where it
/// answered, so the set is exactly the probed one.
pub(crate) fn parse_bool(section: &str, key: &str, text: &str) -> Result<bool, GridError> {
    let trimmed =
        text.trim_matches(|c: char| matches!(c, '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' '));
    match trimmed.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(GridError::Message(format!(
            "{section} {key} is not a boolean"
        ))),
    }
}

fn refuse_transport(config: &Config) -> Result<(), GridError> {
    // An empty `https_main` is a present value the pin's `GetBoolean`
    // throws on (probed), so it refuses here too; only an absent key is
    // the pin's false default.
    let https = match config.get("Network", "https_main") {
        Some(text) => parse_bool("Network", "https_main", text)?,
        None => false,
    };
    if https {
        return Err(GridError::Config(
            "https_main is set and this build serves HTTP only",
        ));
    }
    // `AuthType` is the one key here whose empty value is not a refusal, and the
    // two keys above and below it answer the opposite way, so the difference is
    // measured rather than assumed. The pin reads `AuthType` at `ServiceAuth.cs`
    // 49 through the same `GetConfigVarFromSections` helper, and Nini's
    // `GetString` answers a present empty key with `""` rather than the carried
    // default: probed on nini-core 0.9.2.16 under .NET 10.0.114, `AuthType =`,
    // `AuthType = ""` and a whitespace-only value all store `""` and overwrite
    // the default, while an absent key stores it (the same probe's Boolean arm
    // throws `ArgumentException` on the empty value, which is why `either_bool`
    // above refuses). What the pin then does with `""` is the whole of it:
    // `ServiceAuth.cs` 51-63 switches on the value with no default arm, so `""`
    // matches no case and installs no authenticator exactly as `"None"` does.
    // For this one observable an empty value is therefore the pin's absent key,
    // and the guard keeps it that way. The pin's resolution and this build's part
    // company observably only where `[Network]` names an authenticator this build
    // does not implement and `[GridService]` then empties it: the pin resolves
    // `""` and serves unauthenticated, this build refuses, which is the recorded
    // unimplemented-`AuthType` departure and not this rule. Both halves are
    // recorded in docs/found/Q29c.md.
    let mut auth = "None".to_owned();
    for section in ["Network", "GridService"] {
        if let Some(value) = config.get(section, "AuthType")
            && !value.is_empty()
        {
            auth = value.to_owned();
        }
    }
    if !matches!(auth.as_str(), "None" | "TrustedGridAuthentication") {
        return Err(GridError::Message(format!(
            "AuthType {auth} is not implemented"
        )));
    }
    Ok(())
}

/// The pin loads `IAuthenticationService` from this key. This build has no
/// in-process authentication plugin, so a configured value refuses instead of
/// being silently ignored (docs/found/Q29c.md).
fn authentication_service(config: &Config) -> Result<(), GridError> {
    match config.get("GridService", "AuthenticationService") {
        Some(value) if !value.is_empty() => Err(GridError::Message(
            "GridService AuthenticationService is configured and this build loads no authentication service"
                .to_owned(),
        )),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alias shapes the wire recording does not seed, each answered the
    /// way the pinned `OSHHTPHost` (`GridInfo.cs` 187–278) answers it, as
    /// docs/found/Q29e.md's OSHHTPHost section reads them: a missing port
    /// takes 80 or 443 with the port written into the URI, one trailing `/`
    /// is dropped, the four-character text and the off-range ports are the
    /// constructor's caught exceptions, and a scheme-less text starts at 0
    /// and is a valid DNS name unless `CheckHostName` refuses it. The
    /// recording's alias steps carry the bare host, the host with a port and
    /// the space refusal; these carry the rest, so a mutation of any arm
    /// below turns a case red. The recorded alias steps and the
    /// `GateURLAlias` join (TB352) stay the wire witnesses for the shapes
    /// they carry.
    #[test]
    fn the_alias_shapes_the_recording_does_not_seed_answer_as_the_pin_does() {
        // A missing port takes 80 or 443, written into the URI, and the text
        // is lower-cased on the way (the pin's `ToLowerInvariant`, 199).
        assert_eq!(
            http_host_uri("https://gate.example.com").as_deref(),
            Some("https://gate.example.com:443")
        );
        assert_eq!(
            http_host_uri("HTTP://Gate.Example.COM").as_deref(),
            Some("http://gate.example.com:80")
        );
        // One trailing `/` is dropped from the counted length; a second
        // stays in the host, and `CheckHostName` refuses it.
        assert_eq!(
            http_host_uri("gate.example.com/").as_deref(),
            Some("http://gate.example.com:80")
        );
        assert_eq!(http_host_uri("gate.example.com//"), None);
        // The four-character text: the pin's `url[4]` (205) runs off the end
        // into the catch (273–278), and `https`'s start past its end the same.
        assert_eq!(http_host_uri("http"), None);
        assert_eq!(http_host_uri("https"), None);
        // The port is an `Int32` inside 0..=65535: above the range, negative,
        // and at the range's top edge.
        assert_eq!(http_host_uri("gate.example.com:70000"), None);
        assert_eq!(http_host_uri("gate.example.com:-1"), None);
        assert_eq!(
            http_host_uri("gate.example.com:65535").as_deref(),
            Some("http://gate.example.com:65535")
        );
        // A scheme-less text starts at 0: a hyphenated name is a valid DNS
        // name, and the empty text is refused before the walk.
        assert_eq!(
            http_host_uri("not-a-host").as_deref(),
            Some("http://not-a-host:80")
        );
        assert_eq!(http_host_uri(""), None);
    }
}
