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
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Server.GridServer/GridHttpServerFactory.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Server.GridServer/GridHttpServerFactory.cs
//   Source/OpenSim.Framework.Servers/MainServer.cs
//   Source/OpenSim.Server.GridServer/GridServerRuntime.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The listener plan: the ports one configuration opens and the connector each
//! one serves. `GridHttpServerFactory` reads `[Network]`, builds the main
//! server on `port`, adds a second on `https_port` when `https_listener` is set,
//! starts every server it has, and then asks `MainServer.GetHttpServer` for the
//! one `[Network] ConsolePort` names (`GridHttpServerFactory.cs` 62-127).
//! Each connector is handed the server its own entry names
//! (`MainServer.GetHttpServer`, `MainServer.cs` 375-400), so a route lives on
//! one listener's handler table and no other's, and the shipped
//! `GridServer.ini.example` uses two: `${Const|PublicPort}` (8002) for login,
//! grid info and map get, `${Const|PrivatePort}` (8003) for the rest, with
//! `[Network] port` the private one (158).
//!
//! [`plan`] is the whole decision, made once for the configuration: the ports,
//! the section and listener of every connector, which connectors share a
//! listener, and the listener the remote console is wired to. It refuses
//! `https_main` and `https_listener` before it reads a connector, because this
//! build serves HTTP only and the pin would build an SSL server for either.
//! The binary binds and mounts from it, and `tests/service_ports.rs` replays
//! the shipped ini through it, so the evidence is the production path and not a
//! copy of it.

use ferroan_config::Config;
use ferroan_services::connector::{Selection, selected};
use ferroan_services::{
    appearance, bakes, estate, experience, groups, inventory, login, mapimage, offlineim,
};

use crate::status;

/// The module strings the pin's `[ServiceList]` names the connectors of the
/// services this build serves by section alone, with no `selected` of their own
/// in the services crate. Each is the shipped ini's own string: asset 109,
/// grid 113, authentication 115, avatar 118, presence 120, user account 121,
/// grid user 122, agent preferences 123, friends 124, mute list 147 — all on
/// `${Const|PrivatePort}` — and user alias, authorization and profiles (142,
/// commented), none of them an active entry of the shipped list.
const ACCOUNT_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:UserAccountServiceConnector";
const AGENTPREFS_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:AgentPreferencesServiceConnector";
const ALIAS_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:UserAliasServiceConnector";
const ASSET_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:AssetServiceConnector";
const AUTH_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:AuthenticationServiceConnector";
const AUTHORIZATION_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:AuthorizationServerConnector";
const AVATAR_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:AvatarServiceConnector";
const FRIENDS_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:FriendsServiceConnector";
const GRID_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:GridServiceConnector";
const GRIDUSER_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:GridUserServiceConnector";
const MUTELIST_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:MuteListServiceConnector";
const PRESENCE_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:PresenceServiceConnector";
const PROFILES_CONNECTOR: &str = "OpenSim.Server.Handlers.dll:UserProfilesConnector";

