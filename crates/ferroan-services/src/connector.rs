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
//   Source/OpenSim.Server/ServerMain.cs
//   Source/OpenSim.Server.GridServer/GridServiceConnectorLoader.cs
//   Source/OpenSim.Framework/ServiceAuth/ServiceAuth.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Configuration shared by every connector `ferroan-robust` serves: whether
//! the connector is listed, the port its route is served on, the `AuthType`,
//! and `AllowllHTTPRequestIn`.
//!
//! A section-only ini serves the connector when its section is present. An
//! ini with `[Startup] ServiceConnectors` or `[ServiceList]` serves it only
//! when that list names the connector, as Robust does, and on the port the
//! entry names. The shipped `GridServer.ini.example` names every connector it
//! serves on `${Const|PublicPort}` (8002) or `${Const|PrivatePort}` (8003)
//! and sets `[Network] port` to the private one at 158, so an ini derived from
//! the example opens two listeners; the estate, Experience, profiles,
//! appearance, baked-texture, Groups and offline IM lines are commented out
//! there, so an ini derived from it serves those from no route at all.

use ferroan_config::Config;

/// What the connector list says about one connector.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Selection {
    /// An entry names this connector, or the ini carries no list at all and
    /// the connector's section is present.
    Serve {
        /// The listener the route is served on: the port the entry names,
        /// with an empty prefix, `0` and `[Network] port` folded onto
        /// `listen_port`. `MainServer.GetHttpServer` (`MainServer.cs`
        /// 375-400) makes one `BaseHttpServer` per distinct port and hands the
        /// connector the `DefaultServer` — the one `[Network] port` opens —
        /// for port 0, so the two fold onto the same listener.
        port: u16,
        /// The section the connector reads: the one the entry's `Section@`
        /// prefix names, or the connector class's own default, which is the
        /// `section` argument.
        section: String,
    },
    /// Nothing is served. A list is present and no entry names the connector.
    ///
    /// The section's store still opens for the services that read it in this
    /// process: the pin's `LLLoginService` loads the seven services the login
    /// seam requires from their own sections and not through their connectors,
    /// so an unlisted `[UserAccountService]` still gives the login service its
    /// account store while no route is mounted for it.
    Off,
}

impl Selection {
    /// The listener this connector's route is served on, when it is served.
    pub fn port(&self) -> Option<u16> {
        match self {
            Selection::Serve { port, .. } => Some(*port),
            Selection::Off => None,
        }
    }
}

/// Whether this process serves `connector`, whose section is `section` unless
/// the entry names another, and on which port.
///
/// A list entry is `[section@][port/]module`. The port is the listener the
/// route is served on and no port is refused: an entry that names a second one
/// opens it, the way `GridServiceConnectorLoader.LoadConnectors` (101-104)
/// asks `GetHttpServer` for one. An entry that names the connector twice is
/// served once, on the first port; the pin would load the connector on both
/// servers and register its routes twice.
pub fn selected(
    config: &Config,
    section: &str,
    connector: &str,
    listen_port: u16,
) -> Result<Selection, String> {
    let startup = config.get("Startup", "ServiceConnectors");
    let has_list = config.section_names().any(|name| name == "ServiceList");
    if startup.is_none() && !has_list {
        if config.section_names().any(|name| name == section) {
            return Ok(Selection::Serve {
                port: listen_port,
                section: section.to_owned(),
            });
        }
        return Ok(Selection::Off);
    }
    let entries = startup
        .into_iter()
        .chain(config.keys("ServiceList").map(|(_, value)| value));
    let mut found: Option<(u16, String)> = None;
    for entry in entries.flat_map(|list| list.split([',', ' ', '\n', '\r', '\t'])) {
        if entry.is_empty() {
            continue;
        }
        let (prefix, module) = entry.split_once('/').unwrap_or(("", entry));
        if module != connector {
            continue;
        }
        // An entry with no `@` leaves the section to the connector's own
        // default, which is what the pin's empty `configName` does: every
        // connector keeps the `m_ConfigName` its class declares.
        let (named, port) = prefix.split_once('@').unwrap_or(("", prefix));
        let section = if named.is_empty() { section } else { named };
        let port = if port.is_empty() {
            listen_port
        } else {
            let parsed = port
                .parse::<u16>()
                .map_err(|_| format!("{connector} port is not a port number"))?;
            // Port 0 is the pin's "no port of its own", so it folds onto the
            // `[Network] port` listener instead of opening one.
            if parsed == 0 { listen_port } else { parsed }
        };
        found.get_or_insert((port, section.to_owned()));
    }
    let Some((port, section)) = found else {
        return Ok(Selection::Off);
    };
    if !config.section_names().any(|name| name == section) {
        return Err(format!("No section {section} in config file"));
    }
    Ok(Selection::Serve { port, section })
}