/// Every connector `ferroan-robust` can serve: the label this build calls it,
/// the ini section it reads, and the module string the pin's list names it by.
///
/// The module string of every row is a constant of its own: the two
/// simple-stream connectors are [`status`]'s, the twelve connectors the
/// services crate gates further (`[AuthType]`, `AllowllHTTPRequestIn`, the
/// section's own module) carry theirs — the hypergrid groups connector among
/// them, reading the `[Groups]` section [`groups::CONNECTOR`] reads under a
/// module name of its own, and the three map image connectors, which share
/// the one `[MapImageService]` section their single `open` reads — and the
/// thirteen the constants block above lists are this file's own, each with
/// its shipped-ini line or its absence recorded there. The shipped-list
/// replay in `tests/service_ports.rs` pins every connector the dump names,
/// so a row that drifts from the list the pin reads fails the test leg.
pub const SERVICES: &[(&str, &str, &str)] = &[
    ("AssetService", "AssetService", ASSET_CONNECTOR),
    (
        "UserAccountService",
        "UserAccountService",
        ACCOUNT_CONNECTOR,
    ),
    ("UserAliasService", "UserAliasService", ALIAS_CONNECTOR),
    (
        "AuthenticationService",
        "AuthenticationService",
        AUTH_CONNECTOR,
    ),
    (
        "AuthorizationService",
        "AuthorizationService",
        AUTHORIZATION_CONNECTOR,
    ),
    ("AvatarService", "AvatarService", AVATAR_CONNECTOR),
    (
        "AppearanceService",
        appearance::SECTION,
        appearance::CONNECTOR,
    ),
    ("BakedTextureService", bakes::SECTION, bakes::CONNECTOR),
    (
        "AgentPreferencesService",
        "AgentPreferencesService",
        AGENTPREFS_CONNECTOR,
    ),
    (
        "UserProfilesService",
        "UserProfilesService",
        PROFILES_CONNECTOR,
    ),
    ("FriendsService", "FriendsService", FRIENDS_CONNECTOR),
    ("InventoryService", inventory::SECTION, inventory::CONNECTOR),
    ("MuteListService", "MuteListService", MUTELIST_CONNECTOR),
    ("OfflineIMService", offlineim::SECTION, offlineim::CONNECTOR),
    ("EstateService", estate::SECTION, estate::CONNECTOR),
    (
        "ExperienceService",
        experience::SECTION,
        experience::CONNECTOR,
    ),
    ("GroupsService", groups::SECTION, groups::CONNECTOR),
    ("HgGroupsService", groups::SECTION, groups::HG_CONNECTOR),
    ("GridUserService", "GridUserService", GRIDUSER_CONNECTOR),
    ("GridService", "GridService", GRID_CONNECTOR),
    ("PresenceService", "PresenceService", PRESENCE_CONNECTOR),
    (
        "GridInfoService",
        status::GRIDINFO_SECTION,
        status::GRIDINFO_CONNECTOR,
    ),
    ("HeloService", status::HELO_SECTION, status::HELO_CONNECTOR),
    ("LoginService", login::SECTION, login::CONNECTOR),
    ("MapAddService", mapimage::SECTION, mapimage::ADD_CONNECTOR),
    (
        "MapRemoveService",
        mapimage::SECTION,
        mapimage::REMOVE_CONNECTOR,
    ),
    ("MapGetService", mapimage::SECTION, mapimage::GET_CONNECTOR),
];

/// The connectors the shipped examples name on `${Const|PublicPort}`: grid info
/// 114, login 119 and map get 126 of `GridServer.ini.example`, the commented
/// lines for open id 117, appearance 139 and user profiles 142 there, and the
/// hypergrid groups connector `GridServer.HG.ini.example` 162 comments on that
/// port. Open id is not a service this build serves. Every other connector the
/// shipped list names is on `${Const|PrivatePort}`
/// (109-113, 115, 118, 120-125, 147), which is the split [`Plan::mixed`] reads.
pub const PUBLIC: &[&str] = &[
    "GridInfoService",
    "LoginService",
    "AppearanceService",
    "UserProfilesService",
    "HgGroupsService",
    "MapGetService",
];

/// The listeners one configuration opens and what each one serves.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    /// `[Network] port`: the listener the factory builds first
    /// (`GridHttpServerFactory.cs` 68-86).
    pub network_port: u16,
    /// The listener the remote console is wired to: `[Network] ConsolePort`, or
    /// `[Network] port` when that key is `0` or absent
    /// (`GridHttpServerFactory.cs` 55, 124-127).
    pub console_port: u16,
    /// Every listener this process opens, `[Network] port` first, then each
    /// port a connector's entry names in [`SERVICES`] order, and the console's
    /// last.
    ///
    /// The pin opens the same ports in a different order: the factory creates
    /// and starts the default server and then the console's, and only afterwards
    /// does `LoadConnectors` walk the list and create each connector's port as
    /// it reaches it (`GridHttpServerFactory.cs` 86-127, `GridServerRuntime.cs`
    /// 120-124, whose own comment says the listeners come first "since
    /// connectors bind to those servers", `MainServer.GetHttpServer` creating a
    /// server on first sight, `MainServer.cs` 375-400). What differs is the
    /// order these listeners are bound and logged in, not which ports open or
    /// what each one serves: every port here is still the one its own entry
    /// names, and the set is the same because the pin reads the same list.
    pub ports: Vec<u16>,
    /// Every connector's selection, in [`SERVICES`] order.
    pub selections: Vec<(&'static str, Selection)>,
}

impl Plan {
    /// The listener `service`'s route is served on, or `None` when nothing
    /// serves it: a list that does not name the connector, or no list and no
    /// section for it.
    pub fn port(&self, service: &str) -> Option<u16> {
        self.selection(service).and_then(Selection::port)
    }

    /// The section `service` reads. An entry's `Section@` prefix names it, and
    /// differs from the connector's own default only in an ini that says so.
    pub fn section(&self, service: &str) -> Option<&str> {
        match self.selection(service)? {
            Selection::Serve { section, .. } => Some(section),
            Selection::Off => None,
        }
    }

    /// The connectors whose entry names `port`, in [`SERVICES`] order. This is
    /// what one listener's log line names.
    pub fn on(&self, port: u16) -> Vec<&'static str> {
        self.selections
            .iter()
            .filter(|(_, selection)| selection.port() == Some(port))
            .map(|(name, _)| *name)
            .collect()
    }

    /// Whether `port`'s listener carries both a surface [`PUBLIC`] names and one
    /// it does not. `console` says whether the remote console is mounted on this
    /// listener, which the caller knows and the plan cannot: the console is not
    /// a public surface, so `ConsolePort` wiring it to a connector's public
    /// listener puts its routes where anything that can reach the listener can
    /// read them. The shipped ini keeps the two apart by port and leaves
    /// `ConsolePort` commented, so this is false for every listener it opens; an
    /// ini that names one port for both is what the warning at the bind says.
    pub fn mixed(&self, port: u16, console: bool) -> bool {
        let served = self.on(port);
        let public = served.iter().any(|name| PUBLIC.contains(name));
        let private = console || served.iter().any(|name| !PUBLIC.contains(name));
        public && private
    }

    fn selection(&self, service: &str) -> Option<&Selection> {
        self.selections
            .iter()
            .find(|(name, _)| *name == service)
            .map(|(_, selection)| selection)
    }
}

/// `[Network] ConsolePort`, resolved to the listener the console is wired to.
///
/// `GridHttpServerFactory.cs` 55 reads it with `GetInt("ConsolePort", 0)`, so an
/// absent key and an empty one are both `0`, and 124-127 hands the console
/// `MainServer.Instance.DefaultServer` for `0` — the listener `[Network] port`
/// opens — and `GetHttpServer(consolePort)` for any other value, which creates
/// and starts a server of its own (`MainServer.cs` 375-400).
fn console_port(config: &Config, network_port: u16) -> Result<u16, String> {
    let Some(text) = config
        .get("Network", "ConsolePort")
        .map(str::trim)
        .filter(|text| !text.is_empty())
    else {
        return Ok(network_port);
    };
    text.parse::<u16>()
        .map(|port| if port == 0 { network_port } else { port })
        .map_err(|_| "[Network] ConsolePort is not a port number".to_string())
}

/// The plan one configuration produces.
///
/// Every connector goes through [`selected`], the one shared rule: an entry
/// with no port, an entry on port `0`, and `[Network] port` itself fold onto
/// the first listener, and a list that names a second port opens one. An ini
/// with no list at all keeps serving every section it has, on `[Network] port`,
/// which is the behavior this build had before Q821.
///
/// `[Network] https_main` and `https_listener` refuse here, before any connector
/// is read and before any store opens: this build serves HTTP only, and the pin
/// would build an SSL server for either (`GridHttpServerFactory.cs` 68-83).
pub fn plan(config: &Config) -> Result<Plan, String> {
    ferroan_services::connector::require_http(config)?;
    let network_port = ferroan_services::network_port(config).map_err(|error| error.to_string())?;
    let console_port = console_port(config, network_port)?;
    let mut ports = vec![network_port];
    let mut selections = Vec::with_capacity(SERVICES.len());
    for (name, section, connector) in SERVICES {
        let selection = selected(config, section, connector, network_port)?;
        if let Some(port) = selection.port()
            && !ports.contains(&port)
        {
            ports.push(port);
        }
        selections.push((*name, selection));
    }
    if !ports.contains(&console_port) {
        ports.push(console_port);
    }
    Ok(Plan {
        network_port,
        console_port,
        ports,
        selections,
    })
}