/// `ServiceAuth.Create`: the last non-empty `AuthType` of `[Network]` and the
/// service section. `BasicHttpAuthentication` is not implemented here, so it
/// refuses to start. `TrustedGridAuthentication` rejects nobody at the pin,
/// and any other value adds no authenticator.
pub(crate) fn require_no_auth(config: &Config, section: &str) -> Result<(), String> {
    let mut found = "None";
    for name in ["Network", section] {
        if let Some(value) = nonempty(config, name, "AuthType") {
            found = value;
        }
    }
    if found == "BasicHttpAuthentication" {
        Err(format!("AuthType {found} is not implemented"))
    } else {
        Ok(())
    }
}

/// `!AllowllHTTPRequestIn` over `[Network]` then the service section.
pub(crate) fn reject_shard_header(config: &Config, section: &str) -> Result<bool, String> {
    let mut value = false;
    for name in ["Network", section] {
        if config.get(name, "AllowllHTTPRequestIn").is_some() {
            value = config_bool(config, name, "AllowllHTTPRequestIn", value)?;
        }
    }
    Ok(!value)
}

/// `[Network] https_main` and `[Network] https_listener`: this build serves
/// HTTP only. The pin's factory builds the main server as SSL on `https_main`
/// and adds a second server on `https_port` when `https_listener` is set
/// (`GridHttpServerFactory.cs` 68-83, 88-112); neither has an SSL side here, so
/// either one refuses the start in the same words. `ferroan-robust`'s listener
/// plan asks this once for the whole process, before any store opens, and
/// every service's own open asks it again.
pub fn require_http(config: &Config) -> Result<(), String> {
    if config_bool(config, "Network", "https_main", false)? {
        Err("https_main is set and this build serves HTTP only".to_string())
    } else if config_bool(config, "Network", "https_listener", false)? {
        Err("https_listener is set and this build serves HTTP only".to_string())
    } else {
        Ok(())
    }
}

pub(crate) fn config_bool(
    config: &Config,
    section: &str,
    key: &str,
    default: bool,
) -> Result<bool, String> {
    let Some(text) = config.get(section, key) else {
        return Ok(default);
    };
    if text.is_empty() {
        return Ok(default);
    }
    match text.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Ok(true),
        "false" | "no" | "off" => Ok(false),
        _ => Err(format!("{section} {key} is not a boolean")),
    }
}