#[cfg(test)]
mod tests {
    use ferroan_config::Config;

    use super::plan;

    /// An ini with `[Network] port` and nothing else: no connector list, so
    /// every connector is off and one listener opens.
    fn bare() -> Config {
        parsed("[Network]\nport = 8003\n")
    }

    fn parsed(ini: &str) -> Config {
        let mut config = Config::parse(ini).expect("ini");
        config.expand().expect("the tokens resolve");
        config
    }

    #[test]
    fn the_console_goes_to_the_listener_console_port_names_or_to_the_network_one() {
        // `GridHttpServerFactory.cs` 55 reads the key with
        // `GetInt("ConsolePort", 0)`, so an absent key, an empty one and `0` are
        // all the pin's zero, and 124-127 hands the console the `DefaultServer`
        // for it — the listener `[Network] port` opens — and
        // `GetHttpServer(consolePort)` for any other value, which is a listener
        // of its own that no connector names (`MainServer.cs` 375-400).
        for value in [None, Some(""), Some("0")] {
            let mut config = bare();
            if let Some(text) = value {
                config.set("Network", "ConsolePort", text);
            }
            let plan = plan(&config).expect("the ini starts");
            assert_eq!(plan.console_port, 8003, "ConsolePort = {value:?}");
            assert_eq!(plan.ports, vec![8003], "ConsolePort = {value:?}");
        }
        // A console port a connector already opens is that listener and not a
        // second one.
        let mut config = bare();
        config.set("Network", "ConsolePort", "8003");
        assert_eq!(plan(&config).expect("the ini starts").ports, vec![8003]);
        // A console port of its own opens a listener the connectors do not name.
        let mut config = bare();
        config.set("Network", "ConsolePort", "9100");
        let plan = plan(&config).expect("the ini starts");
        assert_eq!(plan.console_port, 9100);
        assert_eq!(plan.ports, vec![8003, 9100]);
    }

    #[test]
    fn a_console_port_that_is_not_a_port_number_is_refused() {
        // A value the reader cannot take as a port is refused rather than folded
        // onto the zero the pin's `GetInt` default would give, the way
        // `network_port` refuses `[Network] port`: a console wired somewhere the
        // configuration did not ask for is not a surprise this process takes
        // quietly.
        for value in ["eighty", "99999", "-1", "8003.5"] {
            let mut config = bare();
            config.set("Network", "ConsolePort", value);
            assert_eq!(
                plan(&config).unwrap_err(),
                "[Network] ConsolePort is not a port number",
                "ConsolePort = {value:?}"
            );
        }
    }

    #[test]
    fn the_ports_come_in_the_tables_order_and_not_the_list_s() {
        // `[Network] port` first, then each port a connector's entry names in
        // [`SERVICES`] order, then the console's. The list below names grid info
        // before estate, the reverse of the table's, and puts the two on ports of
        // their own, so an order that came from the list would answer
        // `[8003, 8002, 8004, 9100]` and this answers `[8003, 8004, 8002, 9100]`.
        // The pin reaches the same ports in a third order: the factory builds the
        // main server, adds the SSL one, starts every server it has and asks
        // `GetHttpServer` for the console's (`GridHttpServerFactory.cs` 62-127),
        // and only then does `LoadConnectors` walk the list
        // (`GridServerRuntime.cs` 120-124). The connector module strings are the
        // shipped list's own, written out here and not read from the table.
        let config = parsed(
            "[Const]\nPublicPort = 8002\nPrivatePort = 8003\n\
             [Network]\nport = ${Const|PrivatePort}\nConsolePort = 9100\n\
             [EstateService]\nLocalServiceModule = x\n\
             [GridInfoService]\nHandlers = x\n\
             [ServiceList]\n\
             GridInfoConnector = ${Const|PublicPort}/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n\
             EstateConnector = 8004/OpenSim.Server.Handlers.dll:EstateDataRobustConnector\n",
        );
        let plan = plan(&config).expect("the ini starts");
        assert_eq!(plan.ports, vec![8003, 8004, 8002, 9100]);
        assert_eq!(plan.console_port, 9100);
        // One line per listener names the connectors whose entry names it.
        assert_eq!(plan.on(8004), vec!["EstateService"]);
        assert_eq!(plan.on(8002), vec!["GridInfoService"]);
        assert_eq!(plan.on(8003), Vec::<&str>::new());
        assert_eq!(plan.section("EstateService"), Some("EstateService"));
    }