pub(crate) fn nonempty<'a>(config: &'a Config, section: &str, key: &str) -> Option<&'a str> {
    config.get(section, key).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use ferroan_config::Config;

    use super::{Selection, require_http, selected};

    const ESTATE: &str = "OpenSim.Server.Handlers.dll:EstateDataRobustConnector";

    #[test]
    fn a_section_alone_serves_without_a_list() {
        let mut config = Config::default();
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap(),
            Selection::Off
        );
        config.set("EstateService", "LocalServiceModule", "x");
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap(),
            Selection::Serve {
                port: 8003,
                section: "EstateService".to_owned(),
            }
        );
    }

    #[test]
    fn a_list_must_name_the_connector() {
        let mut config = Config::default();
        config.set("EstateService", "LocalServiceModule", "x");
        config.set(
            "ServiceList",
            "Other",
            "8003/OpenSim.Server.Handlers.dll:Other",
        );
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap(),
            Selection::Off
        );
        config.set(
            "ServiceList",
            "EstateDataService",
            &format!("8003/{ESTATE}"),
        );
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap(),
            Selection::Serve {
                port: 8003,
                section: "EstateService".to_owned(),
            }
        );
    }

    #[test]
    fn an_entry_on_its_own_port_is_served_there() {
        let mut config = Config::default();
        config.set("EstateService", "LocalServiceModule", "x");
        config.set(
            "ServiceList",
            "EstateDataService",
            &format!("8004/{ESTATE}"),
        );
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap(),
            Selection::Serve {
                port: 8004,
                section: "EstateService".to_owned(),
            }
        );
    }

    #[test]
    fn an_empty_or_zero_port_is_the_network_port() {
        let mut config = Config::default();
        config.set("EstateService", "LocalServiceModule", "x");
        for entry in [
            ESTATE.to_string(),
            format!("0/{ESTATE}"),
            format!("@0/{ESTATE}"),
        ] {
            config.set("ServiceList", "EstateDataService", &entry);
            assert_eq!(
                selected(&config, "EstateService", ESTATE, 8003).unwrap(),
                Selection::Serve {
                    port: 8003,
                    section: "EstateService".to_owned(),
                },
                "entry {entry}"
            );
        }
    }

    #[test]
    fn an_entry_names_the_section_it_reads() {
        let mut config = Config::default();
        // `[EstateService]` is present and the entry's prefix names
        // `OtherService`, which is not. The section the prefix names is the one
        // that has to be there: the pin's connector reads the `m_ConfigName`
        // the prefix overwrites, and refuses to load when its section is absent.
        config.set("EstateService", "LocalServiceModule", "x");
        config.set(
            "ServiceList",
            "EstateDataService",
            &format!("OtherService@8004/{ESTATE}"),
        );
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap_err(),
            "No section OtherService in config file"
        );
        config.set("OtherService", "LocalServiceModule", "x");
        assert_eq!(
            selected(&config, "EstateService", ESTATE, 8003).unwrap(),
            Selection::Serve {
                port: 8004,
                section: "OtherService".to_owned(),
            }
        );
    }

    #[test]
    fn a_listed_connector_needs_its_section() {
        let mut config = Config::default();
        config.set("Startup", "ServiceConnectors", ESTATE);
        assert!(selected(&config, "EstateService", ESTATE, 8003).is_err());
    }

    #[test]
    fn a_port_that_is_not_a_port_number_is_refused() {
        let mut config = Config::default();
        config.set("EstateService", "LocalServiceModule", "x");
        config.set(
            "ServiceList",
            "EstateDataService",
            &format!("eighty/{ESTATE}"),
        );
        let error = selected(&config, "EstateService", ESTATE, 8003).unwrap_err();
        assert_eq!(error, format!("{ESTATE} port is not a port number"));
    }

    #[test]
    fn require_http_refuses_both_ssl_keys_and_reads_only_network() {
        // The pin's factory builds the main server as SSL on `https_main` and
        // adds a second one on `https_port` when `https_listener` is set
        // (`GridHttpServerFactory.cs` 68-83, 88-112). This build serves HTTP
        // only, so either key refuses in the same words, both at once names the
        // one the factory reads first, and neither is read from a service
        // section.
        let mut config = Config::default();
        require_http(&config).expect("an absent key is the pin's false default");
        for (key, text) in [
            ("https_main", "true"),
            ("https_listener", "true"),
            ("https_listener", "YES"),
        ] {
            config.set("Network", key, text);
            assert_eq!(
                require_http(&config).unwrap_err(),
                format!("{key} is set and this build serves HTTP only"),
                "{key} = {text}"
            );
            config.set("Network", key, "false");
        }
        config.set("Network", "https_main", "true");
        config.set("Network", "https_listener", "true");
        assert_eq!(
            require_http(&config).unwrap_err(),
            "https_main is set and this build serves HTTP only",
            "both set names the one the factory reads first"
        );
        // An empty value is a present value the pin's `GetBoolean` throws on.
        // This shared rule reads it as the default; the services that measured
        // the throw refuse it in their own open, and the grid service's recorded
        // answer is the stricter of the two.
        config.set("Network", "https_main", "");
        config.set("Network", "https_listener", "");
        require_http(&config).expect("an empty value is the default");
        config.set("Network", "https_main", "maybe");
        assert_eq!(
            require_http(&config).unwrap_err(),
            "Network https_main is not a boolean"
        );
        let mut config = Config::default();
        config.set("GridService", "https_main", "true");
        config.set("GridService", "https_listener", "true");
        require_http(&config).expect("only [Network] carries the keys");
    }
}