    #[test]
    fn an_ini_with_no_list_serves_every_section_on_the_network_port() {
        // Every section the ini has is served, all on `[Network] port`, and one
        // listener opens: the behavior an ini with no list had before Q821, which
        // is what every configuration the harness hands the process carries.
        let config = parsed(
            "[Network]\nport = 8003\n\
             [GridInfoService]\nHandlers = x\n\
             [LoginService]\nLocalServiceModule = x\n\
             [EstateService]\nLocalServiceModule = x\n",
        );
        let plan = plan(&config).expect("the ini starts");
        assert_eq!(plan.ports, vec![8003]);
        assert_eq!(plan.port("GridInfoService"), Some(8003));
        assert_eq!(plan.port("LoginService"), Some(8003));
        assert_eq!(plan.port("EstateService"), Some(8003));
        // A connector whose section the ini does not have serves nothing, and no
        // listener opens for it.
        assert_eq!(plan.port("AssetService"), None);
        assert_eq!(plan.ports, vec![8003]);
    }

    #[test]
    fn a_section_without_an_entry_mounts_no_route() {
        // The list is the rule when there is one. `[EstateService]` alone does
        // not publish the route; the section still opens for what this process
        // reads from it directly, which is what `connector::Selection::Off`
        // records and each service's own open answers, but no listener carries a
        // route for it.
        let config = parsed(
            "[Network]\nport = 8003\n\
             [EstateService]\nLocalServiceModule = x\n\
             [GridInfoService]\nHandlers = x\n\
             [ServiceList]\n\
             GridInfoConnector = 8002/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n",
        );
        let plan = plan(&config).expect("the ini starts");
        assert_eq!(plan.port("EstateService"), None);
        assert_eq!(plan.section("EstateService"), None);
        assert_eq!(plan.port("GridInfoService"), Some(8002));
        assert_eq!(plan.ports, vec![8003, 8002]);
    }

    #[test]
    fn a_listener_that_carries_public_and_private_surfaces_is_mixed() {
        // The split the shipped ini keeps: grid info and login on
        // `${Const|PublicPort}`, every other connector on `${Const|PrivatePort}`,
        // which is also `[Network] port`.
        let split = parsed(
            "[Network]\nport = 8003\n\
             [GridInfoService]\nHandlers = x\n\
             [EstateService]\nLocalServiceModule = x\n\
             [ServiceList]\n\
             GridInfoConnector = 8002/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n\
             EstateConnector = 8003/OpenSim.Server.Handlers.dll:EstateDataRobustConnector\n",
        );
        let split_plan = plan(&split).expect("the ini starts");
        assert!(!split_plan.mixed(8002, false), "public connectors only");
        assert!(!split_plan.mixed(8003, false), "private connectors only");
        // A connector's entry that names one port for both, and `ConsolePort`
        // that wires the console to a public connector's listener, are the two
        // ways a private surface meets a public one.
        let merged = parsed(
            "[Network]\nport = 8003\n\
             [GridInfoService]\nHandlers = x\n\
             [EstateService]\nLocalServiceModule = x\n\
             [ServiceList]\n\
             GridInfoConnector = 8003/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n\
             EstateConnector = 8003/OpenSim.Server.Handlers.dll:EstateDataRobustConnector\n",
        );
        let merged_plan = plan(&merged).expect("the ini starts");
        assert!(merged_plan.mixed(8003, false), "one entry port for both");
        let console = parsed(
            "[Network]\nport = 8003\nConsolePort = 8002\n\
             [GridInfoService]\nHandlers = x\n\
             [ServiceList]\n\
             GridInfoConnector = 8002/OpenSim.Server.Handlers.dll:GridInfoServerInConnector\n",
        );
        let console_plan = plan(&console).expect("the ini starts");
        assert_eq!(console_plan.console_port, 8002);
        assert!(
            !console_plan.mixed(8002, false),
            "the console is not mounted"
        );
        assert!(
            console_plan.mixed(8002, true),
            "the console is on the public port"
        );
        // The console on the private listener is where the shipped file leaves
        // it, and that is not mixed: nothing public is on that listener.
        assert!(
            !console_plan.mixed(8003, true),
            "the console is on the private port"
        );
    }

    #[test]
    fn a_second_connector_over_one_section_gets_the_listener_its_own_entry_names() {
        // The hypergrid groups connector (Q37f1) reads the `[Groups]` section
        // `GroupsServiceRobustConnector` reads under a module name of its own,
        // so it is a row of [`SERVICES`] like any other and the plan decides its
        // listener with the same rule. `GridServer.HG.ini.example` 162 and 140
        // name the two on different ports, which is the case the single-listener
        // build refused at the start; here one entry names a port of its own and
        // the other does not.
        let config = parsed(
            "[Network]\nport = 8003\n\
             [Groups]\nLocalServiceModule = x\n\
             [ServiceList]\n\
             GroupsConnector = 8003/OpenSim.Addons.Groups.dll:GroupsServiceRobustConnector\n\
             HGGroupsConnector = 8004/OpenSim.Addons.Groups.dll:HGGroupsServiceRobustConnector\n",
        );
        let ports_plan = plan(&config).expect("the ini starts");
        assert_eq!(ports_plan.ports, vec![8003, 8004]);
        assert_eq!(ports_plan.port("GroupsService"), Some(8003));
        assert_eq!(ports_plan.port("HgGroupsService"), Some(8004));
        assert_eq!(ports_plan.on(8003), vec!["GroupsService"]);
        assert_eq!(ports_plan.on(8004), vec!["HgGroupsService"]);
        // Neither entry names a `Section@` prefix, so both read the section the
        // two connector classes declare.
        assert_eq!(ports_plan.section("GroupsService"), Some("Groups"));
        assert_eq!(ports_plan.section("HgGroupsService"), Some("Groups"));
        // Only the Groups V2 line is on the private listener, and it is not a
        // public surface, so that listener is not mixed.
        assert!(!ports_plan.mixed(8003, false), "the private listener alone");

        // The same connector on a listener that also carries a private one is
        // the split the warning at the bind reads: it is a public surface, so
        // [`PUBLIC`] names it and the listener carries both.
        let shared = parsed(
            "[Network]\nport = 8003\n\
             [Groups]\nLocalServiceModule = x\n\
             [EstateService]\nLocalServiceModule = x\n\
             [ServiceList]\n\
             EstateConnector = 8003/OpenSim.Server.Handlers.dll:EstateDataRobustConnector\n\
             HGGroupsConnector = 8003/OpenSim.Addons.Groups.dll:HGGroupsServiceRobustConnector\n",
        );
        let shared_plan = plan(&shared).expect("the ini starts");
        assert_eq!(
            shared_plan.on(8003),
            vec!["EstateService", "HgGroupsService"]
        );
        assert!(shared_plan.mixed(8003, false), "public beside private");
    }

    #[test]
    fn https_listener_refuses_the_start_as_https_main_does() {
        // The refusal comes before any connector is read and before any store
        // opens: the pin's factory builds an SSL server for either key
        // (`GridHttpServerFactory.cs` 68-83, 88-112) and this build has no SSL
        // side, so neither may be dropped on the way to a plain listener.
        for key in ["https_main", "https_listener"] {
            let mut config = bare();
            config.set("Network", key, "true");
            assert_eq!(
                plan(&config).unwrap_err(),
                format!("{key} is set and this build serves HTTP only"),
                "{key} = true"
            );
            // An explicit false and an empty value are not the pin's true, and a
            // value that is not a boolean refuses as every boolean key here does.
            config.set("Network", key, "false");
            assert!(plan(&config).is_ok(), "{key} = false");
            config.set("Network", key, "");
            assert!(plan(&config).is_ok(), "{key} = empty");
            config.set("Network", key, "maybe");
            assert_eq!(
                plan(&config).unwrap_err(),
                format!("Network {key} is not a boolean"),
                "{key} = maybe"
            );
        }
    }
}
