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
//   Source/OpenSim.Framework/RegionInfo.cs (ReadNiniConfig)
//   Source/OpenSim.Framework/NetworkServersInfo.cs
//   Source/OpenSim.ApplicationPlugins.LoadRegions/RegionLoaderFileSystem.cs
//   Source/OpenSim.Server.RegionServer/OpenSimBase.cs (CreateRegion)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (map configuration)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (CompleteMovement)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPServer.cs (constructor)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLUDPClient.cs (constructor)
//   Source/OpenSim.Framework/Util.cs (GetConfigVarFromSections)
//   Source/OpenSim.Framework/ServiceAuth/ServiceAuth.cs (Create)
//   Source/OpenSim.Framework/GridInfo.cs (OSHHTPHost host/port URI validation)
//   KanikaBreed/OpenSim-Tranquillity @ 40432e0f83d3802434f898a4e28687bd977d5cf5
// Stored scale limits follow Scene.cs and RegionInfo.cs at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// Permission settings follow Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
// and the startup checks in Source/OpenSim.Server.RegionServer/OpenSimBase.cs and
// Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
// at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.
// URL settings follow Source/OpenSim.Region.CoreModules/Scripting/LSLHttp/UrlModule.cs
// (`Initialise`: the `[Network]` gate, its three refusals and the total's `GetInt`)
// and Source/OpenSim.ApplicationPlugins.RegionModulesController/RegionModulesControllerPlugin.cs
// (the loader's order against `AddRegion`) at 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

// Child view settings follow Source/OpenSim.Region.Framework/Scenes/Scene.cs
// and ScenePresence.cs at c401bceecd1684832ae8ba86a31b5ee01a4ded7b.

//! The single region used by P2.0d. INI syntax, includes and substitutions
//! belong to ferroan-config. Interactive creation, XML regions, variable
//! region sizes and TLS listeners remain unsupported and are refused.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ferroan_client::{
    CLIENT_MAX_BPS, CLIENT_MAX_BPS_RANGE, CapGrantSet, CircuitThrottle, CircuitTiming,
    HandshakeConfig, SCENE_MAX_BPS,
};
use ferroan_config::{Config, RegionLoad};
use ferroan_diag::{self, Kind, TIMER_MILLISECONDS, TIMER_SECONDS};
use ferroan_http::control_plane::{ControlPlaneAccess, ControlPlaneError};
use uuid::Uuid;

use crate::email::EmailConfig;
use crate::lsl_http::UrlConfig;
use crate::smtp::{Secret, SmtpSettings, Tls};

#[derive(Debug, thiserror::Error)]
pub enum RegionConfigError {
    #[error(transparent)]
    Ini(#[from] ferroan_config::ConfigError),
    #[error("[{section}] {key}: {reason}")]
    Value {
        section: String,
        key: &'static str,
        reason: &'static str,
    },
    #[error("required permission module {0:?} was not found")]
    MissingPermissionModule(String),
    #[error("regionload_regionsdir must define exactly one region across all INI files")]
    RegionCount,
    #[error("XML region files are not supported; use INI region configuration")]
    XmlRegions,
    #[error(transparent)]
    ControlPlane(#[from] ControlPlaneError),
    #[error(transparent)]
    Groups(#[from] ferroan_services::groups::GroupsOpenError),
}

/// Scene.RegionViewDistance settings for child discovery (Pin8 Scene.cs
/// 975-995 and ScenePresence.cs 725-730). The circuit retains its draw distance.
#[derive(Clone, Copy)]
pub struct RegionViewDistances {
    minimum: f32,
    pub(crate) maximum: f32,
}

impl RegionViewDistances {
    pub(crate) fn read(server: &Config) -> Result<Self, RegionConfigError> {
        let read = |key, default| match server.get("Startup", key) {
            None => Ok(default),
            Some(text) => text
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| value("Startup", key, "expected a finite distance")),
        };
        let maximum = read("MaxRegionsViewDistance", 255.)?.min(read("MaxDrawDistance", 512.)?);
        let minimum = read("MinRegionsViewDistance", 96.)?.max(96.).min(maximum);
        Ok(Self { minimum, maximum })
    }

    pub fn for_draw_distance(&self, draw_distance: f32) -> f32 {
        (draw_distance + 64.).clamp(self.minimum, self.maximum)
    }

    /// `MinRegionViewDistance` and `MaxRegionViewDistance` after the ini clamp.
    pub fn limits(&self) -> (f32, f32) {
        (self.minimum, self.maximum)
    }
}

/// The two `[Messaging]` sections' gates at Pin10 `7dbaf74dd6`, read on their
/// own keys and folded into the one state the handler runs on.
///
/// `MessageTransferModule.Initialise` (70-88) decides whether the region holds
/// a transfer module at all: the section absent leaves it enabled and the key
/// at its field initial, and the section present must name
/// `MessageTransferModule` — or be absent, whose `GetString` default is that
/// same name — and only then is `MessageKey` read. `InstantMessageModule`'s
/// own `Initialise` (54-64) reads a **different key of the same section** and
/// decides whether the text subscriber is subscribed: its `m_enabled` starts
/// false (46), so the section absent is the case that reaches 63 without a key
/// and a section naming another handler returns at 60 before it.
///
/// The two are independent in both directions. `RegionLoaded` (81-96) is what
/// folds them: it asks the scene for an `IMessageTransferModule`, which only an
/// enabled transfer module registered (`AddRegion` 90-101), logs "No message
/// transfer module, IM will not work!" when there is none, and then unsubscribes
/// itself and clears its scenes. So a text subscriber runs only while both
/// gates pass, and [`Messaging::text_subscriber`] carries that folded state.
/// `lure_module_enabled` reads the same section under the transfer module's two
/// keys and answers a different question from them, so the three are not shared.
///
/// Q907 adds two more readers of the same section and the same fold.
/// `InventoryTransferModule.Initialise` (52-66) reads `InventoryTransferModule`
/// and its flag starts **true** (48), so the section absent is the case that
/// leaves it on; `LureModule.Initialise` (48-58) reads `LureModule` and its flag
/// starts **false** (46), so the section absent is the case that leaves it off.
/// Both then go through their own `RegionLoaded` — 81-96 and 74-95 — which asks
/// the scene for an `IMessageTransferModule` exactly as the text module's does
/// and unsubscribes when the answer is null (93 and 92), so both are folded with
/// [`Self::enabled`] here and not left to the handler.
fn messaging_settings(config: &Config) -> Messaging {
    let section = config.section_names().any(|name| name == "Messaging");
    if !section {
        return Messaging {
            enabled: true,
            message_key: String::new(),
            text_subscriber: true,
            inventory_subscriber: true,
            lure_subscriber: false,
        };
    }
    let enabled = matches!(
        config.get("Messaging", "MessageTransferModule"),
        None | Some("MessageTransferModule")
    );
    let message_key = if enabled {
        config
            .get("Messaging", "MessageKey")
            .unwrap_or_default()
            .to_owned()
    } else {
        String::new()
    };
    // `InstantMessageModule.Initialise` 55-61: the section is present here, so
    // the key is read and must name `InstantMessageModule` or be absent, whose
    // `GetString` default is that same name.
    let subscribed = matches!(
        config.get("Messaging", "InstantMessageModule"),
        None | Some("InstantMessageModule")
    );
    Messaging {
        // `RegionLoaded` 81-96 unsubscribes the text subscriber when no transfer
        // module is registered, so the folded state is the conjunction.
        text_subscriber: enabled && subscribed,
        // `InventoryTransferModule.RegionLoaded` 81-96 asks the same question and
        // unsubscribes 78's `OnGridInstantMessage` at 93 the same way, so the
        // fold is the same conjunction over a different key. `lure_module_enabled`
        // already answers the pin's own question for `LureModule`, including its
        // two transfer-module names, and is folded with `enabled` as well so that
        // no subscriber is ever on while the handler that would raise to it is
        // not registered.
        inventory_subscriber: enabled && inventory_module_enabled(config),
        lure_subscriber: enabled && lure_module_enabled(config),
        enabled,
        message_key,
    }
}

/// `InventoryTransferModule.Initialise` (52-66 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a). Unlike the two modules above,
/// `m_Enabled` starts **true** (48), so `AddRegion` 68-79 subscribes without
/// any section at all and the question only arises once one is present: 58-60's
/// `GetString` default is the module's own name, so an absent key passes and a
/// key naming anything else turns the flag off at 62.
fn inventory_module_enabled(config: &Config) -> bool {
    matches!(
        config.get("Messaging", "InventoryTransferModule"),
        None | Some(INVENTORY_TRANSFER_MODULE)
    )
}

/// The `[Messaging]` key value that selects the hypergrid transfer module.
/// `HGMessageTransferModule.Name` at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`
/// returns this literal, `MessageTransferModule.Initialise` 74-80 stops the plain
/// module when it differs, and Q869's `undeliverable` reads it: under it a
/// recipient of the local grid is sent for and raises the undeliverable event on
/// a failed send, while a foreign one stores nothing.
const HYPERGRID_TRANSFER_MODULE: &str = "HGMessageTransferModule";

/// Whether `[Messaging] MessageTransferModule` names
/// [`HYPERGRID_TRANSFER_MODULE`]. [`Messaging::enabled`] answers a different
/// question -- false for any value that is not the plain module's name -- so a
/// section naming, say, `MyOwnModule` disables both and this is false while that
/// one is false. The two are read from the same key and answer independently.
fn hypergrid_transfer(config: &Config) -> bool {
    config.get("Messaging", "MessageTransferModule") == Some(HYPERGRID_TRANSFER_MODULE)
}

/// The `[Messaging]` keys Q868 reads and Q907 adds two to, from modules that
/// read them independently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Messaging {
    /// `MessageTransferModule.Initialise` 74-80: the section absent, or
    /// `MessageTransferModule` absent or naming `MessageTransferModule`. The
    /// section present and naming anything else returns without setting
    /// `m_enabled`, and then `AddRegion` (90-101) registers no module interface
    /// and `PostInitialise` (103-109) registers no `grid_instant_message`
    /// handler.
    pub enabled: bool,
    /// `Initialise` 82: `cnf.GetString("MessageKey", string.Empty)`, read only
    /// inside the branch that leaves the module enabled, and empty whenever the
    /// section is absent. The inbound handler compares a request's
    /// `message_key` member against it (`MessageTransferModule.cs` 253-264).
    pub message_key: String,
    /// `InstantMessageModule.Initialise` 54-64's own gate, folded with
    /// [`Self::enabled`] by that module's `RegionLoaded` 81-96, which drops the
    /// subscription when no `IMessageTransferModule` is registered. True means
    /// the text subscriber is subscribed and an incoming message reaches a
    /// viewer; false means the transfer handler stays registered and answers the
    /// caller while no packet goes out, because the subscriber that would send
    /// one is not subscribed.
    pub text_subscriber: bool,
    /// `InventoryTransferModule.Initialise` 52-66's own gate, folded with
    /// [`Self::enabled`] by that module's `RegionLoaded` 81-96, which logs
    /// "[INVENTORY TRANSFER]: No Message transfer module found, transfers will
    /// be local only" at 88 and drops the subscription 78 made at 93. True means
    /// the inventory arm is subscribed and an answer arriving from another region
    /// reaches the recipient's viewer, and so does each of the two offers, whose
    /// read of the recipient's own copy [`crate::offer_drive`]'s worker owes
    /// after the raise. Its flag starts true (48), so this is off only when a
    /// section names another handler, or when the transfer module is off.
    pub inventory_subscriber: bool,
    /// `LureModule.Initialise` 48-58's own gate, folded with [`Self::enabled`]
    /// and with `lure_module_enabled`'s two transfer-module names by that
    /// module's `RegionLoaded` 74-95, which unsubscribes at 92. Its flag starts
    /// false (46), so this is on only when a `[Messaging]` section is present and
    /// names `LureModule`: a region with no section at all moves no lure, the
    /// shipped shape.
    pub lure_subscriber: bool,
}

/// Resolved public settings. Deliberately no Debug: region_secret is private.
#[derive(Clone)]
pub struct RegionConfig {
    pub id: Uuid,
    pub name: String,
    pub scope_id: Uuid,
    pub region_view: RegionViewDistances,
    /// Map tiles, as written in Regions.ini. Registration uses metres.
    pub location: [u32; 2],
    pub size: [u32; 2],
    pub udp_bind: SocketAddr,
    pub http_bind: SocketAddr,
    pub external_host: String,
    pub server_uri: String,
    pub grid_server_uri: String,
    pub presence_server_uri: String,
    pub grid_user_server_uri: String,
    /// The region's groups connector, as the shipped includes select it: the
    /// field starts from [`GroupsClient::from_config`](crate::groups::GroupsClient::from_config),
    /// which answers the gates and leaves a local source pending, and
    /// [`resolve_groups`](Self::resolve_groups) opens the local connector's
    /// service during startup, before the terrain loads. A local open that
    /// fails stops startup, as the pin's module loader does not catch the
    /// store base's throws; a remote or absent source is already final.
    pub groups: crate::groups::GroupsClient,
    /// The Hypergrid groups connector's arrival wiring (P5.23j, Q756): the
    /// connector's load gate, the offline-IM and transfer module handles, and
    /// the firing the circuit raises per `CompleteAgentMovement` packet whose
    /// circuit code matches. `serve_agent` arms the listener only while
    /// [`HgArrival::active`](crate::hg_arrival::HgArrival::active).
    pub hg_arrival: crate::hg_arrival::HgArrival,
    /// The region's group chat session module (P5.23c, Q753): the
    /// `[Groups] MessagingModule` gate `GroupsMessagingModule.Initialise`
    /// (83-127) reads, and the debug flag beside it. The shipped region leaves
    /// `MessagingModule` unset, so the gate is closed and
    /// [`GroupChat::active`](crate::group_chat::GroupChat::active) answers
    /// false; `dispatch_circuits` builds the module from it and the groups
    /// connector.
    pub group_chat: crate::group_chat::Gate,
    /// Remote user aliases. Disabled unless `[Modules] UserAliasServices` is
    /// `RemoteUserAliasServicesConnector` and `[UserAliasService]` is present.
    pub alias: crate::alias::AliasClient,
    /// The region's profile service connector (P5.107, Q860): `UserProfileModule`'s
    /// `m_profilesCache` and its `rpc` field, read from `[UserProfiles]`
    /// `ProfileServiceURL` by
    /// [`ProfilesClient::from_config`](crate::profiles::ProfilesClient::from_config),
    /// which leaves the connector off when the section is absent or the URI is
    /// empty — the pin's two `Enabled = false` returns at `UserProfileModule.cs`
    /// 281 and 291 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The four
    /// generic-message methods the module registers in `OnNewClient` (433, 439,
    /// 440 and 445) are answered only while
    /// [`registered`](crate::profiles::ProfilesClient::registered) is true, which
    /// is the module loader reaching `OnNewClient` at all. `AllowUserProfileWebURLs`
    /// (305) gates the web images the module fetches for a classifieds or a pick
    /// snapshot and nothing on this path fetches one, so it is not read here.
    pub profiles: crate::profiles::ProfilesClient,
    /// The region's friends connector (Q914): `FriendsModule`'s
    /// `m_FriendsService`, read from the three keys `[Modules] FriendsModule`,
    /// `[Friends] Connector` and `[FriendsService] FriendsServerURI` by
    /// [`FriendsClient::from_config`](crate::friends::FriendsClient::from_config).
    /// The module is off, with no error, when no `[Modules]` section is present or
    /// its key names another class (`FriendsModule.cs` 152-166). A connector that
    /// *was* selected and cannot initialize — no `[Friends] Connector`, one whose
    /// assembly-and-class pair `ServerUtils.LoadPlugin` (186-224) cannot resolve
    /// to something Ferroan loads, no `[FriendsService]` section, or an empty URI
    /// in it — is a
    /// configuration error and stops the region, which is the pin's `Connector
    /// load error` at 187-190 reached after `FriendsServicesConnector.Initialise`
    /// throws (65-69 and 74-78) or `LoadPlugin` returns null. A Ferroan region
    /// with the module off starts and answers the pin's null service on every
    /// door, which
    /// [`registered`](crate::friends::FriendsClient::registered) is; the one shape
    /// the pin starts and this build cannot is a standalone ini's local
    /// `OpenSim.Services.FriendsService.dll` (`Standalone.ini` 94-95), and
    /// `docs/found/Q914.md` records it.
    pub friends: crate::friends::FriendsClient,
    /// `Scene.m_generateMaptiles` (P5.59, Q675): `[Map]` then `[Startup]`
    /// `GenerateMaptiles`, `Scene.cs` 1085–1089, default true, and the
    /// condition `RegisterRegionWithGrid` (2401–2426) puts in front of the tile
    /// it draws and uploads before it registers with the grid (2409).
    /// [`Self::from_configs`] refuses every value but `false` until P5.58
    /// (Q674) lands, so no configuration this build starts raises that upload.
    /// The pin's condition is resolved here and read at the gate rather than
    /// assumed there, so lifting the refusal restores the registration upload
    /// with no second change.
    pub generate_maptiles: bool,
    /// The region's map image service module (P5.59, Q675): `[Modules]
    /// MapImageService` naming `MapImageServiceModule`, the `[MapImageService]`
    /// section, its `RefreshTime` and `LocalServiceModule`, its
    /// `MapImageServerURI`, and the `AuthType` credentials `BaseServiceConnector`
    /// reads over `["Network", section]`. The field starts
    /// [`MapImageService::off`](crate::map_upload::MapImageService::off).
    /// `LocalServiceModule` is the pin's empty-string gate and nothing more
    /// (91–95): empty or blank is off with the pin's warning, and any other
    /// name is taken as [`MapUploadClient`](crate::map_upload::MapUploadClient),
    /// the one map image connector Ferroan ships, so the pin's `LoadPlugin`
    /// null answer (99–103) is not reproduced —
    /// [D-Q675-the-map-service-plugin-name-is-the-empty-string-gate](../../../docs/decisions/D-Q675-the-map-service-plugin-name-is-the-empty-string-gate.md).
    /// An absent `MapImageServerURI` leaves the module off here and the region
    /// going. At the pin that is the outcome only for the name `Grid.ini`
    /// carries: the connector's constructor throws, `ServerUtils.LoadPlugin`
    /// catches it and answers null (255–271), the module takes its second gate
    /// (99–103) and returns with `m_enabled` false. `Standalone.ini` 128–129
    /// names the in-process `MapImageService`, whose constructor reads
    /// `TilesStoragePath` and no URI, so on the shape the merge queue ran the
    /// pin is enabled and registers `IMapImageUploadModule` on the scene
    /// (144) while moving no tile by itself; the decision named above records
    /// both directions of that gap. A URI that is present and unusable is no
    /// gate at the pin — the constructor trims it (79) and the post fails
    /// later — and Ferroan's own bound refuses it. `serve` spawns
    /// its one worker from it before the stages start, `stage_register` raises
    /// the registration request under [`Self::generate_maptiles`] and
    /// `stage_shutdown` aborts the worker.
    pub map_image: crate::map_upload::MapImageService,
    /// The region's experience connector, as the shipped includes select it:
    /// `Grid.ini` 29 and `GridHypergrid.ini` 35 load the remote connector a
    /// grid region uses, `Standalone.ini` 26 and 134–135 the local connector
    /// and its in-process MySQL service a standalone region uses. The field
    /// starts [`ExperienceClient::off`](crate::experience::ExperienceClient::off);
    /// [`resolve_experience`](Self::resolve_experience) opens it during
    /// startup, before the terrain loads, and the opened client is held here
    /// for the caps module Q643 ports: a selected remote connector that
    /// cannot name its service stops startup, as the pin's constructor
    /// throws, and a local load that fails logs and leaves the connector off,
    /// as the pin's `Initialise` returns.
    pub experience: crate::experience::ExperienceClient,
    pub control_plane: ControlPlaneAccess,
    pub estate_owner: Uuid,
    /// `IgnoreEstateMinorAccessControl` under `[EstateManagement]`, as
    /// `EstateManagementModule.Initialise` reads it (EstateManagementModule.cs
    /// 94): true when the section is present and the key is absent, false
    /// without the section (the field initializer, 60). `RegionLoaded`
    /// (122-123) sets `EstateSettings.DoDenyMinors` to its negation, and
    /// `DenyMinors` is `DoDenyMinors && m_DenyMinors` (EstateSettings.cs
    /// 236-239), so the estate row's stored bit is enforced only when this is
    /// false. The shipped `RegionServerDefaults.ini` 636-645 carries the
    /// section with the key commented out, so a stock region does not enforce.
    pub estate_ignore_minors: bool,
    /// `IgnoreEstatePaymentAccessControl`, the same shape for
    /// `DenyAnonymous` (EstateSettings.cs 156-159, 308).
    pub estate_ignore_anonymous: bool,
    /// `AllowRegionRestartFromClient` under `[EstateManagement]`, as
    /// `EstateManagementModule.Initialise` reads it (EstateManagementModule.cs
    /// 59, 84-96): the field starts true, and with the section present the key
    /// reads through `GetBoolean("AllowRegionRestartFromClient", true)`, so an
    /// absent key is true and only `false` turns the viewer's `restart` off;
    /// without the section the field keeps its initializer, true.
    /// `HandleEstateRestartSimRequest` (758-762) sends
    /// `Region restart has been disabled on this simulator.` and returns when it
    /// is false. A value other than true or false stops startup, as the other
    /// `[EstateManagement]` booleans here are.
    pub allow_region_restart_from_client: bool,
    /// `DefaultDwellModule.Initialise` (`DwellModule.cs` 52-63): the `[Dwell]`
    /// section's `DwellModule` key. Without the section the module keeps its
    /// `m_Enabled` field initializer false (40) and answers no
    /// `ParcelDwellRequest`; with it, the key reads through `GetString` with
    /// the default `DefaultDwellModule`, so an absent or equal key enables
    /// the module and any other value disables it. The shipped
    /// `RegionServerDefaults.ini` 2969-2971 carries the section with
    /// `DwellModule = DefaultDwellModule`, so a stock region answers.
    pub dwell_module: bool,
    /// `LureModule.Initialise` (`LureModule.cs` 48-58) and its `RegionLoaded`
    /// leg (74-96): the `[Messaging]` section's `LureModule` key, and whether
    /// a message transfer module is there to carry the lure's grid IM. Without
    /// the section the module keeps its `m_Enabled` field initializer false
    /// (46) and subscribes no client. With it the key reads through
    /// `GetString("LureModule", "LureModule")`, so an absent or equal key
    /// selects the local module and `HGLureModule` — what `GridHypergrid.ini`
    /// 82 ships — or any other value does not. The selection alone is not
    /// enough: `RegionLoaded` clears `m_Enabled` and unsubscribes (89-93) when
    /// `RequestModuleInterface<IMessageTransferModule>()` (82) answers null,
    /// which is what happens once `MessageTransferModule` names a module
    /// other than the two that register the interface
    /// (`MessageTransferModule.cs` 74-77, `HGMessageTransferModule.cs`
    /// 65-77). The shipped `RegionServerDefaults.ini` 1052-1063 carries the
    /// section and neither key, so a stock region answers. The hypergrid
    /// handler is Q37e's.
    pub lure_module: bool,
    /// `[Messaging]` as `MessageTransferModule.Initialise`
    /// (`MessageTransferModule.cs` 70-88 at Pin10 `7dbaf74dd6`) reads it, and
    /// the gate Q868 installs the region's `grid_instant_message` handler
    /// under: `PostInitialise` (103-109) registers the method only while the
    /// module is enabled.
    pub messaging: Messaging,
    /// `[Messaging] InstantMessageModule` (Q943): whether the region serves a
    /// viewer's private messages, typing indicators and object mail.
    /// `InstantMessageModule.Initialise` (`InstantMessageModule.cs` 54-64) reads
    /// `config.Configs["Messaging"].GetString("InstantMessageModule",
    /// "InstantMessageModule")` and returns without setting `m_enabled` when the
    /// value is not the module's own name, so `RegionLoaded` (76-79) returns
    /// before the subscription at 95 and `OnClientConnect` (110-112) never
    /// registers `OnInstantMessage`. The whole check sits inside
    /// `if (config.Configs["Messaging"] != null)` (56), so an operator with no
    /// `[Messaging]` section at all leaves the module **on** — the opposite of
    /// [`Self::lure_module`], whose section check is the module's own and not a
    /// guard around it. The shipped `RegionServerDefaults.ini` carries the
    /// section with the key set to the module's name, so a stock region answers.
    ///
    ///
    /// Q868 reads this same key a second time, folded with the transfer
    /// module's gate into [`Messaging::text_subscriber`], which decides whether
    /// an instant message arriving **from another region** reaches a viewer.
    /// This one stays unfolded because it decides a different thing: whether
    /// the region builds the module a viewer's own packets are dispatched to at
    /// all, which is what `OnClientConnect` (110-112) registers the handler
    /// through. Neither fold is the other's question, so neither field carries
    /// the other's answer.
    pub instant_message_module: bool,
    /// `[Messaging] MessageTransferModule` names `HGMessageTransferModule`,
    /// which is `HGMessageTransferModule.Name` (`HGMessageTransferModule.cs`
    /// 115-118 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) and the one
    /// value that enables that module (its `Initialise` 66-72) while leaving
    /// the plain one disabled (`MessageTransferModule.Initialise` 74-80).
    /// [`Messaging::enabled`] is false for any other value the section carries
    /// as well, and this is the value that selects the hypergrid module rather
    /// than disabling both: Q944's grid send reads the locality and raises the
    /// undeliverable event only under it.
    pub hypergrid_transfer: bool,
    /// `PrimLimitsModule.Initialise` (`PrimLimitsModule.cs` 56-68): whether the
    /// optional module the parcel capacity check belongs to is loaded, and so
    /// enabled. `Initialise` reads `permissionmodules` through
    /// `GetConfigVarFromSections` over `[Startup]` then `[Permissions]` with the
    /// default `DefaultPermissionsModule`, splits it on commas and trims, and
    /// returns without setting `m_enabled` unless `PrimLimitsModule` is one of
    /// the names (61-66); `AddRegion` then returns early and registers **no**
    /// `OnRezObject` handler while it is false (74-86). So a stock region — the
    /// shipped list is `DefaultPermissionsModule` alone — runs no parcel
    /// capacity check on a rez. The controller's gate is the second condition:
    /// `RegionModulesControllerPlugin` reads `Setup_<ID>` from `[Modules]`
    /// before it loads a module (155, 260, 353), so a listed module disabled by
    /// `Setup_PrimLimitsModule = disabled` never reaches `Initialise`. Of the
    /// four handlers `AddRegion` registers only the rez capacity check is
    /// ported, and only its first branch: the `MaxPrimsPerUser` per-user
    /// branch of `DoCommonChecks` (204-226) has no counterpart in Ferroan.
    pub prim_limits_module: bool,
    pub staff_permissions: StaffPermissions,
    /// The region's `Permissions.PropagatePermissions()` for a copy to
    /// inventory: the `propagate_permissions` key (code default true) under
    /// enforcement, false under bypass, and true without the permissions
    /// module (`Scene.Permissions.cs` 236–248 has no handler then).
    pub propagate_permissions: bool,
    /// `PermissionsModule.m_allowedScriptEditors` (102), which the
    /// `allowed_script_editors` key moves (177-178) and `CanEditScript`
    /// (1426-1427) tests against `UserSet.Administrators`. True is that value:
    /// an ordinary owner may not toggle a script in an object they own, and
    /// only an administrator may. The pin's enum holds two values (70-74) and
    /// the rule names one, so the field is the rule's own truth and not a copy
    /// of the enum.
    pub script_editors_admins_only: bool,
    /// `PermissionsModule.m_allowedScriptCreators` (96), which the
    /// `allowed_script_creators` key moves (175-176) and
    /// `CanCreateObjectInventory` tests against `UserSet.Administrators`
    /// (2463-2467). True is that value: an LSL item may not be put into an
    /// object's inventory at all, and the gate refuses an administrator along
    /// with every ordinary owner, which is the defect
    /// [can-create-object-inventory-refuses-administrators](../../../docs/tranquillity-bugs/can-create-object-inventory-refuses-administrators.md)
    /// records and this row reproduces rather than repairs. The key's other
    /// reader is Q912's link leg, through `CanCreateUserInventory` (2482-2485),
    /// whose 2484 spares an administrator; the shipped key is commented out with
    /// `all` as its documented default (`RegionServerDefaults.ini` 590-594), so
    /// a stock region admits every owner. As with
    /// `script_editors_admins_only` the pin's enum holds two values
    /// (70-74) and the rule names one, so the field is the rule's own truth and
    /// not a copy of the enum.
    pub script_creators_admins_only: bool,
    /// `allow_grid_gods` after `force_grid_gods_only`. Code default is false.
    /// `RegionServerDefaults.ini` sets it true, and a region process loads that
    /// file as inimaster.
    pub allow_grid_gods: bool,
    /// `region_owner_is_god`. Forced off when `force_grid_gods_only` is set.
    pub region_owner_is_god: bool,
    /// `region_manager_is_god`. Forced off when `force_grid_gods_only` is set.
    pub region_manager_is_god: bool,
    /// `automatic_gods`: the GodController fills the initial `viewergodlevel`
    /// with the rights level, so a god account is `IsViewerUIGod` from
    /// creation. Code default is false.
    pub automatic_gods: bool,
    /// `implicit_gods`: god actions without god mode. The constructor's
    /// `implicit_gods` branch suppresses `automatic_gods`' viewer level, so
    /// this reads false for the viewer-god flag. Code default is false.
    pub implicit_gods: bool,
    /// `allowed_script_editors`, the `[Permissions]` over `[Startup]` key
    /// `PermissionsModule` reads at 177-178 and `CanEditScript` applies at
    /// 1426: who may save a script, which overrides the item's own
    /// permissions. Code default is `All` (102). A value the pin cannot parse
    /// keeps that default behind a log line (600-605) instead of refusing the
    /// start, so [`ScriptEditors::read`] fails on nothing either.
    pub script_editors: ScriptEditors,
    /// `[Startup] ScriptEngineChoice` (Q857): whether this region keeps an
    /// engine choice for a script at all. The pin reads it in its scene
    /// constructor (`Scene.cs` 858, the key at 1079) into `m_scriptEngineChoice`,
    /// whose field default is `true` (433), and `Scene.SaveTargetHere`
    /// (`Scene.Inventory.cs` 314-315) then answers no target for an "engine:"
    /// save on a region that keeps none, so the flags the save writes carry no
    /// choice and a second inventory write follows only when the target changed
    /// something else. The shipped region sets the key `true`
    /// (`RegionServerDefaults.ini` 336; the resolved fixture at
    /// `fixtures/config/region-shipped/resolved.txt` 568), so a stock region
    /// keeps choices. The sibling `ScriptEngineChoiceNoMod` (1080, default
    /// `false` at 434) belongs to the prim-inventory arm
    /// (`Scene.Inventory.cs` 550-559), which Ferroan does not serve, and is read
    /// nowhere here. A value that is neither `true` nor `false` stops startup,
    /// as Nini's `GetBoolean` throwing out of the constructor does, where
    /// Ferroan refuses the region — the same answer [`boolean_or`] gives the
    /// other ini booleans here.
    pub script_engine_choice: bool,
    /// `[UserAccountService] UserAccountServerURI`. Empty skips the level lookup.
    pub user_account_server_uri: String,
    /// `[Modules] UserManagementModule` (Q920, row P6.46), which decides whether
    /// the region has a picker at all and whether the hypergrid module's
    /// `AddAdditionalUsers` is the third pass. [`UserManagementModule::read`]
    /// carries the four shapes and the two C# details behind them.
    pub user_management: UserManagementModule,
    /// `[AuthenticationService] AuthenticationServerURI`, the section and key
    /// `AuthenticationServicesConnector.Initialise` reads (61-81) and the one
    /// `GridCommon.ini.example` 176-180 ships pointed at
    /// `${Const|PrivURL}:${Const|PrivatePort}` — the grid's private port, never
    /// the public login port. Empty skips the authentication client rather than
    /// refusing the start, which is what a standalone region gets: its
    /// `Standalone.ini` 63-64 names `LocalServiceModule` here and no URI, and
    /// line 11 names the local connector, so the remote module never runs.
    /// P5.76a2, Q694b.
    pub authentication_server_uri: String,
    /// This grid's gatekeeper, which tells a GridUser visitor's name from a
    /// resident's for `UUIDNameRequest`.
    pub grid_home: crate::names::GridHome,
    /// Estate connection, resolved like `EstateDataService`: DatabaseService
    /// `ConnectionString`, then `EstateConnectionString`, then
    /// `[EstateDataStore] ConnectionString`. Absent means no estate tables.
    pub estate_store: Option<String>,
    /// Estate provider, resolved like `EstateDataService`: DatabaseService
    /// `StorageProvider`, then `[EstateDataStore] StorageProvider` when that
    /// key is present. A SQLite connection with no provider is SQLite.
    pub estate_kind: Option<ferroan_scene::ObjectStoreKind>,
    pub handshake: HandshakeConfig,
    pub circuit_timing: CircuitTiming,
    /// `[ClientStack.LindenCaps]` `Cap_EnvironmentSettings`, the gate
    /// `EnvironmentModule.Initialise` (76-92) reads: `None` when the section
    /// is absent — the module returns without a log line — and otherwise the
    /// key's value, the empty string when the key is absent, the pin's
    /// `GetString` default at 83. The module enables only on `localhost`;
    /// the shipped `RegionServerDefaults.ini` 926 sets it.
    pub environment_settings_cap: Option<String>,
    /// `[ClientStack.LindenUDP]` client and scene throttle caps.
    pub circuit_throttle: CircuitThrottle,
    /// Deadline for ViaLogin circuits which have not opened a viewer connection.
    /// Zero retains the C# legacy behavior of waiting until region shutdown.
    pub login_connect_wait: std::time::Duration,
    /// `[Startup] enableflyslow`: flying with a direction plays `FLYSLOW`.
    /// A value other than true or false stops startup. The region passes
    /// this to the frame (`TerrainFrame::set_fly_slow`) before logins.
    pub fly_slow: bool,
    /// `[Startup] InworldRestartShutsDown` (Q692): whether an in-world restart
    /// ends the process instead of rebuilding the region.
    /// `RemoteAdminPlugin.cs` 274 reads it to make `XmlRpcRestartMethod` restart
    /// every scene rather than the one the request names, and
    /// `Scene.RestartNow` (`Scene.cs` 1503–1505) reads the same key to run the
    /// console's `shutdown` command instead of `Close()` and `Restart()`, so the
    /// two agree: with the key set, "restart this region" means the process
    /// ends. `RestartModule.Initialise` (65) reads it a third time as
    /// `m_rebootAll`. The shipped `RegionServerDefaults.ini` 185 carries
    /// `false`. A value other than true or false stops startup, as
    /// [`boolean`] makes it.
    pub restart_shuts_down: bool,
    /// `[Startup] SkipDelayOnEmptyRegion` (Q692): whether a restart with no
    /// avatar in the region waits out its countdown.
    /// `XmlRpcRestartMethod` 341–373 reads it to count the region's root avatars
    /// and set the delay to zero when it finds none, and
    /// `RestartModule.Initialise` (64) reads the same key as
    /// `m_shortCircuitDelays`, which `OnTimer` (248–255) puts to work again at
    /// every rung of the countdown. `ScheduleRestart` 134–141 short-circuits on
    /// a region holding no presences at all and reads no key, so the pin carries
    /// three readings of one condition. The row's range is the plugin's, so the
    /// plugin's is the one ported; the module's two are
    /// [docs/found/Q692.md](../../../docs/found/Q692.md)'s.
    pub skip_delay_on_empty_region: bool,
    /// `[InWorldz.Phlox] AllowGodFunctions`, else `[YEngine]
    /// AllowGodFunctions`, else false: the script engine's god-function
    /// switch, which `llSetObjectPermMask` gates on before the
    /// administrator rule (D222, `LSLSystemAPI.cs` 11638-11639). A value
    /// other than true or false stops startup, as the engine's
    /// `GetBoolean` parse does. The region passes this to the frame
    /// (`TerrainFrame::set_allow_god_functions`) before logins.
    pub allow_god_functions: bool,
    /// `[Startup] LegacySitOffsets`: the seated pose lifts the seat by the
    /// fixed 0.05 with it, or by the avatar's height times 0.02638 without.
    /// True unless the ini says false — the pin's scene field default
    /// (`Scene.cs` 236, read at 985). The region passes this to the frame
    /// (`TerrainFrame::set_legacy_sit_offsets`) before logins.
    pub legacy_sit_offsets: bool,
    /// `[Startup] UseSceneBackup`, `UpdateStorageEveryNFrames` and the two
    /// persistence windows. `PeriodicBackup` starts true. It is not an ini key.
    pub backup: ferroan_scene::BackupPolicy,
    /// Server identity sent in AgentMovementComplete, like Scene.GetSimulatorVersion.
    pub channel_version: String,
    pub region_secret: Uuid,
    /// Robust xinventory base. Empty when this region has no inventory service.
    pub inventory_server_uri: String,
    /// Robust asset service base. Empty when this region has no asset service.
    pub asset_server_uri: String,
    /// `[AvatarService] AvatarServerURI`. Empty skips `getavatar` and uses the
    /// constructor appearance. The region does not serve the avatar service.
    pub avatar_server_uri: String,
    /// True when `[LibraryService]` is present. The tree is loaded in-process.
    pub library_enabled: bool,
    pub library_name: String,
    /// Resolved by [`Self::load`] against the region directory. [`Self::from_configs`] leaves this empty.
    pub library_file: Option<PathBuf>,
    /// The directory the region files load from and the remote-admin create
    /// row (Q689) writes to: the config directory's `Regions`, or the
    /// `Startup.regionload_regionsdir` override, trimmed — the value
    /// `RemoteAdminPlugin.cs` 785–795 recomputes per create call and this
    /// computes once, at load, from the same two keys. Resolved by
    /// [`Self::load`] against the region directory. [`Self::from_configs`]
    /// leaves this empty.
    pub regions_dir: PathBuf,
    pub cap_grants: CapGrantSet,
    pub monitoring: MonitoringSettings,
    /// `[RemoteAdmin]`. The XML-RPC admin listener and its password and address
    /// checks (P5.74, Q688). Not `Debug`: `access_password` is private.
    pub remote_admin: RemoteAdminSettings,
    /// Stdout, `LOGDIR`, JSON, OTLP and the remote console. Not `Debug`.
    pub logs: ferroan_log::Settings,
    /// `[Terrain] InitialTerrain` (`pinhead-island` when absent): the map a
    /// region store with no `terrain` and no `bakedterrain` row gets. The
    /// terrain rows live in [`Self::object_store`], as C#'s
    /// `SimulationDataService` keeps prims, settings and terrain in one store.
    /// A SQLite file that is not on disk runs it without storing it.
    pub initial_terrain: ferroan_scene::InitialTerrain,
    /// SceneGraph's optional clamp on the scale of restored world prims.
    pub prim_scale_limits: Option<ferroan_scene::PrimScaleLimits>,
    /// Size limits applied when a restored part would receive a physics actor.
    /// Always set, including when [`Self::prim_scale_limits`] is absent.
    pub physics_scale_limits: ferroan_scene::PhysicsScaleLimits,
    /// Whether stored prims can acquire physics actors on admission.
    pub collidable_prims: bool,
    /// `[Startup] physical_prim`, default true: whether a flag edit can make
    /// an actor physical (`Scene.PhysicalPrims`).
    pub physical_prims: bool,
    /// Whether the region loaded `SceneCommandsModule`, the
    /// `ISceneCommandsModule` the estate debug request reaches
    /// (`EstateManagementModule.cs` 1646-1656) (Q741). True unless
    /// `[Modules] Setup_SceneCommandsModule` is exactly `disabled`:
    /// `RegionModulesControllerPlugin.cs` 352-356 reads
    /// `modulesConfig.GetString("Setup_" + node.ID, string.Empty)` and skips
    /// the module only on that one word, and the plugin is registered under
    /// the id `SceneCommandsModule` (`PluginRegistration.cs` 75). A stock
    /// region therefore has the module, so the debug request does change the
    /// physics worker; with it disabled the stored flags still land and the
    /// worker keeps stepping, as P3.58 records.
    pub scene_commands_module: bool,
    /// Whether the region loaded `PresenceModule`, the shared module that
    /// registers `requestonlinenotification` (`PresenceModule.cs` 111-114) (Q862).
    /// `setup_module_enabled` answers `[Modules] Setup_PresenceModule` as
    /// `RegionModulesControllerPlugin.cs`'s `CheckModuleEnabled` (256-284)
    /// answers it for every discovered node: 259-260 reads
    /// `modulesConfig.GetString("Setup_" + node.ID, string.Empty)`, 263 loads the
    /// module on an empty value, 267 unloads it on the one word `disabled`
    /// compared ordinally, and 271-280 then takes the class after the first
    /// slash — or the whole value when there is none — and accepts only an empty
    /// class or the module's exact full type name, the one
    /// `Source/OpenSim.Region.CoreModules/PluginRegistration.cs` 60 registers
    /// under the id `PresenceModule`. A stock region names no key and has the
    /// module, so the (322) and (323) notices go out; with it unloaded the method
    /// is unregistered, `HandleGenericMessage` returns at `LLClientView.cs`
    /// 8985-8986 before it reads the packet, and the presence service is asked
    /// nothing.
    ///
    /// The class comparison is exact, so `Disabled` and `no` unload the module
    /// here as they do at the pin. Every other `Setup_` read in this crate still
    /// compares only that one word, the scene-commands, default-permissions,
    /// prim-limits and groups gates and the groups service connector's among
    /// them: a value that is neither absent, empty nor exactly `disabled` leaves
    /// those modules loaded here and unloads them at the pin, which compares the
    /// value's class part against `node.Type.ToString()` too.
    /// [Q862](../../../docs/found/Q862.md) records that.
    pub presence_module: bool,
    /// The engine layout the pin's `ResolveScriptEngine` reads at each
    /// script start: `[Startup] DefaultScriptEngine` (`YEngine` when absent,
    /// `Scene.cs` 1077), `[YEngine] Enabled` and `[InWorldz.Phlox] Enabled`
    /// (false when absent, as each engine reads it). A value other than true
    /// or false stops startup, as Nini's `GetBoolean` throws at the pin. The
    /// region start routes each loaded item with it, and a compile refusal on
    /// a YEngine route is the `script.yengine-only` refusal (D125).
    pub script_engines: ferroan_scene::EngineLayout,
    /// `[Startup] UseTrashOnDelete`, default true: a Delete copies the group
    /// to the owner's Trash folder (or Lost and Found for another owner's
    /// object) instead of removing it without a copy (`Scene.m_useTrashOnDelete`,
    /// `Scene.Inventory.cs` 2962). The region passes this to the frame
    /// (`TerrainFrame::set_use_trash_on_delete`) before logins.
    pub use_trash_on_delete: bool,
    /// The linkset capacity `LinkPartsToGroup` refuses a merge against:
    /// `[Startup] LinksetPrims`, default 0 (`Scene.cs` 1048), replaced by the
    /// region's own `LinksetPrims` in its Regions.ini section when that reads
    /// positive (`RegionInfo.cs` 683, `Scene.cs` 1049–1051). A negative value
    /// leaves the C# `> 0` gate open, so it reads 0, and the D42 hard cap of
    /// `MAX_LINKSET_PRIMS` stands as the only bound (Q71). A positive value
    /// above the cap stays as configured here, but the bound clamps it to the
    /// cap where a link runs (`ferroan-scene`'s `effective_capacity`): the
    /// backup refuses to write such a linkset, the store refuses to load it
    /// and the physics cook refuses it, so an unclamped merge would leave the
    /// region running a linkset none of the layers can persist or cook.
    pub linkset_prims: u32,
    /// `RegionInfo.ObjectCapacity`. Regions.ini `MaxPrims`, default 15,000.
    /// A value that is not a signed 32-bit integer stops startup.
    pub object_capacity: i32,
    /// `[Economy]`: the region's money module (Q614). The default is the
    /// shipped region — the master ini's section exists with every key
    /// commented out, so the module is registered with the Nini defaults.
    /// A value that is not a signed 32-bit integer, a float or `true`/`false`
    /// stops startup, as the pin's `GetInt`/`GetFloat`/`GetBoolean` throwing
    /// out of `Initialise` does.
    pub money: ferroan_scene::money::MoneyModuleConfig,
    /// `[SimulatorFeatures]`: the two booleans
    /// `SimulatorFeaturesModule.Initialise` reads at Pin10 `7dbaf74dd6`
    /// (`SimulatorFeaturesModule.cs` 78–89, Q918). The default is the shipped
    /// region — `RegionServerDefaults.ini` carries no `[SimulatorFeatures]`
    /// section — so both keep the pin's field initialisers (67 and 69) and the
    /// document the capability answers carries no `ExportSupported` key. A
    /// value that is not `true` or `false` stops startup, as the pin's
    /// `GetBoolean` throwing `ArgumentException` out of `Initialise` does, and
    /// nothing catches that throw before the region's load ends.
    ///
    /// Only `ExportSupported` is read. The section's other key, `ScriptSyntax`
    /// (84), belongs to the script-syntax leg — `ReadScriptSyntax` (450–493)
    /// and the `LSLSyntax` cap (241–245) — which is the phase 6 plan's question
    /// 11, so a region that sets it gets the same answer as one that does not.
    pub simulator_features: ferroan_scene::features::SimulatorFeaturesConfig,
    /// `[Estates]`: the estate handler's registration (Q663). The default is
    /// the shipped region — `RegionServerDefaults.ini` carries no `[Estates]`
    /// section — so the module is on with the port and token the absent
    /// section leaves. A `Port` that is not a signed 32-bit integer stops
    /// startup, as the pin's `GetInt` throwing `FormatException` out of
    /// `Initialise` does (measured on the pin's own Nini 0.9.2.16: an empty
    /// value throws too, and `+7` and padded ` 5 ` parse).
    pub estates: EstatesSettings,
    /// The region's economy URL (Q709): `economy` read from `[Economy]`, then
    /// from `[GridInfo]`, the later section overwriting the earlier one
    /// (`Util.GetConfigVarFromSections`, `Util.cs` 2135–2173, called by
    /// `GridInfo.cs` 507 for the `SceneGridInfo` that `Scene.cs` 948 builds
    /// from the region's own config — never from a grid reply). `None` when
    /// neither section carries the key; an empty value reads as `Some("")`,
    /// which the `currency-base-uri` guard at `SampleMoneyModule.cs` 181–182
    /// treats as no URL. The pin refuses startup when a set URL has an
    /// invalid or unresolvable host (`GridInfo.cs` 508–516); Ferroan does not
    /// validate the URL here, and docs/found/Q709.md records that divergence.
    pub grid_economy_url: Option<String>,
    /// `RegionInfo.AgentCapacity` (`RegionInfo.cs` 293, 698). The region's own
    /// section reads `MaxAgents`, default 100 — the same section and the same
    /// `GetInt` as `MaxPrims`, so this is not a `[Startup]` key. The
    /// `RegionInfo` packet sends it as `RegionInfo2.HardMaxAgents`
    /// (`LLClientView.cs` 6660). A value that is not a signed 32-bit integer
    /// stops startup, as `MaxPrims` does.
    pub agent_capacity: i32,
    /// `[NPC]`: the region's NPC module and its per-scene creation cap (Q627).
    /// The default is the shipped region — the master ini's `[NPC]` section
    /// exists with every key commented (2829–2850), so the module is enabled
    /// with the Nini defaults and the cap at its field initial, 40. A missing
    /// section leaves the module off, as it leaves `BotManager` off
    /// (`BotManager.cs` 184–189). A value that is not a signed 32-bit integer
    /// or `true`/`false` stops startup, as the pin's `GetInt`/`GetBoolean`
    /// throwing out of `Initialise` does.
    pub npc: ferroan_scene::npc::NpcModuleConfig,
    /// `[SMTP]`: the region's email module and its outbound mail transport
    /// (Q370b, P4.F3.6b). Unlike the module configs above, a value Nini refuses
    /// does not stop startup: the pin logs one line and returns from
    /// `Initialise`, leaving the module off, and this does the same. The DNS gate
    /// at 156-161 is the one part that cannot run here, so
    /// [`Self::resolve_email`] finishes the read at startup.
    pub email: EmailSettings,
    /// `[Network]`'s URL listener settings (Q844a, P4.33a): the inbound LSL HTTP
    /// module's configuration, which is what [`crate::lsl_http::UrlModule::new`]
    /// takes. Unlike the module configs above, a value Nini refuses **does** stop
    /// startup: `UrlModule.Initialise` has no `try`, so `GetInt` throwing at 133
    /// or 166 leaves the region not started, exactly as `RegionConfigError`
    /// stops it here. The DNS gate at 152-158 is the one part that cannot run
    /// synchronously, so [`Self::resolve_url`] finishes the read at startup —
    /// [`url_settings`] stops with [`UrlSettings::pending`] set, and
    /// [`settle_url_host`] resolves that host and, when it resolves, enables the
    /// module. The three error texts are the pin's own, in the pin's order.
    pub url: UrlSettings,
    /// `[Attachments]`: the region's attachments module verdicts (Q571b).
    /// Unlike `[NPC]`, a missing section leaves the module **on** — the
    /// `Initialise` else branch (`AttachmentsModule.cs` 74) sets `Enabled =
    /// true` and the wear option keeps its field initial true (54) — and a
    /// disabled section still reads `WearReplacesAll`, the two reads sitting
    /// together with no `Enabled` gate between them (69–70). The default is
    /// the shipped region: `RegionServerDefaults.ini` carries the section with
    /// `Enabled = true` uncommented and `WearReplacesAll` commented
    /// (1128–1137). A value that is neither `true` nor `false` stops startup,
    /// as Nini's `GetBoolean` throwing `ArgumentException` out of
    /// `Initialise` does — the module controller has no catch around it
    /// (RegionModulesControllerPlugin.cs 400–403), so the pin aborts scene
    /// construction where Ferroan refuses the region.
    pub attachments: ferroan_scene::attachments::AttachmentsModuleConfig,
    /// The inventory-access gate's input (Q571b, Q857): `[Modules]
    /// InventoryAccessModule` names either of the two modules the pin ships,
    /// `BasicInventoryAccessModule` or `HGInventoryAccessModule`. Each compares
    /// the key to its own `Name` exactly — `Initialise`
    /// (InventoryAccessModule.cs 76–91, the comparison at 82, and
    /// HGInventoryAccessModule.cs 81–118, at 87) — to decide whether its
    /// `AddRegion` (107–117, and HG's 120–125 which delegates to it) registers
    /// `IInventoryAccessModule` at 115,
    /// the interface `AttachmentsModule.RegionLoaded` (111–121) requires before
    /// it keeps the attachments module and the one
    /// `Scene.CapsUpdateItemAsset` (Scene.Inventory.cs 753–754) asks the scene
    /// for before a save reaches the module. The Hypergrid module derives from
    /// the basic one (43) and its own save (289–291) calls the base first, so a
    /// local resident's save runs on either name and the gate admits both. The
    /// shipped `Standalone.ini` sets the key quoted (22) and the master does not
    /// set it, so a stock standalone region passes the gate and a master-only
    /// region does not (docs/found/Q571b.md records the divergence). Ferroan has
    /// no foreign-inventory connector: on the Hypergrid name the gate admits the
    /// local save and the transfer of a foreign inventory stays a separate row.
    pub inventory_access: bool,
    /// The `[Map]`/`[Startup]` `WorldMapModule` key (Q740): whether the pin's
    /// world map module registers `IWorldMapModule` on the scene, which the
    /// `refreshmapvisibility` estate command's first check reads
    /// (`LLClientView.cs` 11293). The default is the shipped region — the key
    /// commented out at `RegionServerDefaults.ini` 503, so it resolves to its
    /// `"WorldMap"` default and the module registers.
    pub world_map_module: ferroan_scene::map_refresh::WorldMapModule,
    /// The three `[LandManagement]` keys the god mark reads (Q706):
    /// `DefaultAdministratorOwnerUUID`, `DefaultAdministratorGroupUUID` and
    /// `DefaultAdministratorParcelName` (`LandManagementModule.cs` 140-142).
    /// The shipped section carries none of them
    /// (`fixtures/config/region-shipped/resolved.txt` 286-288 lists the three
    /// keys it does carry), so a stock region keeps the two zero ids and the
    /// `"Admin Parcel"` name, and the mark's ini alert is its only outcome.
    /// The section's layer update distance and view distance (138-139) still
    /// belong to rows that have not landed, the parcel overlay's; the three
    /// ban keys (143-148) are read into `ban_lines` beneath this field (Q704).
    pub land_management: ferroan_scene::parcels::god::LandManagementConfig,
    /// The three `[LandManagement]` ban keys `LandManagementModule.Initialise`
    /// (143-148) reads (Q704, P5.12d): `ShowParcelBansLines`,
    /// `DisableParcelBans` and `BanLineSafeHeight`. Resolved as the pin
    /// resolves them: the two booleans are case-insensitive `true`/`false`
    /// with no trim, at the module's field defaults (92-93), and the height is
    /// Nini `GetFloat`'s measured shape, kept as read — the ini write at 146
    /// bypasses the property's dead (20, 5000] snap (111-120). The 147-148
    /// fold is applied here: `DisableParcelBans` forces the show flag off. A
    /// value that is not `true`/`false` or not a number stops startup, as the
    /// pin's `GetBoolean`/`GetFloat` throwing out of `Initialise` does.
    pub ban_lines: ferroan_scene::BanLines,
    /// `[BotPersistence]`: the bot persistence file, its three caps and its
    /// default TTL (Q632). The section is absent from the shipped defaults, so
    /// a region that does not name it leaves persistence off, and `Enabled`
    /// defaults false here (129) where `[NPC]`'s defaults true (58). A missing
    /// section or `Enabled = false` returns before the nine reads at 136–144,
    /// so the caps stay at their field initials — 10, 15 and 50 — whatever the
    /// section spells them. A value that is not `true`/`false` or not a signed
    /// 32-bit integer stops startup, as the pin's `GetBoolean`/`GetInt` throwing
    /// out of `Initialize` does.
    pub bot_persistence: ferroan_scene::bot_persistence::BotPersistenceConfig,
    /// Region store for prims. `[SimulationDataStore]` replaces
    /// `[DatabaseService]` when its key is present. SQLite, MySQL and
    /// PostgreSQL providers are kept. A null provider leaves this empty.
    pub object_store: Option<ObjectStore>,
    /// `[ClientStack.LindenUDP] CaptureFile`. Empty leaves datagram capture off.
    pub udp_capture: Option<PathBuf>,
    /// `[ClientStack.LindenUDP] SupportViewerObjectsCache`. Absent means on,
    /// matching `LLUDPServer`'s field default. The harness writes false for the
    /// full-update captures.
    pub viewer_objects_cache: bool,
    /// `[InterestManagement] UpdatePrioritizationScheme` when that key is set.
    /// Absent leaves the shipped default. Startup warns when the value is not
    /// `BestAvatarResponsiveness`. This process does not compute another scheme.
    pub prioritization_scheme: Option<String>,
    /// `[InterestManagement] ReprioritizationInterval`, milliseconds. Code
    /// default is 5000 (`Scene.cs` 1270; the constructor reads the key at
    /// 1195–1196). `RegionServerDefaults.ini` sets 2000, and a region process
    /// loads that file as inimaster. The key is absent only with inimaster
    /// none or a custom master.
    pub reprioritization_interval_ms: f32,
    /// `[InterestManagement] RootReprioritizationDistance`, already clamped
    /// to at least 32 m. Absent is 32. The shipped file sets 10.0.
    pub root_reprioritization_distance: f32,
    /// `[Sounds] MaxDistance`, the cut-off `SoundModule` uses for a triggered
    /// sound. Absent leaves 100, which is both the code default
    /// (`SoundModule.cs` 64–80: the no-section branch sets 100.0f at 71 and
    /// the section branch defaults the key to 100.0f at 78) and the shipped
    /// value (`RegionServerDefaults.ini` 2957–2962). A radius of 0 on a part
    /// becomes this and is written back onto the part
    /// (`SoundModule.cs` 192–196). The section's `Module` key is read beside
    /// it, as [`Self::sound_enabled`] carries (Q613).
    pub sound_max_distance: f32,
    /// The `[Sounds] Module` gate, the comparison `SoundModule.Initialise`
    /// (75–78) makes: the key, defaulting to
    /// `OpenSim.Region.CoreModules.dll:SoundModule`, equals the assembly file
    /// name plus the type name. A section that is absent, or present without
    /// the key, leaves the module on — the default **is** the compared name;
    /// another module's name turns it off while its own `MaxDistance` still
    /// reads, and `RegionLoaded` 89–98 then never registers the module, so
    /// the module's own doors in the frame answer the pin's null-module case
    /// while the gain change — the pin's one exception, `llAdjustSoundVolume`
    /// (`LSL_Api.cs` 7379–7383) calling the part's `AdjustSoundGain` with no
    /// module check — rides past a closed gate (docs/found/Q613.md F7). The
    /// shipped
    /// file sets the matching name (`RegionServerDefaults.ini` 2957–2962):
    /// the module name and the 100 m default match, the row's own words.
    /// The pin's answers for every shape, including the `Module` key's trim
    /// spellings Q613 measured, are in `fixtures/sound/geometry.json`
    /// `max_distance`, and the reader's tests replay them.
    pub sound_enabled: bool,
    /// `[InterestManagement] ObjectsCullingByDistance`. Absent is false.
    /// Applied when true; the viewer object cache no longer turns it off
    /// (Q387), because a returning group is queued `CancelKill | UpdateProbe`
    /// (`LLClientView.cs` 5962–5967).
    pub objects_culling_by_distance: bool,
    /// `[ClientStack.LindenUDP] SupportViewerObjectsCache`. Absent is true,
    /// as `LLUDPServer` starts. `HandlerRegionHandshakeReply` stores the
    /// agent's flags here (`LLClientView.cs` 9311–9323), and the empty-cache
    /// bit decides whether a re-entry probes the group or sends it in full.
    pub support_viewer_objects_cache: bool,
    /// `WorldMapModule.Initialise` (138–154): the four `[Map]`/`[Startup]`
    /// keys the world map reads. See [`crate::world_map::WorldMapSettings`].
    pub world_map: crate::world_map::WorldMapSettings,
    /// The region server ini. The frame passes it to `Physics::start`, so
    /// `[Jolt]` keys apply (`PhysicsStepRate = 0` is one step) and a
    /// `[Startup] physics` value other than `Jolt` logs the D110 warning.
    pub server: Config,
}

/// Status and metrics settings. Not `Debug`: the managed-stats password is private.
#[derive(Clone)]
pub struct MonitoringSettings {
    /// `[Monitoring] Enabled`. Absent means true, as in `MonitorModule`.
    pub monitor_enabled: bool,
    /// Loopback metrics listener. `None` unless `[Monitoring] Metrics` is true.
    pub metrics_listen: Option<SocketAddr>,
    /// `Startup.ManagedStatsRemoteFetchURI`. Empty leaves the route unregistered.
    pub managed_stats_uri: String,
    /// `Startup.ManagedStatsRemoteFetchPassword`. Empty means the route is open.
    pub managed_stats_password: String,
    /// `[WebStats] enabled`. Absent means false.
    pub web_stats: bool,
}

/// `[RemoteAdmin]`, read as `RemoteAdminPlugin.Initialise` reads it at Pin10
/// `7dbaf74dd6` (`RemoteAdminPlugin.cs` 91–121 and 170). Not `Debug`:
/// `access_password` is the admin password.
#[derive(Clone)]
pub struct RemoteAdminSettings {
    /// `[RemoteAdmin] enabled`. Absent means false, as at `RemoteAdminPlugin.cs`
    /// 91–92, where a missing section or a false key leaves the plugin off.
    pub enabled: bool,
    /// `[RemoteAdmin] port`. Zero means the region's own HTTP server:
    /// `MainServer.GetHttpServer` answers `DefaultServer` for port 0
    /// (`MainServer.cs` 377–380) and ignores the bind address in that case.
    pub port: u16,
    /// `[RemoteAdmin] bind_ip_address`, trimmed as at `RemoteAdminPlugin.cs`
    /// 119. Empty means the server binds where `[Network] bind_ip_address`
    /// says, because the plugin passes `null` for the address (120).
    pub bind_ip_address: String,
    /// `[RemoteAdmin] access_password`. Not trimmed: the pin compares the key
    /// as written (`RemoteAdminPlugin.cs` 100). Empty is the pin's default.
    pub access_password: String,
    /// `[RemoteAdmin] access_ip_addresses`, split on commas and trimmed with
    /// empty entries dropped (`RemoteAdminPlugin.cs` 102–115,
    /// `Util.SplitCommaArray` is `','`). Empty means every address is allowed.
    pub access_ip_addresses: Vec<String>,
    /// `[RemoteAdmin] enabled_methods`. Absent means `"all"`
    /// (`RemoteAdminPlugin.cs` 170). Not trimmed and not lower-cased here: the
    /// pin lower-cases only the comparison against `"all"` (181).
    pub enabled_methods: String,
    /// `[RemoteAdmin] region_limit`, as written. The pin reads it per create
    /// call (`RemoteAdminPlugin.cs` 705) with Nini's `GetInt`, so an unreadable
    /// value is a fault of that call and not a startup failure. Absent is 0,
    /// which disables the capacity check (718).
    pub region_limit: Option<String>,
    /// `[RemoteAdmin] create_region_enable_voice`, as written. Read per create
    /// call (706) with Nini's `GetBoolean`; absent is false.
    pub create_region_enable_voice: Option<String>,
    /// `[RemoteAdmin] create_region_public`, as written. Read per create call
    /// (707) with Nini's `GetBoolean`; absent is true, the code default the
    /// shipped file overrides with false (1889).
    pub create_region_public: Option<String>,
    /// `[RemoteAdmin] region_file_template`, as written. Read per create call
    /// (813) with Nini's `GetString`; absent is `"{0}x{1}-{2}.ini"`.
    pub region_file_template: Option<String>,
}

/// `[Estates]`, as `EstateModule.Initialise` reads it at Pin10
/// `7dbaf74dd6` (`EstateModule.cs` 67–96). Not `Debug`: `token` is the
/// handler's shared secret.
#[derive(Clone)]
pub struct EstatesSettings {
    /// False when `[Estates]` names any module other than `"EstateModule"`,
    /// `None` included (`EstateModule.cs` 74–77, where the comparison is
    /// against `Name`, 143–146). The section absent leaves the module on
    /// (83–86), and so does the key absent — Nini's `GetString` answers the
    /// default `"EstateModule"` (measured on the pin's Nini 0.9.2.16: an
    /// empty stored value answers `""`, which names no module and turns the
    /// handler off, exactly as the pin's comparison does). A disabled module
    /// registers no route: `Initialise` returns at 77 before the handler at
    /// 94–95.
    pub enabled: bool,
    /// `[Estates] Port` (`EstateModule.cs` 79), absent or `0` meaning the
    /// region's own HTTP port (69 and 90–91). Kept as the `int` the pin's
    /// `GetInt` answers; the pin casts it to `uint` (79), and a negative
    /// value wraps there into a port no listener binds — Ferroan serves
    /// `/estate` on the region's HTTP port whatever this says, the port the
    /// grid's `ServerURI` resolves to and the connector posts to
    /// (`EstateConnector.cs` 203–205), so the cast has nothing to bind and
    /// docs/found/Q663.md records the divergence.
    pub port: i32,
    /// `[Estates] Token` (`EstateModule.cs` 81). `None` unless the operator
    /// set the key — Ferroan does not ship the published default the pin
    /// falls back to (`EstateModule.cs` 51), by section 5 question 16 of
    /// [PHASE5-LAND-ESTATES-GROUPS.md](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md),
    /// decided by the maintainer on 10 December 2026: a region with no
    /// configured token refuses every request, and a C# neighbour in a shared
    /// estate must set `[Estates] Token` to match. An empty stored value is
    /// `Some("")` — Nini answers the value, not the default, for a key that
    /// is present but empty (measured) — and a request whose `TOKEN` field
    /// parses to the empty string matches it, as the pin's ordinal string
    /// comparison does.
    pub token: Option<String>,
}

impl RegionConfig {
    pub fn load(load: &RegionLoad) -> Result<Self, RegionConfigError> {
        let resolved = load.load()?;
        let directory = resolved
            .config
            .get("Startup", "regionload_regionsdir")
            .unwrap_or("Regions")
            .trim();
        let regions_path = load.config_dir.join(Path::new(directory));
        let regions = load_regions(&regions_path)?;
        let mut region = Self::from_configs(&resolved.config, &regions)?;
        region.library_file = library_file(&load.config_dir, &resolved.config)?;
        region.regions_dir = regions_path;
        Ok(region)
    }

    pub async fn resolve_control_plane(&mut self) -> Result<(), RegionConfigError> {
        self.control_plane.resolve().await?;
        Ok(())
    }

    /// The startup open of the experience connector
    /// ([`ExperienceClient::open`](crate::experience::ExperienceClient::open)):
    /// the `[Modules]` gates are read and the local connector's in-process
    /// MySQL service loads where the config selects it. A remote gate that
    /// cannot name its service is an error and stops startup; a local load
    /// that fails leaves the connector off, as the pin's module system does.
    pub async fn resolve_experience(&mut self) -> Result<(), RegionConfigError> {
        self.experience = crate::experience::ExperienceClient::open(&self.server).await?;
        Ok(())
    }

    /// The startup open of the groups connector
    /// ([`GroupsClient::open`](crate::groups::GroupsClient::open)): a local
    /// source's `GroupsService` opens over the two pools the config names.
    /// The failure stops startup, unlike the experience connector's local
    /// load, which logs and leaves the connector off: the pin's local module
    /// constructor throws inside `Initialise`
    /// (`GroupsServiceBase.cs` 74-94), the loader calls `Initialise` outside
    /// the catch around `CreateInstance`
    /// (`RegionModulesControllerPlugin.cs` 173-184), and the throw leaves the
    /// region not started. A remote or absent source is already final at
    /// `from_config`, and this returns it unchanged.
    pub async fn resolve_groups(&mut self) -> Result<(), RegionConfigError> {
        self.groups = crate::groups::GroupsClient::open(&self.server).await?;
        Ok(())
    }

    /// The DNS half of the profile-service gate
    /// ([`ProfilesClient::settle`](crate::profiles::ProfilesClient::settle)):
    /// resolve the host `ProfileServiceURL` names through the region's resolver.
    ///
    /// Unlike [`RegionConfig::resolve_email`], a host that does not resolve stops
    /// the start. The pin resolves inside `UserProfileModule.Initialise` and
    /// throws on the failure (`UserProfileModule.cs` 294-302: 297 is the
    /// `new OSHTTPURI(ProfileServiceURL, true)` whose constructor calls
    /// `Util.GetHostFromDNS` and `IsResolvedHost`, 300 logs "Could not resolve
    /// ProfileServiceURL", 301 throws), and the module loader calls `Initialise`
    /// outside the catch that wraps only `CreateInstance`
    /// (`RegionModulesControllerPlugin.cs` 173-184), so the throw leaves the
    /// region not started. `from_config` has already answered for a URI whose
    /// syntax is wrong; this is the host being a host the machine can find.
    pub async fn resolve_profiles(&mut self) -> Result<(), RegionConfigError> {
        self.profiles
            .settle(&ferroan_services::grid::SystemDns)
            .await
    }

    /// The DNS half of the email gate ([`settle_email_host`]): resolve the host
    /// [`email_settings`] left pending through the region's resolver, then run the
    /// reads the gate guards. Nothing here stops startup — a host that does not
    /// resolve logs the pin's own line and leaves the module off, as the pin's
    /// `Initialise` does.
    pub async fn resolve_email(&mut self) {
        settle_email_host(
            &mut self.email,
            &self.server,
            &ferroan_services::grid::SystemDns,
        )
        .await;
    }

    /// The DNS half of the URL gate ([`settle_url_host`]): resolve the host
    /// [`url_settings`] left pending through the region's resolver, then enable
    /// the module and read the total. Nothing here stops startup for a host that
    /// does not resolve — the module stays off carrying the pin's third error
    /// text, as the pin's `Initialise` does at 152-158. A total that is not a
    /// signed 32-bit integer stops it, because the pin's `GetInt` throws with no
    /// `catch` around it.
    pub async fn resolve_url(&mut self) -> Result<(), RegionConfigError> {
        settle_url_host(&mut self.url, &ferroan_services::grid::SystemDns).await
    }

    pub fn from_configs(server: &Config, regions: &Config) -> Result<Self, RegionConfigError> {
        let mut names = regions.section_names();
        let name = names.next().ok_or(RegionConfigError::RegionCount)?;
        if names.next().is_some() {
            return Err(RegionConfigError::RegionCount);
        }
        if name.is_empty() || name.len() > 256 {
            return Err(value(name, "region name", "must contain 1 to 256 bytes"));
        }
        let id = uuid(regions, name, "RegionUUID", None)?;
        if id.is_nil() {
            return Err(value(name, "RegionUUID", "must not be zero"));
        }
        let location = required(regions, name, "Location")?;
        let (x, y) = location.split_once(',').ok_or_else(|| {
            value(
                name,
                "Location",
                "expected two map coordinates separated by a comma",
            )
        })?;
        let coordinate = |text: &str| -> Result<u32, RegionConfigError> {
            let tile: u32 = text
                .trim()
                .parse()
                .map_err(|_| value(name, "Location", "expected unsigned map coordinates"))?;
            if tile > i32::MAX as u32 / 256 {
                return Err(value(
                    name,
                    "Location",
                    "coordinate exceeds the grid's signed metre range",
                ));
            }
            Ok(tile)
        };
        let location = [coordinate(x)?, coordinate(y)?];
        // Util.GetConfigVarFromSections visits Map, then Startup; the latter
        // overrides values already found, including an explicitly empty value.
        // The resolved value is `Scene.m_generateMaptiles` (1085–1089), and the
        // refusal admits one value only, so the field is false in every
        // configuration that reaches a running region.
        let generate_maps = server
            .get("Startup", "GenerateMaptiles")
            .or_else(|| server.get("Map", "GenerateMaptiles"))
            .unwrap_or("true");
        let generate_maptiles = !generate_maps.eq_ignore_ascii_case("false");
        if generate_maptiles {
            return Err(value(
                "Map",
                "GenerateMaptiles",
                "P5.58 (Q674) generates, encodes and stores the tiles; set false until it lands",
            ));
        }
        // `Scene.cs` 1105–1118, the `GenerateMaptiles` false branch. The pin
        // installs the resolved value on `RegionSettings.TerrainImageID`: the
        // `[Map]`/`[Startup]` `MaptileStaticUUID` when its text is not the zero
        // UUID and parses, and the region section's own `MaptileStaticUUID`
        // otherwise (`RegionInfo.cs` 686–691). It logs only the fallback, and
        // logs it even when that reads zero.
        //
        // **Nothing in Ferroan serves that asset**, so a region that names one is
        // refused rather than started advertising a map texture the store does
        // not hold. This is the refusal `origin/main` carried before P5.57 read
        // the key, and the alternative the review offered: installing the value
        // needs both halves of the pin's chain, the settings row's id — which
        // P5.58 (Q674) writes — and the grid region record's `regionMapTexture`,
        // which `grid.rs` sends as the zero UUID for every region and which the
        // pin fills from the *stored* `TerrainImageID` when no config key names
        // one (`IGridService.cs` 295 and 428). Sending the config value alone
        // would fix the configured region and leave the migrated one wrong, so
        // it is not a half of this row's. P5.57's "installs `MaptileStaticUUID`"
        // clause therefore stays open, recorded as D196, and
        // `docs/found/Q672.md` records what the full install needs.
        //
        // Refusing either key is the refusal the pin's install would produce:
        // the installed value is non-nil exactly when the global key is non-nil
        // or, with it nil, the region section's is. The precedence between the
        // two keys decides *which* asset a later row installs and has no
        // observable effect while none does, so it is recorded here and not
        // carried as code.
        //
        // A key that does not parse stops startup here rather than falling back
        // as the pin does, because Ferroan reports a malformed configuration
        // value instead of ignoring it (AGENTS.md 6). D196 records the
        // divergence and `docs/found/Q672.md` its measurement.
        let map_section = if server.get("Startup", "MaptileStaticUUID").is_some() {
            "Startup"
        } else {
            "Map"
        };
        let global_tile = uuid(server, map_section, "MaptileStaticUUID", Some(Uuid::nil()))?;
        let region_tile = uuid(regions, name, "MaptileStaticUUID", Some(Uuid::nil()))?;
        if !global_tile.is_nil() || !region_tile.is_nil() {
            return Err(value(
                name,
                "MaptileStaticUUID",
                "P5.57 (Q672) reads the key and nothing serves the asset; P5.58 (Q674) writes the settings row's map tile id",
            ));
        }
        let mut size = [256, 256];
        for (index, key) in ["SizeX", "SizeY"].into_iter().enumerate() {
            size[index] = number(regions, name, key, "256")?;
            if size[index] != 256 {
                return Err(value(name, key, "P2.0d supports 256 metre regions"));
            }
        }
        let udp_ip = ip(regions, name, "InternalAddress", "0.0.0.0")?;
        let udp_port = port(regions, name, "InternalPort", "9000")?;
        let http_ip = ip(server, "Network", "bind_ip_address", "0.0.0.0")?;
        let http_port = port(server, "Network", "http_listener_port", "9000")?;
        if boolean(server, "Network", "http_listener_ssl")?
            || boolean(server, "Network", "https_listener")?
        {
            return Err(value(
                "Network",
                "http_listener_ssl",
                "TLS listeners are not implemented",
            ));
        }
        if boolean(regions, name, "ResolveAddress")? {
            return Err(value(
                name,
                "ResolveAddress",
                "startup DNS rewriting is not implemented",
            ));
        }
        let external_host = required(regions, name, "ExternalHostName")?;
        if external_host == "SYSTEMIP"
            || external_host.len() > 253
            || external_host
                .chars()
                .any(|c| c.is_whitespace() || matches!(c, '/' | '\\' | '?' | '#' | '@'))
        {
            return Err(value(
                name,
                "ExternalHostName",
                "give an explicit IP address or host name",
            ));
        }
        let server_uri = format!("http://{external_host}:{http_port}/");
        check_uri(&server_uri).map_err(|reason| value(name, "ExternalHostName", reason))?;
        let grid_server_uri = required(server, "GridService", "GridServerURI")?;
        check_uri(grid_server_uri)
            .map_err(|reason| value("GridService", "GridServerURI", reason))?;
        let presence_server_uri = required(server, "PresenceService", "PresenceServerURI")?;
        check_uri(presence_server_uri)
            .map_err(|reason| value("PresenceService", "PresenceServerURI", reason))?;
        let grid_user_server_uri = required(server, "GridUserService", "GridUserServerURI")?;
        check_uri(grid_user_server_uri)
            .map_err(|reason| value("GridUserService", "GridUserServerURI", reason))?;
        // GridUserServicesConnector uses OSHHTPHost.URI, a host/port base;
        // unlike the other connectors it does not accept a service path prefix.
        if reqwest::Url::parse(grid_user_server_uri)
            .map_err(|_| {
                value(
                    "GridUserService",
                    "GridUserServerURI",
                    "expected an HTTP service URI",
                )
            })?
            .path()
            != "/"
        {
            return Err(value(
                "GridUserService",
                "GridUserServerURI",
                "expected a host/port base without a path prefix",
            ));
        }
        reject_unsupported_auth(server)?;
        let inventory_server_uri = optional_uri(server, "InventoryService", "InventoryServerURI")?;
        let asset_server_uri = optional_uri(server, "AssetService", "AssetServerURI")?;
        let avatar_server_uri = optional_uri(server, "AvatarService", "AvatarServerURI")?;
        let (library_enabled, library_name) = library_settings(server)?;
        let estate_owner = uuid(
            server,
            "Estates",
            "DefaultEstateOwnerUUID",
            Some(Uuid::nil()),
        )?;
        let (estate_ignore_minors, estate_ignore_anonymous) = estate_access_ignores(server)?;
        let allow_region_restart_from_client = allow_region_restart_from_client(server)?;
        let dwell_module = dwell_module_enabled(server);
        let lure_module = lure_module_enabled(server);
        let instant_message_module = instant_message_module_enabled(server);
        let prim_limits_module = prim_limits_module_enabled(server);
        let product_name = regions.get(name, "RegionType").unwrap_or("");
        if product_name.len() > 4096 {
            return Err(value(name, "RegionType", "exceeds 4096 bytes"));
        }
        // RegionSettings is not an INI section. The handshake owner stays the
        // INI estate owner. Admission may replace it from the estate tables.
        let staff_permissions = StaffPermissions::read(server)?;
        let propagate_permissions = match staff_permissions {
            // No module: `ScenePermissions.PropagatePermissions` finds no
            // handler and answers true.
            StaffPermissions::NoModule => true,
            // `PermissionsModule.PropagatePermissions` answers false while
            // server-side object permissions are off.
            StaffPermissions::Bypass => false,
            StaffPermissions::Enforce => permission_flag(server, "propagate_permissions", true)?,
        };
        // The GodController reads the god keys itself at every presence,
        // with or without a permissions module (`GodController.cs` 74–112),
        // so Ferroan reads them unconditionally; the module decides only the
        // admission handlers. Under `NoModule` the rights fold's manager
        // check answers true for every agent, because
        // `Scene.Permissions.IsEstateManager` finds no handler and returns
        // true (`Scene.Permissions.cs` 926–938); `StaffGate` models that.
        let (allow_grid_gods, region_owner_is_god, region_manager_is_god) =
            crate::staff::fold_god_flags(
                permission_flag(server, "allow_grid_gods", false)?,
                permission_flag(server, "region_owner_is_god", false)?,
                permission_flag(server, "region_manager_is_god", false)?,
                permission_flag(server, "force_grid_gods_only", false)?,
            );
        let (automatic_gods, implicit_gods) = (
            permission_flag(server, "automatic_gods", false)?,
            permission_flag(server, "implicit_gods", false)?,
        );
        let script_editors = ScriptEditors::read(server);
        let script_engine_choice = boolean_or(server, "Startup", "ScriptEngineChoice", true)?;
        let user_account_server_uri =
            optional_uri(server, "UserAccountService", "UserAccountServerURI")?;
        let user_management = UserManagementModule::read(server);
        // The pin's base connector throws on a missing section or on an absent
        // or empty URI (AuthenticationServicesConnector.cs 63-68 and 73-77),
        // and the module that loads it answers only the first itself: it logs
        // at 69 and returns at 70 with m_Enabled still false
        // (RemoteAuthenticationServiceConnector.cs 66-71), and delegates the
        // second at 75, where the base throws. Ferroan refuses neither, reading
        // the key through optional_uri like the region's other service URIs.
        let authentication_server_uri =
            optional_uri(server, "AuthenticationService", "AuthenticationServerURI")?;
        let grid_home = crate::names::GridHome::from_config(server, &server_uri);
        let mut handshake = HandshakeConfig::for_region(id);
        handshake.sim_name = name.to_owned();
        handshake.product_name = product_name.to_owned();
        handshake.estate_owner = estate_owner;
        let scales = scale_limits(server, regions, name)?;
        // GridInfo.cs 507 reads `economy` from ["Economy", "GridInfo"] through
        // Util.GetConfigVarFromSections (2135–2173): the sections are visited
        // in order and the later overwrites values already found, including an
        // explicitly empty one, so GridInfo's key wins and an absent key keeps
        // the earlier section's — the same read-the-later-section-first shape
        // the GenerateMaptiles guard above follows.
        let grid_economy_url = server
            .get("GridInfo", "economy")
            .or_else(|| server.get("Economy", "economy"))
            .map(str::to_owned);
        Ok(Self {
            id,
            name: name.to_owned(),
            region_view: RegionViewDistances::read(server)?,
            scope_id: uuid(regions, name, "ScopeID", Some(Uuid::nil()))?,
            location,
            size,
            udp_bind: SocketAddr::new(udp_ip, udp_port),
            http_bind: SocketAddr::new(http_ip, http_port),
            external_host: external_host.to_owned(),
            server_uri,
            grid_server_uri: grid_server_uri.to_owned(),
            presence_server_uri: presence_server_uri.to_owned(),
            grid_user_server_uri: grid_user_server_uri.to_owned(),
            control_plane: ControlPlaneAccess::from_config(server)?,
            estate_owner,
            estate_ignore_minors,
            estate_ignore_anonymous,
            allow_region_restart_from_client,
            dwell_module,
            lure_module,
            messaging: messaging_settings(server),
            instant_message_module,
            hypergrid_transfer: hypergrid_transfer(server),
            prim_limits_module,
            staff_permissions,
            propagate_permissions,
            script_editors_admins_only: script_editors_admins_only(server),
            script_creators_admins_only: script_creators_admins_only(server),
            allow_grid_gods,
            region_owner_is_god,
            region_manager_is_god,
            automatic_gods,
            implicit_gods,
            script_editors,
            script_engine_choice,
            user_account_server_uri,
            user_management,
            authentication_server_uri,
            groups: crate::groups::GroupsClient::from_config(server)?,
            hg_arrival: crate::hg_arrival::HgArrival::from_config(server)?,
            group_chat: crate::group_chat::Gate::from_config(server)?,
            alias: crate::alias::AliasClient::from_config(server)?,
            profiles: crate::profiles::ProfilesClient::from_config(server)?,
            friends: crate::friends::FriendsClient::from_config(server)?,
            generate_maptiles,
            map_image: crate::map_upload::MapImageService::from_config(server)?,
            experience: crate::experience::ExperienceClient::off(),
            grid_home,
            estate_store: estate_connection(server),
            estate_kind: estate_provider(server),
            handshake,
            circuit_timing: circuit_timing(server)?,
            circuit_throttle: circuit_throttle(server)?,
            environment_settings_cap: environment_settings_cap(server),
            login_connect_wait: login_connect_wait(server)?,
            fly_slow: boolean(server, "Startup", "enableflyslow")?,
            restart_shuts_down: boolean(server, "Startup", "InworldRestartShutsDown")?,
            skip_delay_on_empty_region: boolean(server, "Startup", "SkipDelayOnEmptyRegion")?,
            allow_god_functions: allow_god_functions(server)?,
            legacy_sit_offsets: boolean_or(server, "Startup", "LegacySitOffsets", true)?,
            backup: backup_policy(server)?,
            channel_version: concat!("Ferroan ", env!("CARGO_PKG_VERSION")).to_owned(),
            region_secret: Uuid::new_v4(),
            inventory_server_uri,
            asset_server_uri,
            avatar_server_uri,
            library_enabled,
            library_name,
            library_file: None,
            regions_dir: PathBuf::new(),
            cap_grants: crate::caps_policy::cap_grants(server)?,
            monitoring: monitoring_settings(server)?,
            remote_admin: remote_admin_settings(server)?,
            logs: ferroan_log::Settings::from_config(
                "ferroan-region",
                server,
                Some(name),
                Some(id),
            )
            .map_err(log_config_error)?,
            initial_terrain: ferroan_scene::InitialTerrain::from_name(
                server
                    .get("Terrain", "InitialTerrain")
                    .unwrap_or(ferroan_scene::DEFAULT_INITIAL_TERRAIN),
            ),
            prim_scale_limits: scales.clamp,
            physics_scale_limits: scales.physics,
            collidable_prims: boolean_or(server, "Startup", "collidable_prim", true)?,
            physical_prims: boolean_or(server, "Startup", "physical_prim", true)?,
            scene_commands_module: server.get("Modules", "Setup_SceneCommandsModule")
                != Some("disabled"),
            presence_module: setup_module_enabled(
                server.get("Modules", "Setup_PresenceModule"),
                PRESENCE_MODULE_CLASS,
            ),
            script_engines: script_engines(server)?,
            use_trash_on_delete: boolean_or(server, "Startup", "UseTrashOnDelete", true)?,
            linkset_prims: linkset_prims(server, regions, name)?,
            object_capacity: object_capacity(regions, name)?,
            money: money_config(server)?,
            simulator_features: simulator_features_config(server)?,
            estates: estates_config(server)?,
            grid_economy_url,
            agent_capacity: agent_capacity(regions, name)?,
            npc: npc_config(server)?,
            email: email_settings(server),
            // The pin reads `http_listener_port` inside the section-present
            // branch (UrlModule.cs 133) with a default of 9000, which is what
            // `port` above resolved.
            url: url_settings(server, http_port)?,
            attachments: attachments_config(server)?,
            // Both of the pin's inventory modules enable themselves only on
            // their own name (InventoryAccessModule.cs 82,
            // HGInventoryAccessModule.cs 87), and the Hypergrid one derives from
            // the basic one and runs its save through it (291), so the gate a
            // save reads admits either (Q857).
            inventory_access: matches!(
                server.get("Modules", "InventoryAccessModule"),
                Some("BasicInventoryAccessModule") | Some("HGInventoryAccessModule")
            ),
            world_map_module: world_map_module(server),
            land_management: land_management_config(server)?,
            ban_lines: ban_lines(server)?,
            bot_persistence: bot_persistence_config(server)?,
            object_store: object_store(server),
            udp_capture: server
                .get("ClientStack.LindenUDP", "CaptureFile")
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
            viewer_objects_cache: boolean_or(
                server,
                "ClientStack.LindenUDP",
                "SupportViewerObjectsCache",
                true,
            )?,
            prioritization_scheme: server
                .get("InterestManagement", "UpdatePrioritizationScheme")
                .map(str::to_owned),
            reprioritization_interval_ms: interest_f32(server, "ReprioritizationInterval", 5000.0)?,
            root_reprioritization_distance: interest_f32(
                server,
                "RootReprioritizationDistance",
                32.0,
            )?
            .max(32.0),
            sound_max_distance: sounds_max_distance(server)?,
            sound_enabled: sounds_module_enabled(server),
            objects_culling_by_distance: boolean_or(
                server,
                "InterestManagement",
                "ObjectsCullingByDistance",
                false,
            )?,
            support_viewer_objects_cache: boolean_or(
                server,
                "ClientStack.LindenUDP",
                "SupportViewerObjectsCache",
                true,
            )?,
            world_map: world_map_settings(server)?,
            server: server.clone(),
        })
    }

    pub fn handle(&self) -> u64 {
        (u64::from(self.location[0]) * 256) << 32 | (u64::from(self.location[1]) * 256)
    }

    /// CompleteMovement's initial zero-camera/zero-velocity fallback.
    /// `position` is the login start, or the terrain-lifted start when the
    /// caller has a heightmap. Land packets are attached by the dispatcher.
    pub fn arrival(&self, position: [f32; 3]) -> ferroan_client::ArrivalConfig {
        ferroan_client::ArrivalConfig {
            position,
            look_at: [0.99, 0.042, 0.0],
            region_handle: self.handle(),
            channel_version: self.channel_version.clone(),
            land: Vec::new(),
            overlay: Vec::new(),
            // `serve_agent` overwrites this from the accepted login.
            teleport_flags: 0,
            crossing_flags: 0,
            // `serve_agent` overwrites this from the grid's active membership
            // once it has resolved the agent's memberships (Q762).
            active_group: Uuid::nil(),
            avatar: None,
            teleport: None,
            source_hop: None,
            return_slot: None,
            // `serve_agent` arms the region's movement listener from the
            // Hypergrid arrival wiring when the connector is configured.
            movement: None,
            updates: None,
            bake: None,
        }
    }
}

/// True when the ini names a scheme other than the one this region computes.
///
/// An absent key does not warn. C# falls back when the name is missing or
/// unrecognized. A name that is set, including `SimpleAngularDistance`, is
/// still `BestAvatarResponsiveness` here until that scheme is queued.
pub fn prioritization_scheme_differs(scheme: Option<&str>) -> bool {
    scheme.is_some_and(|value| {
        !value
            .trim()
            .eq_ignore_ascii_case("BestAvatarResponsiveness")
    })
}

/// The full type name `PluginRegistration.cs` 60 registers `PresenceModule`
/// under, and the string `CheckModuleEnabled` 279 compares a selector's class
/// part against. The pin declares one class of that simple name
/// (`Source/OpenSim.Region.CoreModules/Avatar/InstantMessage/PresenceModule.cs`
/// 39), so this is the only spelling that matches.
const PRESENCE_MODULE_CLASS: &str =
    "OpenSim.Region.CoreModules.Avatar.InstantMessage.PresenceModule";

/// The full type names [`caps_policy`](crate::caps_policy) compares the two
/// build-window module selectors against: `PluginRegistration.cs` 39 and 50 in
/// `Source/OpenSim.Region.ClientStack.LindenCaps` register the ids
/// `BunchOfCapsModule` and `MeshUploadFlagModule`, whose `PluginDescriptor`
/// types are the two classes below, and `CheckModuleEnabled` 279 compares a
/// selector's class part against `node.Type.ToString()`, which for a plain
/// class is its namespace-qualified name. Each declares one class of its simple
/// name (`BunchOfCaps/BunchOfCapsModule.cs` 36 and 61,
/// `MeshUploadFlagModule.cs` 39 and 44), so these are the only spellings that
/// match. Q919.
pub(crate) const BUNCH_OF_CAPS_MODULE_CLASS: &str =
    "OpenSim.Region.ClientStack.LindenCaps.BunchOfCapsModule";
pub(crate) const MESH_UPLOAD_FLAG_MODULE_CLASS: &str =
    "OpenSim.Region.ClientStack.LindenCaps.MeshUploadFlagModule";

/// Whether `[Modules] Setup_<id>` loads the module it names, answered as
/// `RegionModulesControllerPlugin.cs`'s `CheckModuleEnabled` (256-284) answers
/// it for every region module the plugin discovered, a shared module included.
///
/// An absent key takes `GetString`'s empty default at 259-260 and loads the
/// module, and so does a key present and empty (263). The one word `disabled`,
/// compared ordinally, unloads it (267). Any other value is `[port/][class]`
/// split at the first slash (271-277), where an empty class loads the module and
/// a class that is not the module's own full type name unloads it (278-280). The
/// comparison is the pin's string `==`: exact and case-sensitive.
///
/// `value` is what [`Config::get`] answers, which is the text Nini delivers —
/// `ferroan-config`'s parser skips leading whitespace, trims trailing
/// whitespace and strips the quotes — so nothing is trimmed here.
///
/// Q862's review of 27 December 2026 found the presence gate reading only the
/// one word, which loaded a handler the pin leaves unregistered for `Disabled`
/// and for a class that is not the module's. Every other `Setup_` read in this
/// crate still reads only the word, the review naming this one setting alone;
/// [Q862](../../../docs/found/Q862.md) records that.
///
/// `pub(crate)` because Q919's fifth finding found the same gap in the two
/// build-window module selectors, which
/// [`caps_policy`](crate::caps_policy) reads through this rule and through
/// [`BUNCH_OF_CAPS_MODULE_CLASS`] and [`MESH_UPLOAD_FLAG_MODULE_CLASS`] rather
/// than through a second spelling of it. The remaining word-only reads —
/// `scene_commands_module` at 1279 above — are settings no review has named.
pub(crate) fn setup_module_enabled(value: Option<&str>, module_class: &str) -> bool {
    match value {
        // 263: an absent key answers the empty default, and a key present and
        // empty leaves `moduleString` empty. Both load the module.
        None | Some("") => true,
        // 267: the one word, compared ordinally. `Disabled` is not it and falls
        // through to the class branch below, which refuses it as a class that
        // is not the module's.
        Some("disabled") => false,
        Some(value) => {
            // 271-277: the class after the first slash, or the whole value when
            // there is none. C#'s `Split('/', 2)` leaves its second part holding
            // every later slash, and `split_once`'s rest does the same.
            let class = value.split_once('/').map_or(value, |(_, class)| class);
            // 278-280: an empty class loads the module, and so does the module's
            // own full type name; anything else does not.
            class.is_empty() || class == module_class
        }
    }
}

fn login_connect_wait(server: &Config) -> Result<std::time::Duration, RegionConfigError> {
    let seconds = server
        .get("Startup", "LoginConnectWaitSeconds")
        .unwrap_or("120")
        .trim()
        .parse::<i32>()
        .map_err(|_| {
            value(
                "Startup",
                "LoginConnectWaitSeconds",
                "expected signed 32-bit seconds",
            )
        })?;
    Ok(std::time::Duration::from_secs(seconds.max(0) as u64))
}

fn load_regions(directory: &Path) -> Result<Config, RegionConfigError> {
    const MAX_DIRECTORY_ENTRIES: usize = 4096;
    const MAX_INI_FILES: usize = 256;
    const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024;
    let failure = |error: std::io::Error| ferroan_config::ConfigError::Io {
        path: directory.display().to_string(),
        message: error.to_string(),
    };
    let entries = std::fs::read_dir(directory).map_err(failure)?;
    let mut paths = Vec::new();
    for (index, entry) in entries.enumerate() {
        if index >= MAX_DIRECTORY_ENTRIES {
            return Err(ferroan_config::ConfigError::Limit {
                what: "region directory entries",
            }
            .into());
        }
        let entry = entry.map_err(failure)?;
        if entry.file_type().map_err(failure)?.is_dir() {
            continue;
        }
        let path = entry.path();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        let matches = |expected: &str| {
            if cfg!(windows) {
                extension.eq_ignore_ascii_case(expected)
            } else {
                extension == expected
            }
        };
        if matches("xml") {
            return Err(RegionConfigError::XmlRegions);
        }
        if matches("ini") {
            if paths.len() >= MAX_INI_FILES {
                return Err(ferroan_config::ConfigError::Limit {
                    what: "region INI file count",
                }
                .into());
            }
            paths.push(path);
        }
    }
    paths.sort();
    let mut selected = None;
    let mut total_bytes = 0u64;
    for path in paths {
        total_bytes = total_bytes.saturating_add(std::fs::metadata(&path).map_err(failure)?.len());
        if total_bytes > MAX_TOTAL_BYTES {
            return Err(ferroan_config::ConfigError::Limit {
                what: "region INI total bytes",
            }
            .into());
        }
        let config = Config::parse_file(&path)?;
        // Each section in each file creates a region in C#. Do not merge files:
        // identical section names in two files still represent two regions.
        let count = config.section_names().count();
        if count > 1 || (count == 1 && selected.is_some()) {
            return Err(RegionConfigError::RegionCount);
        }
        if count == 1 {
            selected = Some(config);
        }
    }
    selected.ok_or(RegionConfigError::RegionCount)
}

fn reject_unsupported_auth(config: &Config) -> Result<(), RegionConfigError> {
    // ServiceAuth.Create uses Network first and the service section last.
    // At the pin, None, none, an empty value and TrustedGridAuthentication add
    // no Authorization header (TrustedGrid's signer is null). This region
    // accepts those four and does not implement signing. BasicHttpAuthentication
    // adds credentials, and any other value is refused: C#'s default branch
    // accepts unknown names, which this row does not ask for.
    for section in [
        "Network",
        "GridService",
        "PresenceService",
        "GridUserService",
        "InventoryService",
        "AssetService",
    ] {
        let setting = config
            .get(section, "AuthType")
            .or_else(|| config.get("Network", "AuthType"))
            .unwrap_or("None");
        if !matches!(setting, "None" | "none" | "" | "TrustedGridAuthentication") {
            return Err(value(
                section,
                "AuthType",
                "only None, none, an empty value, or TrustedGridAuthentication is supported by this region",
            ));
        }
    }
    Ok(())
}

fn log_config_error(error: ferroan_log::LogError) -> RegionConfigError {
    match error {
        ferroan_log::LogError::Format => {
            value("Monitoring", "LogFormat", "must be json, plain or text")
        }
        ferroan_log::LogError::Endpoint => value(
            "Monitoring",
            "OtlpEndpoint",
            "must be an http URL without credentials",
        ),
        ferroan_log::LogError::Host => value(
            "Monitoring",
            "OtlpEndpoint",
            "host is longer than 253 bytes (otlp.host-bytes)",
        ),
        ferroan_log::LogError::Size => value(
            "Monitoring",
            "OtlpEndpoint",
            "is longer than 2048 bytes (otlp.endpoint-bytes)",
        ),
        ferroan_log::LogError::Lookup => value(
            "Monitoring",
            "OtlpEndpoint",
            "host lookup timed out (otlp.dns)",
        ),
        ferroan_log::LogError::Busy => value(
            "Monitoring",
            "OtlpEndpoint",
            "host lookup is already running (otlp.lookups)",
        ),
        ferroan_log::LogError::Origin => value(
            "Network",
            "ConsoleAllowedOrigin",
            "is not a valid header value",
        ),
        ferroan_log::LogError::Directory(_)
        | ferroan_log::LogError::Export(_)
        | ferroan_log::LogError::AlreadyInstalled => {
            value("Monitoring", "OtlpEndpoint", "could not be applied")
        }
    }
}

pub(crate) fn value(section: &str, key: &'static str, reason: &'static str) -> RegionConfigError {
    RegionConfigError::Value {
        section: section.to_owned(),
        key,
        reason,
    }
}

fn required<'a>(
    config: &'a Config,
    section: &str,
    key: &'static str,
) -> Result<&'a str, RegionConfigError> {
    config
        .get(section, key)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| value(section, key, "is required"))
}

fn circuit_timing(config: &Config) -> Result<CircuitTiming, RegionConfigError> {
    const SECTION: &str = "ClientStack.LindenUDP";
    let rto = |key, fallback| -> Result<Duration, RegionConfigError> {
        let milliseconds = number(config, SECTION, key, "0")?;
        if milliseconds > i32::MAX as u32 {
            ferroan_diag::refuse(
                TIMER_MILLISECONDS,
                Kind::Hard,
                i32::MAX as u64,
                u64::from(milliseconds),
                key,
            );
            return Err(value(
                SECTION,
                key,
                "must fit a positive signed millisecond timer",
            ));
        }
        // LLUDPClient treats zero as "use the default", not an immediate retry.
        Ok(Duration::from_millis(u64::from(if milliseconds == 0 {
            fallback
        } else {
            milliseconds
        })))
    };
    let silence = |key, fallback| -> Result<Duration, RegionConfigError> {
        let seconds = number(config, SECTION, key, fallback)?;
        // C# multiplies GetInt by 1000. Refuse nonpositive/overflowing timers
        // rather than accepting a disabled or wrapped inactivity bound.
        if seconds == 0 || seconds > i32::MAX as u32 / 1000 {
            ferroan_diag::refuse(
                TIMER_SECONDS,
                Kind::Hard,
                (i32::MAX as u32 / 1000) as u64,
                u64::from(seconds),
                key,
            );
            return Err(value(
                SECTION,
                key,
                "must be positive seconds fitting a signed millisecond timer",
            ));
        }
        Ok(Duration::from_secs(u64::from(seconds)))
    };
    Ok(CircuitTiming {
        default_rto: rto("DefaultRTO", 1000)?,
        max_rto: rto("MaxRTO", 3000)?,
        ack_timeout: silence("AckTimeout", "60")?,
        paused_ack_timeout: silence("PausedAckTimeout", "300")?,
    })
}

/// `ThrottleRates.cs` lines 82-86 and `LLUDPServer.cs` lines 414 and 455.
fn circuit_throttle(config: &Config) -> Result<CircuitThrottle, RegionConfigError> {
    const SECTION: &str = "ClientStack.LindenUDP";
    if !config.section_names().any(|name| name == SECTION) {
        // Without the section C# reads neither key and the scene bucket is 0.
        return Ok(CircuitThrottle {
            client_max_bps: CLIENT_MAX_BPS,
            scene_max_bps: 0,
        });
    }
    // ThrottleRates reads the client cap inside a try. A value that is not an
    // integer throws and leaves the default; a parsed value is clamped.
    let client_max_bps = match config.get(SECTION, "client_throttle_max_bps") {
        None => CLIENT_MAX_BPS,
        Some(text) => match csharp_int(text) {
            Some(rate) => rate.clamp(*CLIENT_MAX_BPS_RANGE.start(), *CLIENT_MAX_BPS_RANGE.end()),
            None => CLIENT_MAX_BPS,
        },
    };
    // LLUDPServer reads the scene cap with no try, so a bad value stops startup.
    let scene_max_bps = match config.get(SECTION, "scene_throttle_max_bps") {
        None => SCENE_MAX_BPS,
        Some(text) => csharp_int(text).ok_or_else(|| {
            value(
                SECTION,
                "scene_throttle_max_bps",
                "expected a signed 32-bit integer",
            )
        })?,
    };
    Ok(CircuitThrottle {
        client_max_bps,
        scene_max_bps,
    })
}

/// `[ClientStack.LindenCaps]` `Cap_EnvironmentSettings`, the gate
/// `EnvironmentModule.Initialise` (76-92) reads: `None` without the section —
/// the pin's `source.Configs[...]` answers null and the module returns with
/// no log line — and otherwise the key's value, `""` without the key, the
/// `GetString` default at 83. The section name is case-sensitive here as
/// everywhere in this reader; the shipped `RegionServerDefaults.ini` 926
/// carries the section with the key set to `localhost`.
fn environment_settings_cap(config: &Config) -> Option<String> {
    const SECTION: &str = "ClientStack.LindenCaps";
    if !config.section_names().any(|name| name == SECTION) {
        return None;
    }
    Some(
        config
            .get(SECTION, "Cap_EnvironmentSettings")
            .unwrap_or("")
            .to_owned(),
    )
}

/// `RegionInfo` reads `MaxPrims` from the region section. Absent keeps 15,000.
/// `GetInt` throws when the text is not a signed 32-bit integer.
fn object_capacity(regions: &Config, name: &str) -> Result<i32, RegionConfigError> {
    match regions.get(name, "MaxPrims") {
        None => Ok(15_000),
        Some(text) => csharp_int(text)
            .ok_or_else(|| value(name, "MaxPrims", "expected a signed 32-bit integer")),
    }
}

/// `RegionInfo.AgentCapacity` reads `MaxAgents` from the same region section,
/// two lines below `MaxPrims` (`RegionInfo.cs` 677 and 698). Absent keeps 100.
/// `JoltConfig.cs` 419 names both as region-section keys.
fn agent_capacity(regions: &Config, name: &str) -> Result<i32, RegionConfigError> {
    match regions.get(name, "MaxAgents") {
        None => Ok(100),
        Some(text) => csharp_int(text)
            .ok_or_else(|| value(name, "MaxAgents", "expected a signed 32-bit integer")),
    }
}

/// Nini `GetInt` over the text `ferroan-config`'s parser stored. The parser
/// trims the value's leading ASCII and trailing Unicode white space as Nini's
/// parser does, and [`ferroan_services::parse_i32`] is the pinned runtime's
/// own integer rule over the stored text: the six whitespace characters .NET
/// allows at either end, NULs trailing them, an optional sign and ASCII
/// digits, and nothing else. The probe in `docs/found/Q460.md` ran the pin's
/// `GetInt` end to end over the pin's own `nini-core.dll` under .NET 10.0.15,
/// and the pin's answers for the twenty recorded spellings are in
/// `fixtures/friends/dotnet-parse.json`: `"23\0"` answers 23, while a leading
/// or interior NUL, a leading U+00A0 or U+2000, an empty value, `3.5` and
/// `2147483648` throw — the last as its `OverflowException`, which `None`
/// stands for here, as every site answers a throw with its own refusal or
/// default.
fn csharp_int(text: &str) -> Option<i32> {
    ferroan_services::parse_i32(text)
}

/// `WorldMapModule.Initialise` (138–154) at Pin10: the four keys the module
/// reads, over the section list `new string[] { "Map", "Startup" }`.
///
/// `Util.GetConfigVarFromSections` (Util.cs 2154–2174) walks that list in order
/// and lets each later section overwrite the value an earlier one found, so
/// `Startup` wins over `Map` for every key. A section the configuration does not
/// carry is skipped (`config.Configs[section]` is null and the loop continues),
/// and a section that carries no key leaves the value the earlier section found,
/// or the default when neither does. An explicitly empty value in `Startup` is a
/// value it carries, so it overwrites `Map`'s and is then read as the empty
/// string, which Nini refuses.
///
/// The overwrite happens inside the loop, so every section that carries the key
/// has its value read before the next one replaces it: a refused value in `Map`
/// throws before `Startup`'s good one is reached, and the two readers below
/// visit both sections for that reason rather than stopping at the first that
/// carries the key. The four keys are read in the order `Initialise` reads them
/// — the timeout at 146, then the three flags at 148–153 — so the first refusal
/// is the one the pin's throw would have been.
///
/// The shipped region merges `RegionServerDefaults.ini`, whose `[Map]` section
/// (495–546) carries `WorldMapModule` at 503 and `BlacklistTimeout = 600` at
/// 511, both commented out, and carries the three export and local-asset keys
/// nowhere at all: over the whole pin those three names appear only in
/// `WorldMapModule` (149, 151, 153) and `HGWorldMapModule` (75, 77, 79) and in
/// no ini file. A stock region therefore reads 600 seconds times 1000 and the
/// three field initials at 93–95, and an operator sets the three flags in their
/// own region config or leaves them false. `docs/found/Q646.md` records that.
///
/// A value that is not `true`/`false`, or not a signed 32-bit integer, stops
/// startup, as Nini's `GetBoolean` throwing `ArgumentException` and `GetInt`
/// throwing `FormatException` out of `Initialise` does. Nothing catches that
/// throw on the way out (`RegionModulesControllerPlugin.cs` 401,
/// `OpenSimBase.cs` 457, `LoadRegionsPlugin.cs` 131), so at the pin the region
/// does not start; Ferroan refuses the same start with a structured error.
fn world_map_settings(
    server: &Config,
) -> Result<crate::world_map::WorldMapSettings, RegionConfigError> {
    let seconds = map_int(server, "BlacklistTimeout", 10 * 60)?;
    Ok(crate::world_map::WorldMapSettings {
        // 147: `expireBlackListTime *= 1000` on an `int` field (88), so a
        // configured value past 2,147,483 seconds wraps there under C#'s
        // unchecked default. The wrap is reproduced, not refused.
        blacklist_timeout_ms: seconds.wrapping_mul(1000),
        export_map_add_scale: map_bool(server, "ExportMapAddScale", false)?,
        export_map_add_region_name: map_bool(server, "ExportMapAddRegionName", false)?,
        local_v1_map_assets: map_bool(server, "LocalV1MapAssets", false)?,
    })
}

/// `GetConfigVarFromSections`' section list (Util.cs 2154-2174), in the order
/// the walk visits it. `Startup` is the later section and its value wins, but
/// the loop reassigns its accumulator inside the iteration, so a section that
/// carries the key has its value **read** before the next one overwrites it: a
/// refused value in `Map` throws even where `Startup` carries a good one. Both
/// sections are therefore visited here, in the same order, and a refusal in
/// either stops the start. `allow_god_functions` above makes the same point
/// about C#'s eager arguments for one key over two sections.
const MAP_SECTIONS: [&str; 2] = ["Map", "Startup"];

/// Nini `GetBoolean` over one key of [`MAP_SECTIONS`]: a section that does not
/// carry the key leaves the value found so far, the two words read case
/// insensitively and surrounded by white space, and anything else is the throw.
fn map_bool(server: &Config, key: &'static str, default: bool) -> Result<bool, RegionConfigError> {
    let mut found = default;
    for section in MAP_SECTIONS {
        let Some(text) = server.get(section, key) else {
            continue;
        };
        found = match text.trim().to_ascii_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => return Err(value(section, key, "expected true or false")),
        };
    }
    Ok(found)
}

/// Nini `GetInt` over one key of [`MAP_SECTIONS`]: a section that does not carry
/// the key leaves the value found so far, and anything `Convert.ToInt32` refuses
/// is the throw. The walk is the same eager one [`map_bool`] makes.
fn map_int(server: &Config, key: &'static str, default: i32) -> Result<i32, RegionConfigError> {
    let mut found = default;
    for section in MAP_SECTIONS {
        let Some(text) = server.get(section, key) else {
            continue;
        };
        found = csharp_int(text)
            .ok_or_else(|| value(section, key, "expected a signed 32-bit integer"))?;
    }
    Ok(found)
}

/// `[Economy]`: `SampleMoneyModule.ReadConfigAndPopulate` (248–284) at Pin10.
///
/// The module name is read from `economymodule`, then `EconomyModule` — Nini's
/// keys and section names are case-sensitive, and the pin tries both
/// spellings (254–256). An empty or missing name leaves the shipped module
/// enabled; any other name, `None` included, disables it and returns before
/// the price reads (258–263), so a disabled module's prices are the pin's
/// field initials (86–101) and nothing ever reads them: the module registers
/// nothing and sends no economy packet and no balance reply.
///
/// The shipped region merges the master `RegionServerDefaults.ini`
/// (`ConfigurationLoader.cs` 82), whose `[Economy]` section (2384–2402) exists
/// with every key commented out, so the `GetInt`/`GetFloat`/`GetBoolean`
/// defaults apply: `PriceUpload` 0 (274), `PriceGroupCreate` −1 (282),
/// `PricePublicObjectDecay` 4 (270), `SellEnabled` true (283). Ferroan's code
/// defaults are those shipped values. The pin's other field-initial path —
/// the section entirely absent, which leaves `PricePublicObjectDecay` at its
/// field initial 0 (95, not 4) — needs a replaced `inimaster`, which Ferroan
/// has no equivalent of, so it is not modelled (docs/found/Q614.md).
///
/// A value that is not an integer, a float, or `true`/`false` stops startup,
/// as the pin's `GetInt`/`GetFloat` throwing `FormatException` and
/// `GetBoolean` throwing `ArgumentException` out of `Initialise` does.
fn money_config(
    server: &Config,
) -> Result<ferroan_scene::money::MoneyModuleConfig, RegionConfigError> {
    let mut config = ferroan_scene::money::MoneyModuleConfig::default();
    let mut name = server.get("Economy", "economymodule").unwrap_or("");
    if name.is_empty() {
        name = server.get("Economy", "EconomyModule").unwrap_or("");
    }
    if !name.is_empty() && name != ferroan_scene::money::NAME {
        config.enabled = false;
        return Ok(config);
    }
    // The pin's read order (268–283); any bad value stops startup, so the
    // order only decides which one is named.
    config.price_energy_unit = economy_int(server, "PriceEnergyUnit", 0)?;
    config.price_object_claim = economy_int(server, "PriceObjectClaim", 0)?;
    config.price_public_object_decay = economy_int(server, "PricePublicObjectDecay", 4)?;
    config.price_public_object_delete = economy_int(server, "PricePublicObjectDelete", 0)?;
    config.price_parcel_claim = economy_int(server, "PriceParcelClaim", 0)?;
    config.price_parcel_claim_factor = economy_float(server, "PriceParcelClaimFactor", 1.0)?;
    config.price_upload = economy_int(server, "PriceUpload", 0)?;
    config.price_rent_light = economy_int(server, "PriceRentLight", 0)?;
    config.teleport_min_price = economy_int(server, "TeleportMinPrice", 0)?;
    config.teleport_price_exponent = economy_float(server, "TeleportPriceExponent", 2.0)?;
    config.energy_efficiency = economy_float(server, "EnergyEfficiency", 1.0)?;
    config.price_object_rent = economy_float(server, "PriceObjectRent", 0.0)?;
    config.price_object_scale_factor = economy_float(server, "PriceObjectScaleFactor", 10.0)?;
    config.price_parcel_rent = economy_int(server, "PriceParcelRent", 0)?;
    config.price_group_create = economy_int(server, "PriceGroupCreate", -1)?;
    config.sell_enabled = boolean_or(server, "Economy", "SellEnabled", true)?;
    Ok(config)
}

/// `[SimulatorFeatures]`, as `SimulatorFeaturesModule.Initialise` reads it at
/// Pin10 `7dbaf74dd6` (`SimulatorFeaturesModule.cs` 78–89, Q918). The section
/// absent leaves both fields on the pin's initialisers (67 and 69), which is
/// what the shipped region does: the only `SimulatorFeatures` the resolved
/// shipped config carries is the `[ClientStack.LindenCaps]` key
/// `Cap_SimulatorFeatures`, set to the empty string, and that key has no reader
/// anywhere in the pin's source (Q918).
///
/// The pin's own guard is `if (config != null)`, so a section that is present
/// but empty answers the field initialisers too, and [`boolean_or`] gives the
/// same answer for a key that is not there. `ScriptSyntax` (84) is not read;
/// the field's own doc says why.
fn simulator_features_config(
    server: &Config,
) -> Result<ferroan_scene::features::SimulatorFeaturesConfig, RegionConfigError> {
    Ok(ferroan_scene::features::SimulatorFeaturesConfig {
        export_supported: boolean_or(server, "SimulatorFeatures", "ExportSupported", false)?,
    })
}

/// `[Estates]`, as `EstateModule.Initialise` reads it at Pin10
/// `7dbaf74dd6` (`EstateModule.cs` 67–96, Q663). The section absent leaves
/// the module on with the defaults the pin's field initialisers carry (83–86)
/// — Ferroan's are the on verdict, port 0 (the region's own HTTP port, 69 and
/// 90–91) and no token, because the published default the pin falls back to
/// (51) is not shipped (section 5 question 16 of
/// [PHASE5-LAND-ESTATES-GROUPS.md](../../../docs/plans/PHASE5-LAND-ESTATES-GROUPS.md),
/// decided 10 December 2026). The section present: the handler name decides
/// (74–77) and a name that is not `"EstateModule"` returns before the `Port`
/// and `Token` reads, so a disabled section is not validated here either —
/// the same shape [`remote_admin_settings`] gives a disabled `[RemoteAdmin]`.
/// Nini's `GetString` answers the stored value for a key that is present but
/// empty and the default for one that is absent (measured on the pin's own
/// Nini 0.9.2.16), so an empty `EstateCommunicationsHandler` names no module
/// and turns the handler off, and an empty `Token` is `Some("")`.
fn estates_config(server: &Config) -> Result<EstatesSettings, RegionConfigError> {
    let name = server
        .get("Estates", "EstateCommunicationsHandler")
        .unwrap_or(crate::estate::ESTATE_MODULE_NAME);
    if name != crate::estate::ESTATE_MODULE_NAME {
        return Ok(EstatesSettings {
            enabled: false,
            port: 0,
            token: None,
        });
    }
    // The pin's read order (79, 81); `GetInt` throws on any text that is not
    // a signed 32-bit integer — an empty value included (measured) — which
    // stops startup here as [`RegionConfigError`], as it does the pin's
    // `Initialise`.
    let port = match server.get("Estates", "Port") {
        None => 0,
        Some(text) => csharp_int(text)
            .ok_or_else(|| value("Estates", "Port", "expected a signed 32-bit integer"))?,
    };
    let token = server.get("Estates", "Token").map(str::to_owned);
    Ok(EstatesSettings {
        enabled: true,
        port,
        token,
    })
}

/// Nini `GetInt` over `[Economy]`: absent keeps `default`; the pin's
/// `Convert.ToInt32` throws on text that is not an integer, which stops
/// startup here as [`RegionConfigError`].
fn economy_int(config: &Config, key: &'static str, default: i32) -> Result<i32, RegionConfigError> {
    match config.get("Economy", key) {
        None => Ok(default),
        Some(text) => csharp_int(text)
            .ok_or_else(|| value("Economy", key, "expected a signed 32-bit integer")),
    }
}

/// Nini `GetFloat` over `[Economy]`: absent keeps `default`. The pin's
/// `Convert.ToSingle` accepts `NaN`, `Infinity` and an overflowing magnitude
/// (it returns infinity, not an error), so this filters nothing beyond the
/// parse itself.
fn economy_float(
    config: &Config,
    key: &'static str,
    default: f32,
) -> Result<f32, RegionConfigError> {
    match config.get("Economy", key) {
        None => Ok(default),
        Some(text) => text
            .trim()
            .parse::<f32>()
            .ok()
            .ok_or_else(|| value("Economy", key, "expected a number")),
    }
}

/// `[NPC]`: `NPCModule.Initialise` (54–76) at Pin10, and the same test
/// `BotManager.Initialise` takes before it starts its navigation poll
/// (`BotManager.cs` 184–197).
///
/// The module is enabled only when the section exists and `Enabled` is true,
/// and that key defaults to true (58). A missing `[NPC]` leaves both modules
/// off; the shipped section — every key commented,
/// `RegionServerDefaults.ini` 2829–2850 — leaves both on with the Nini
/// defaults. The four option flags and the cap are read only inside
/// `if (Enabled)` (60–75), so a disabled module keeps `NPCOptionsFlags.None`
/// (59) and the cap field's initial 40 (48) whatever the section sets; the
/// oracle's `disabled-keeps-initial-cap` variant records that. Nini's section
/// and key names are case-sensitive, so a lowercase `enabled` or flag key
/// misses its read (`lower-key-miss`, `lower-flag-miss`) and a section spelled
/// `[npc]` is not the one `Configs["NPC"]` finds: `section-lower-miss` records
/// `enabled false` for it, so the exact-case test at the section is recorded
/// too and not only at the keys.
///
/// A value that is not `true`/`false`, or not a signed 32-bit integer, stops
/// startup, as Nini's `GetBoolean` throwing `ArgumentException` and `GetInt`
/// throwing `FormatException` — or `OverflowException` past the i32 range —
/// out of `Initialise` does. The oracle records both throw types; Ferroan
/// names one reason for either and neither changes the outcome.
fn npc_config(server: &Config) -> Result<ferroan_scene::npc::NpcModuleConfig, RegionConfigError> {
    if !server.section_names().any(|name| name == "NPC") {
        return Ok(ferroan_scene::npc::NpcModuleConfig::disabled());
    }
    let mut config = ferroan_scene::npc::NpcModuleConfig::disabled();
    config.enabled = boolean_or(server, "NPC", "Enabled", true)?;
    if config.enabled {
        config.allow_not_owned = boolean_or(server, "NPC", "AllowNotOwned", true)?;
        config.allow_sense_as_avatar = boolean_or(server, "NPC", "AllowSenseAsAvatar", true)?;
        config.allow_clone_other_avatars =
            boolean_or(server, "NPC", "AllowCloneOtherAvatars", true)?;
        config.no_npc_group = boolean_or(server, "NPC", "NoNPCGroup", true)?;
        config.max_npcs_per_scene = npc_int(server)?;
    }
    Ok(config)
}

/// The level a line `EmailModule.Initialise` wrote carries (Q370b). `Initialise`
/// writes `Error` and `Warning` only, and the fixture's own filter keeps those
/// two words, so the level is part of what the recording compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmailLogLevel {
    Warning,
    Error,
}

impl EmailLogLevel {
    /// The word the pin's logger prefixes the line with.
    fn label(self) -> &'static str {
        match self {
            Self::Warning => "Warning",
            Self::Error => "Error",
        }
    }
}

/// One line `EmailModule.Initialise` wrote (Q370b, P4.F3.6b).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmailLog {
    pub level: EmailLogLevel,
    /// The message with its `[EMAIL]: ` prefix, spelled the way the pin's
    /// `FormattedLogValues` spells it: a null argument reads `(null)`, which is
    /// why an absent `SMTP_SERVER_HOSTNAME` ends that line there.
    pub text: String,
}

impl EmailLog {
    fn warning(text: impl Into<String>) -> Self {
        Self {
            level: EmailLogLevel::Warning,
            text: text.into(),
        }
    }

    fn error(text: impl Into<String>) -> Self {
        Self {
            level: EmailLogLevel::Error,
            text: text.into(),
        }
    }

    /// `"{level} {text}"`, the shape `fixtures/email-config/observations.json`
    /// records.
    pub fn line(&self) -> String {
        format!("{} {}", self.level.label(), self.text)
    }
}

/// The `[SMTP]` section as `EmailModule.Initialise` reads it (Q370b,
/// P4.F3.6b), at Pin10 `7dbaf74dd6` (`EmailModule.cs` 113-214).
///
/// Nothing here stops the start. The pin logs and returns from `Initialise`,
/// leaving `m_Enabled` false, and this does the same: [`EmailSettings::config`]
/// carries `enabled false` and [`Self::logs`] the lines the pin wrote, in order.
///
/// The read is in two halves because the pin's DNS gate is one.
/// [`email_settings`] runs 115-161 and stops with [`Self::pending`] set;
/// [`settle_email_host`] resolves that host and, when it resolves, runs
/// 163-195. A host the grammar refuses, or that nothing resolves, logs the
/// gate's own line and leaves everything the gate guards at its field initial,
/// which is what the fixture's `early-return-sets-no-mask` records.
#[derive(Clone)]
pub struct EmailSettings {
    /// The in-memory port's own settings (Q332), which is what
    /// [`crate::email::EmailModule::new`] takes.
    pub config: EmailConfig,
    /// What the egress transport speaks to.
    pub transport: SmtpSettings,
    /// The host `new OSHHTPHost(SMTP_SERVER_HOSTNAME, true)` would resolve, or
    /// `None` once [`settle_email_host`] has taken it or the gate already
    /// refused.
    pub pending: Option<String>,
    /// `SMTP_SERVER_HOSTNAME` as the pin's field holds it (61 and 155): `None`
    /// for the field's own null, which is what an absent key leaves, and
    /// `Some` for the stored text, empty included. [`Self::transport`] carries
    /// the same text as the `String` a connect needs; this keeps the two the
    /// pin keeps apart, and a gate that refused never reads it.
    pub smtp_server_hostname: Option<String>,
    /// The `[SMTP]` text the reads the gate guards need, held because
    /// [`RegionConfig::from_configs`] is synchronous and the resolution is not.
    /// The pin reads the same `IConfig` after the gate; this is those values,
    /// and a gate that refused never reads them. The section's size is bounded
    /// where it is parsed, by `config.ini-bytes` and `config.expand-bytes`.
    pub pending_read: std::collections::BTreeMap<String, String>,
    /// The lines `Initialise` wrote, in order.
    pub logs: Vec<EmailLog>,
    /// `m_mailParseOptions` was built (140-143). Ferroan has one mailbox parser
    /// and it is strict, so this records whether `Initialise` reached the line
    /// that installs the pin's; the fixture's `parseOptions` reads `strict`
    /// exactly where this is true.
    pub parse_options: bool,
    /// `m_checkSpecName` (146), which is computed from `internal_object_host`
    /// rather than read. [`crate::email::EmailModule::new`] derives the same
    /// value; this records that the computation ran.
    pub check_spec_name: bool,
    /// `m_SMTP_SslPolicyErrorsMask` as the pin leaves it (179-186), `None` when
    /// the certificate block never ran. [`SmtpSettings::verify_chain`] and
    /// [`SmtpSettings::verify_names`] are the two flags it is made from.
    pub ssl_policy_mask: Option<i32>,
    /// Whether `SMTP_SERVER_PASSWORD` was set at all. Nini answers the stored
    /// text for a key that is present and empty and null for one that is absent,
    /// so this is not [`SmtpSettings::password`]'s emptiness. The password
    /// itself is never logged, never in an error and never in a Debug output.
    pub password_set: bool,
}

impl EmailSettings {
    /// The state a module whose `Initialise` never ran carries: the pin's field
    /// initialisers (59-105).
    fn initial() -> Self {
        Self {
            config: EmailConfig {
                enabled: false,
                host_name: String::new(),
                inter_object_host: "lsl.opensim.local".to_owned(),
                external_objects: true,
                smtp: true,
                owner_per_hour: 500,
                prim_per_hour: 50,
                smtp_per_day: 100,
                smtp_addr_per_hour: 10,
                // 153 computes the SMTP-address rate from the prim cap, not from
                // the SMTP cap, and the field initial it starts from is 20.
                smtp_addr_rate_per_hour: 20,
                max_email_size: 4096,
                max_queue: 50,
                queue_timeout: 1800.0,
                smtp_from: None,
                start: 0.0,
            },
            transport: SmtpSettings {
                host: String::new(),
                port: 25,
                tls: Tls::Auto,
                login: String::new(),
                password: Secret::new(String::new()),
                verify_chain: true,
                verify_names: true,
                ehlo: String::new(),
            },
            pending: None,
            smtp_server_hostname: None,
            pending_read: std::collections::BTreeMap::new(),
            logs: Vec::new(),
            parse_options: false,
            check_spec_name: false,
            ssl_policy_mask: None,
            password_set: false,
        }
    }

    /// The clock reading `Initialise` bases its throttles on (204). The read
    /// itself has no clock; the region supplies one when it builds the module.
    pub fn with_start(mut self, start: f64) -> Self {
        self.config.start = start;
        self
    }

    /// The `catch` at 198-202: one `Error` line and the module off.
    fn threw(&mut self, message: &str) {
        self.logs.push(EmailLog::error(format!(
            "[EMAIL]: DefaultEmailModule not configured: {message}"
        )));
        self.config.enabled = false;
    }

    /// The gate at 157-161. `configured` is the raw `SMTP_SERVER_HOSTNAME` text
    /// or `None`, which the pin's logger renders `(null)`.
    fn unresolved(&mut self, configured: Option<&str>) {
        let shown = configured.unwrap_or("(null)");
        self.logs.push(EmailLog::error(format!(
            "[EMAIL]: could not resolve SMTP_SERVER_HOSTNAME {shown}"
        )));
        self.config.enabled = false;
    }

    /// 204-213: the module on.
    fn enabled(&mut self) {
        self.config.enabled = true;
    }
}

/// Where a `[SMTP]` read comes from: the live section, or the snapshot
/// [`email_settings`] took for the reads the DNS gate guards.
///
/// The two exist because the pin's gate splits `Initialise` across a `return`,
/// and [`RegionConfig::from_configs`] is synchronous while resolving a host is
/// not, so the second half cannot reach the `Config` that half one read. A
/// snapshot of the nine keys is the whole of that second half, and this is the
/// one place both halves read from, so the order, the defaults and Nini's throw
/// text are the same on both sides of the gate.
enum EmailRead<'a> {
    Live(&'a Config),
    Snapshot(&'a std::collections::BTreeMap<String, String>),
}

impl EmailRead<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        match self {
            EmailRead::Live(server) => server.get("SMTP", key),
            EmailRead::Snapshot(held) => held.get(key).map(String::as_str),
        }
    }
}

/// Nini `GetBoolean` over `[SMTP]`, carrying the pin's own throw text. Nini reads
/// `true` and `false` case insensitively and throws `ArgumentException` on any
/// other value; `ferroan-config`'s parser has already trimmed the stored text as
/// Nini's parser does, so the value the message names is the stored one.
fn email_bool(read: &EmailRead<'_>, key: &str, default: bool) -> Result<bool, String> {
    match read.get(key) {
        None => Ok(default),
        Some(text) => match text.to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(format!(
                "Alias value not found: {text}. Add it to the Alias property."
            )),
        },
    }
}

/// Nini `GetInt` over `[SMTP]`, carrying the pin's own throw text.
/// `Convert.ToInt32` throws `FormatException` on any text that is not a signed
/// 32-bit integer, an empty value included; [`csharp_int`] is the pinned
/// runtime's own rule over the stored text.
fn email_int(read: &EmailRead<'_>, key: &str, default: i32) -> Result<i32, String> {
    match read.get(key) {
        None => Ok(default),
        Some(text) => csharp_int(text)
            .ok_or_else(|| format!("The input string '{text}' was not in a correct format.")),
    }
}

/// Nini `GetString` over `[SMTP]`: absent keeps the default, and a key present
/// and empty answers the empty string (measured on the pin's own Nini 0.9.2.16,
/// as [`estates_config`] records for `[Estates]`).
fn email_string(read: &EmailRead<'_>, key: &str, default: &str) -> String {
    read.get(key).unwrap_or(default).to_owned()
}

/// The `[SMTP]` keys the reads after the DNS gate take: the eight inside
/// `if (m_enableEmailToSMTP)` (163-182) and `email_max_size`, which the pin reads
/// outside that branch (190-195).
const POST_GATE_KEYS: [&str; 9] = [
    "SMTP_SERVER_PORT",
    "SMTP_SERVER_TLS",
    "SMTP_SERVER_FROM",
    "host_domain_header_from",
    "SMTP_SERVER_LOGIN",
    "SMTP_SERVER_PASSWORD",
    "SMTP_VerifyCertChain",
    "SMTP_VerifyCertNames",
    "email_max_size",
];

/// The certificate policy mask the else branch at 186 stores: `~None`, every
/// error the pin's `SslPolicyErrors` can carry allowed.
const POLICY_ALL_MASK: i32 = -1;

/// `EmailModule.Initialise` up to and including the DNS gate (115-161).
///
/// The result's [`EmailSettings::pending`] is `Some` only when the gate's grammar
/// accepted the host: [`settle_email_host`] then resolves it and runs the reads
/// after the gate. Every other outcome leaves the module off and
/// [`EmailSettings::logs`] holding what the pin wrote.
pub fn email_settings(server: &Config) -> EmailSettings {
    let read = EmailRead::Live(server);
    let mut settings = EmailSettings::initial();
    // 115-117: no `[Startup]` section returns before the `try`, so nothing is
    // logged and every field keeps its initial.
    if !server.section_names().any(|name| name == "Startup") {
        return settings;
    }
    // 119-120: a section naming another module returns. Nini's key names are
    // case sensitive, so `EmailModule` is not `emailmodule`.
    if server
        .get("Startup", "emailmodule")
        .unwrap_or("DefaultEmailModule")
        != "DefaultEmailModule"
    {
        return settings;
    }
    // 125-127: no `[SMTP]` section returns inside the `try`, and the same.
    if !server.section_names().any(|name| name == "SMTP") {
        return settings;
    }
    // 129-130: `enabled` defaults to false, so a section without the key leaves
    // the module off and logs nothing.
    match email_bool(&read, "enabled", false) {
        Ok(true) => {}
        Ok(false) => return settings,
        Err(message) => {
            settings.threw(&message);
            return settings;
        }
    }
    let external_objects = match email_bool(&read, "enableEmailToExternalObjects", true) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return settings;
        }
    };
    let to_smtp = match email_bool(&read, "enableEmailToSMTP", true) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return settings;
        }
    };
    let prim_per_hour = match email_int(&read, "MailsToPrimAddressPerHour", 50) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return settings;
        }
    };
    let owner_per_hour = match email_int(&read, "MailsFromOwnerPerHour", 500) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return settings;
        }
    };
    settings.config.external_objects = external_objects;
    settings.config.smtp = to_smtp;
    settings.config.prim_per_hour = prim_per_hour;
    settings.config.owner_per_hour = owner_per_hour;
    // 140-143 and 145-146.
    settings.parse_options = true;
    settings.config.inter_object_host =
        email_string(&read, "internal_object_host", "lsl.opensim.local");
    settings.check_spec_name = settings.config.inter_object_host != "lsl.secondlife.com";

    if to_smtp {
        let smtp_per_day = match email_int(&read, "SMTP_MailsPerDay", 100) {
            Ok(value) => value,
            Err(message) => {
                settings.threw(&message);
                return settings;
            }
        };
        // 152: the SMTP-address cap's default is the prim cap this read just
        // took, not its own field initial.
        let smtp_addr_per_hour = match email_int(&read, "MailsToSMTPAddressPerHour", prim_per_hour)
        {
            Ok(value) => value,
            Err(message) => {
                settings.threw(&message);
                return settings;
            }
        };
        settings.config.smtp_per_day = smtp_per_day;
        settings.config.smtp_addr_per_hour = smtp_addr_per_hour;
        // 153: the rate's numerator is the prim cap. The pin divides the prim cap
        // here and not the SMTP cap; its own file records that.
        settings.config.smtp_addr_rate_per_hour = prim_per_hour;

        // 155: the host text, whose field initial is null.
        let configured = read.get("SMTP_SERVER_HOSTNAME").map(str::to_owned);
        settings.smtp_server_hostname = configured.clone();
        settings.transport.host = configured.as_deref().unwrap_or_default().to_owned();
        // 156-161: the gate. `HostUri::parse` is the `OSHHTPHost` constructor
        // without its DNS step, so an empty host and one the grammar refuses are
        // both refused here, with the pin's own line; a valid one is what
        // `settle_email_host` resolves.
        match ferroan_config::grid_info::HostUri::parse(configured.as_deref().unwrap_or("")) {
            ferroan_config::grid_info::Parsed::Valid(host) => {
                settings.pending = Some(host.host().to_owned());
                // 163-195 read the same section, so their text is held here.
                for key in POST_GATE_KEYS {
                    if let Some(text) = read.get(key) {
                        settings
                            .pending_read
                            .insert((*key).to_owned(), text.to_owned());
                    }
                }
                settings.password_set = read.get("SMTP_SERVER_PASSWORD").is_some();
                return settings;
            }
            ferroan_config::grid_info::Parsed::Empty
            | ferroan_config::grid_info::Parsed::Invalid => {
                settings.unresolved(configured.as_deref());
                return settings;
            }
        }
    } else {
        // 186-187: the else branch sets the mask to every error allowed and says
        // so.
        settings.ssl_policy_mask = Some(POLICY_ALL_MASK);
        settings.logs.push(EmailLog::warning(
            "[EMAIL]: SMTP disabled, set enableEmailSMTP to enable",
        ));
    }
    // 190-195 is the one read outside the branch, so it runs here too. 163-182
    // belongs to the `if` and does not: a region whose section is off takes the
    // size read and nothing else, and [`settle_email_host`] runs the SMTP reads
    // on the path whose gate passed.
    if email_size_read(&mut settings, &read) {
        settings.enabled();
    }
    settings
}

/// 163-182, the reads inside the pin's `if (m_enableEmailToSMTP)`, over the text
/// [`email_settings`] held. A value Nini refuses is the `catch` at 198-202 and the
/// module off; the gate has already passed by the time this runs, so nothing here
/// reverts a read. The answer is whether the module comes on.
///
/// Only the path whose gate passed takes these. The pin's `else` at 184-188 runs
/// before 190 and reads none of them, so on the section-off path a malformed port,
/// sender or certificate flag cannot throw, cannot fill `m_HostName` and cannot
/// replace the mask 186 stores; [`email_size_read`] is all that path runs.
fn email_smtp_reads(settings: &mut EmailSettings, read: &EmailRead<'_>) -> bool {
    // `Convert.ToInt32` answers any signed 32-bit value, and the pin stores one
    // outside [0, 65535] and fails at connect; [`SmtpSettings::port`] is the same
    // text and [`crate::smtp`]'s connect refuses it there, so the module starts
    // as the pin's does.
    settings.transport.port = match email_int(read, "SMTP_SERVER_PORT", 25) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return false;
        }
    };
    match email_bool(read, "SMTP_SERVER_TLS", false) {
        Ok(true) => settings.transport.tls = Tls::StartTls,
        Ok(false) => settings.transport.tls = Tls::Auto,
        Err(message) => {
            settings.threw(&message);
            return false;
        }
    }
    // 166-169: the sender is read as text and parsed only when it is not empty.
    // The pin's `m_HostName` is read between the two, so a sender MimeKit's
    // strict parser refuses still leaves the host name the configured one; the
    // order below is the pin's, and the parse is `crate::email::mailbox_strict`,
    // the same rule `EmailModule::new` applies.
    let sender = read
        .get("SMTP_SERVER_FROM")
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    settings.config.host_name =
        email_string(read, "host_domain_header_from", &settings.config.host_name);
    if let Some(text) = sender.as_deref()
        && crate::email::mailbox_strict(text).is_none()
    {
        settings.logs.push(EmailLog::error(format!(
            "[EMAIL]: Invalid SMTP_SERVER_FROM {text}"
        )));
        return false;
    }
    settings.config.smtp_from = sender;
    // The name the transport gives in `EHLO`. MailKit sends the machine's own and
    // Ferroan has no portable way to read one; the configured host name is the
    // identity the pin already puts in the `From:` address, and with none
    // configured the mail host's own text stands, which is at least a valid
    // domain. `docs/found/Q370b.md` records the difference.
    settings.transport.ehlo = if settings.config.host_name.is_empty() {
        settings.transport.host.clone()
    } else {
        settings.config.host_name.clone()
    };
    settings.transport.login = email_string(read, "SMTP_SERVER_LOGIN", "");
    settings.transport.password = Secret::new(
        read.get("SMTP_SERVER_PASSWORD")
            .unwrap_or_default()
            .to_owned(),
    );
    let verify_chain = match email_bool(read, "SMTP_VerifyCertChain", true) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return false;
        }
    };
    let verify_names = match email_bool(read, "SMTP_VerifyCertNames", true) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return false;
        }
    };
    settings.transport.verify_chain = verify_chain;
    settings.transport.verify_names = verify_names;
    // 179-182: the mask is the two flags inverted, which is what the pin's
    // `smptValidateServerCertificate` compares against.
    let mut mask = 0i32;
    if !verify_chain {
        mask |= crate::smtp::POLICY_CHAIN_ERRORS;
    }
    if !verify_names {
        mask |= crate::smtp::POLICY_NAME_MISMATCH;
    }
    settings.ssl_policy_mask = Some(!mask);
    true
}

/// 190-195, the one read the pin makes outside the SMTP branch and so on both
/// paths. A value Nini refuses is the `catch` at 198-202 and the module off; the
/// answer is whether the module comes on.
fn email_size_read(settings: &mut EmailSettings, read: &EmailRead<'_>) -> bool {
    // The size is read and clamped to the shipped default.
    let size = match email_int(read, "email_max_size", 4096) {
        Ok(value) => value,
        Err(message) => {
            settings.threw(&message);
            return false;
        }
    };
    settings.config.max_email_size = size;
    if !(256..=1_000_000).contains(&size) {
        settings.logs.push(EmailLog::warning(
            "[EMAIL]: email_max_size out of range [256, 1000000], Changed to default 4096",
        ));
        settings.config.max_email_size = 4096;
    }
    true
}

/// The DNS half of the gate: resolve the host [`email_settings`] left pending,
/// then run the reads it guards.
///
/// The pin resolves inside `new OSHHTPHost(..., true)` and so cannot be split;
/// Ferroan splits it because [`RegionConfig::from_configs`] is synchronous and the
/// region's DNS is not. `ferroan_services::grid::SystemDns` is
/// `Util.GetHostFromDNS` (`Util.cs` 1774-1818) and is what the region uses; a test
/// answers it without a resolver on the host. `Ok(None)` and `Err(())` are the
/// pin's `return null` and its `catch`, and both leave `IsResolvedHost` clear, so
/// both take the gate's refusal.
pub async fn settle_email_host(
    settings: &mut EmailSettings,
    server: &Config,
    resolver: &dyn ferroan_services::grid::DnsResolver,
) {
    let Some(host) = settings.pending.take() else {
        return;
    };
    let resolved =
        match tokio::time::timeout(ferroan_services::grid::DNS_TIMEOUT, resolver.lookup(&host))
            .await
        {
            Ok(Ok(Some(_))) => true,
            Ok(Ok(None)) | Ok(Err(())) | Err(_) => false,
        };
    if !resolved {
        settings.unresolved(server.get("SMTP", "SMTP_SERVER_HOSTNAME"));
        return;
    }
    // The snapshot is copied out because the read and the writes it drives are on
    // the same value: nine short strings, and the alternative is a second borrow
    // checker argument for a gate that has already passed.
    let held = settings.pending_read.clone();
    let read = EmailRead::Snapshot(&held);
    // 163-182 then 190-195, in the pin's order, and the `&&` is its `catch`: a
    // value Nini refuses in the SMTP reads returns before the size is read.
    if email_smtp_reads(settings, &read) && email_size_read(settings, &read) {
        settings.enabled();
    }
}

/// `DefaultTotalUrls` (`UrlModule.cs` 102), the total 166-168 assign when
/// `[LL-Functions]` is absent or the key is not there. It is **not** the field
/// initial: `TotalUrls` at 107 is an auto-property with no initializer, so a
/// module whose gate refused carries 0 — which is what `url.txt`'s two disabled
/// rows record (`module disabled host - total 0`) and what `Url.cs`'s
/// `RequireUrlModuleDisabled` asserts beside `ExternalHostNameForLSL == null`.
const URL_DEFAULT_TOTAL: i32 = 15_000;

/// The three texts `Initialise` writes to `m_ErrorStr` before it returns
/// (`UrlModule.cs` 140, 147 and 155 at Pin10 `7dbaf74dd6`), each logged with the
/// `[URL MODULE]:` prefix at 141, 148 and 156. The pin's own words, and what
/// `RequestURL` hands the script as the denial's reason at 229 — the
/// `url.txt` fixture's `network-missing` section reads the first one.
const URL_NO_NETWORK: &str = "[Network] configuration missing, HTTP listener for LSL disabled";
const URL_NO_HOST: &str =
    "ExternalHostNameForLSL not defined in configuration, HTTP listener for LSL disabled";
const URL_UNRESOLVED: &str =
    "Could not resolve ExternalHostNameForLSL, HTTP listener for LSL disabled";

/// The URL listener's settings (Q844a, P4.33a): `UrlModule.Initialise`
/// (`UrlModule.cs` 119-169 at Pin10 `7dbaf74dd6`) split across the DNS gate, in
/// the shape [`EmailSettings`] takes for the email module — [`url_settings`]
/// runs 121-150 and stops with [`Self::pending`] set, and [`settle_url_host`]
/// resolves that host and, when it resolves, runs 160-168.
///
/// Unlike the email module, nothing here swallows a bad value. `Initialise` has
/// no `try`, and the loader calls `Initialise` outside the `catch` around
/// `CreateInstance` (`RegionModulesControllerPlugin.cs` 173-184), so Nini's
/// `GetInt` throwing at 133 or 166 leaves the region not started — which is
/// what [`RegionConfigError::Value`] does here.
#[derive(Clone, Debug)]
pub struct UrlSettings {
    /// The module [`crate::lsl_http::UrlModule::new`] takes. `enabled` and
    /// `error` are the pin's `m_enabled` (87) and `m_ErrorStr` (88), `host` its
    /// `ExternalHostNameForLSL` property (97), `http_port` and `https_port` its
    /// two port fields (89-90) and `shard`/`user_agent` its two strings (94-95).
    /// A gate that refused leaves `error` set and the reads 126-133 already
    /// made — `shard`, `user_agent` and `http_port` — with `total_urls` at 0,
    /// which is what 107's uninitialized auto-property leaves it and what
    /// `url.txt`'s two disabled rows record. A refused `[Network]` section
    /// leaves every one at its initial but `error`.
    pub config: UrlConfig,
    /// `ExternalHostNameForLSL` as the pin's property holds it (129): `None` for
    /// the property's own null, which is what an absent key leaves, and `Some`
    /// for the stored text — the text, not the address the gate resolved, which
    /// is what 241 puts in the URL the script is handed. A gate that refused
    /// never reads it again.
    pub host: Option<String>,
    /// The host [`settle_url_host`] resolves, or `None` once it took it or the
    /// section- and host-gates already refused.
    pub pending: Option<String>,
    /// `[LL-Functions] max_external_urls_per_simulator`'s stored text, held
    /// because the pin reads it **after** the gate (163-168) and
    /// [`RegionConfig::resolve_url`] is what runs the gate. A gate that refused
    /// never reads it, and a region whose host does not resolve starts disabled
    /// with a bad total in the file, exactly as the pin does. `None` is an absent
    /// key or an absent section, which 168 answers with `URL_DEFAULT_TOTAL`.
    pub pending_read: Option<String>,
}

/// `string.IsNullOrWhiteSpace`, `UrlModule.cs` 145 at Pin10 `7dbaf74dd6`, over
/// the text `ferroan-config`'s parser stored: an empty text, or one every
/// character of which is Unicode white. Rust's `char::is_whitespace` answers the
/// same set .NET's `Char.IsWhiteSpace` does — U+0009 through U+000D, U+0020,
/// U+0085 and U+00A0, and the `Zs`, `Zl` and `Zp` categories the rest come from.
///
/// The gate wants .NET's rule and not the parser's trim. An unquoted value
/// arrives already trimmed, but a quoted one keeps what it carries verbatim
/// (`parse.rs` 400-434), so `ExternalHostNameForLSL="  "` reaches the gate as two
/// spaces. Asking `is_empty` there handed the text to the DNS gate, which refuses
/// it with [`URL_UNRESOLVED`]'s text where 145 refuses it with [`URL_NO_HOST`]'s,
/// and `RequestURL` gives the script the text it was refused with as the denial's
/// reason at 229: the operator's two spaces were then a client-visible difference
/// in why the URL was denied.
fn is_empty_or_whitespace(text: &str) -> bool {
    text.chars().all(char::is_whitespace)
}

/// `[Network]`'s URL listener settings (Q844a), the synchronous half of
/// `Initialise`.
///
/// `http_port` is the port `from_configs` already resolved for the region's own
/// listener. The pin reads the same key with the same default at 133, from the
/// same `[Network]` section, so one resolution serves both and the two agree
/// even when the section is absent — the pin's field stays 0 there and nothing
/// binds it, because `AddRegion` reaches `GetHttpServer` only when `m_enabled`
/// (177), which a refused gate never sets.
///
/// `https_listener` (131-136) is deliberately not read. Ferroan refuses a TLS
/// listener at startup, so `https_port` keeps its field initial 0,
/// [`crate::lsl_http::UrlModule`] answers `request_secure_url` with a denial, and
/// the `/lslhttps/` route answers the module's 400 — the pin's own
/// `m_HttpsServer == null` case, where 286-292 refuses the secure URL without
/// consulting the module's error text.
pub fn url_settings(server: &Config, http_port: u16) -> Result<UrlSettings, RegionConfigError> {
    let mut config = UrlConfig {
        enabled: false,
        error: String::new(),
        host: String::new(),
        http_port: u32::from(http_port),
        https_port: 0,
        // 107: `TotalUrls` is an auto-property with no initializer, so a module
        // whose gate refused carries 0 and not `URL_DEFAULT_TOTAL`, which 166-168
        // assign only past the gate. `settle_url_host` runs that assignment.
        total_urls: 0,
        // 94's initializer, which 126's `GetString` default keeps when the key is
        // absent and which a refused `[Network]` section never reaches: the pin's
        // module carries "OpenSim" there and Ferroan's must too, because the
        // `X-SecondLife-Shard` header 660-661 writes is read from it.
        shard: "OpenSim".to_owned(),
        user_agent: String::new(),
    };
    // 121-143: no `[Network]` section sets the first error text and returns
    // before any read. Nini's key names are case sensitive, so `Network` is not
    // `network`.
    if !server.section_names().any(|name| name == "Network") {
        config.error = URL_NO_NETWORK.to_owned();
        return Ok(UrlSettings {
            config,
            host: None,
            pending: None,
            pending_read: None,
        });
    }
    // 126-127: both keys keep their field initial when absent, and the parser
    // has already trimmed the stored text as Nini's does.
    config.shard = server
        .get("Network", "shard")
        .unwrap_or("OpenSim")
        .to_owned();
    config.user_agent = server.get("Network", "user_agent").unwrap_or("").to_owned();
    // 129 stores the text whether or not it is usable; 145 then refuses null,
    // empty and whitespace-only. Only the unquoted spellings arrive here already
    // trimmed: `ExternalHostNameForLSL="  "` carries its two spaces through the
    // parser, so the refusal is [`is_empty_or_whitespace`]'s and not `is_empty`'s.
    let configured = server.get("Network", "ExternalHostNameForLSL");
    config.host = configured.map(str::to_owned).unwrap_or_default();
    if configured.is_none_or(is_empty_or_whitespace) {
        config.error = URL_NO_HOST.to_owned();
        return Ok(UrlSettings {
            config,
            host: configured.map(str::to_owned),
            pending: None,
            pending_read: None,
        });
    }
    // 152-158: the gate. The pin resolves synchronously and assigns the third
    // error text where `GetHostFromDNS` returns null; the resolution is not
    // synchronous here, so the host crosses to [`settle_url_host`] and the
    // module stays off until it answers. The total at 163-168 crosses with it,
    // for the same reason: the pin does not read the key when the gate refused,
    // and neither does this.
    let host = configured.map(str::to_owned);
    Ok(UrlSettings {
        config,
        host: host.clone(),
        pending: host,
        pending_read: server
            .get("LL-Functions", "max_external_urls_per_simulator")
            .map(str::to_owned),
    })
}

/// The DNS half of the URL gate: resolve the host [`url_settings`] left pending
/// through the region's resolver, then enable the module if it resolved and read
/// the total 163-168 guards. A host that does not resolve stops nothing; a total
/// that is not a signed 32-bit integer does, as the pin's `GetInt` throw does.
///
/// `SystemDns::lookup` already is `Util.GetHostFromDNS` (`Util.cs` 1774-1818):
/// the literal-address arm at 1783-1789 answers the text itself, refusing
/// `Any`/`IPv6Any` as null, and the name lookup favours an IPv4 answer as 1804-1814
/// does. So `Some` is the pin's non-null address and the gate's verdict is the
/// whole of `ia == null`.
///
/// The gate enforces no deadline of its own. [`DnsResolver`](ferroan_services::grid::DnsResolver)
/// owns it: `SystemDns` bounds the lookup at
/// [`DNS_TIMEOUT`](ferroan_services::grid::DNS_TIMEOUT) and reports that refusal
/// under `hypergrid.dns-seconds`, and the `Err(())` this function reads is that
/// report as well as the pin's `catch`. A second timeout here enforced the same
/// deadline twice and published neither: the two raced from the same instant and
/// the outer one was registered first, so it won, and its `Err(_)` arm folded the
/// expiry into an ordinary `Ok(None)` — a name the operating system's resolver
/// never answered disabled the module and left every limit counter unchanged,
/// which is the readout's whole reason for existing.
pub async fn settle_url_host(
    settings: &mut UrlSettings,
    resolver: &dyn ferroan_services::grid::DnsResolver,
) -> Result<(), RegionConfigError> {
    let Some(host) = settings.pending.take() else {
        return Ok(());
    };
    let resolved = match resolver.lookup(&host).await {
        Ok(Some(_)) => true,
        Ok(None) | Err(()) => false,
    };
    // 152-158: the third error text and the module off, which is also what it
    // was already left at, and the return before the total's read.
    if !resolved {
        settings.config.error = URL_UNRESOLVED.to_owned();
        return Ok(());
    }
    // 160-161: on, and the error text cleared.
    settings.config.enabled = true;
    settings.config.error = String::new();
    // 163-168, after the gate as the pin reads it. An absent section or key
    // takes 168's `DefaultTotalUrls`; a stored text that is not a signed 32-bit
    // integer throws out of `GetInt` with no `catch` around it, so it stops the
    // region here. `UrlModule::new` refuses a total above `lsl_http::URL_CAP` on
    // its own, so a large one is caught where the module is built rather than
    // here, and 0 — a gate that refused, which never reaches this — is under it.
    settings.config.total_urls = match settings.pending_read.take() {
        None => URL_DEFAULT_TOTAL,
        // 166's `GetInt`, whose rule is the pinned runtime's over the stored
        // text and not Rust's: `ferroan-config`'s parser keeps the white space a
        // quoted value carries (`parse.rs` 409-433 strips the quotes and skips
        // only the leading `= ` run), so `max_external_urls_per_simulator=" 1000
        // "` stores ` 1000 ` and the pin reads 1000 out of it. [`csharp_int`] is
        // the same conversion `MaxPrims` and `MaxAgents` take, and the probe
        // behind it is `docs/found/Q460.md`.
        Some(text) => match csharp_int(&text) {
            Some(total) => total,
            None => {
                return Err(value(
                    "LL-Functions",
                    "max_external_urls_per_simulator",
                    "expected a signed 32-bit integer",
                ));
            }
        },
    };
    Ok(())
}

/// The `[Map]`/`[Startup]` `WorldMapModule` key (Q740): whether the pin's
/// world map module registers `IWorldMapModule` on the scene.
///
/// `Util.GetConfigVarFromSections` visits `Map`, then `Startup`; the latter
/// overwrites any value found before it, an explicitly empty value included
/// (`Util.cs` 2154–2173). Each visited section reads the key with the value
/// resolved so far as its own default, so a section present without the key
/// changes nothing: `[Map]`'s value stands, and with no key in either section
/// the original default stands — the fixture's `startup-present-map-none` and
/// `startup-present-no-map` rows measure the layered RegionServer.ini shape,
/// a `[Startup]` section carrying another key and none of `WorldMapModule`.
/// `WorldMapModule.Initialise` enables the module when
/// the resolved key is `"WorldMap"` — the key's own default, so an absent key
/// registers the module (`WorldMapModule.cs` 140–153) — and
/// `HGWorldMapModule.Initialise` enables the hypergrid subclass when it is
/// `"HGWorldMap"` (`HGWorldMapModule.cs` 55–64). Both register the interface
/// through `AddRegion` (`WorldMapModule.cs` 156–181, the inherited
/// `HGWorldMapModule.cs` 83–88), which is what the `refreshmapvisibility`
/// case's `RequestModuleInterface<IWorldMapModule>()` finds
/// (`LLClientView.cs` 11293); any other value — `""` included — registers
/// neither, and the case answers its missing-module alert. The comparison is
/// the pin's string `==`: exact, case-sensitive, and the quoted forms the
/// ini parser strips arrive unquoted, as Nini delivers them.
fn world_map_module(server: &Config) -> ferroan_scene::map_refresh::WorldMapModule {
    let key = server
        .get("Startup", "WorldMapModule")
        .or_else(|| server.get("Map", "WorldMapModule"))
        .unwrap_or("WorldMap");
    ferroan_scene::map_refresh::WorldMapModule::new(key == "WorldMap" || key == "HGWorldMap")
}

/// The `[LandManagement]` keys `LandManagementModule.Initialise` (135-149)
/// reads for the god mark (Q706). A missing section leaves all three at their
/// field defaults: the two ids zero and the name `"Admin Parcel"` (141).
///
/// The pin's `new UUID(text)` (140, 142) answers a mangled id on text that is
/// not one and stores it; Ferroan stops startup, as every other configuration
/// UUID does. [docs/found/Q706.md](../../docs/found/Q706.md) records that.
fn land_management_config(
    server: &Config,
) -> Result<ferroan_scene::parcels::god::LandManagementConfig, RegionConfigError> {
    // Nini's `GetString` answers the default only for an absent key, so a key
    // present and empty stores the empty name; `get` is the same rule and the
    // default below is the pin's own (141). The pin bounds this text none, and
    // Ferroan adds no bound of its own here: the two reported limits that do
    // reach it are the ini file's `config.ini-bytes` and `config.expand-bytes`,
    // which cap the text where it is read, and `parcel.text`, which refuses the
    // element a stored name would push past its headroom at the send
    // (`parcels/properties.rs` 401-411) with a readout. A new bound would
    // refuse a region the pin starts, for a size neither limit above lets
    // through.
    let name = server
        .get("LandManagement", "DefaultAdministratorParcelName")
        .map(str::to_owned);
    Ok(ferroan_scene::parcels::god::LandManagementConfig {
        god_parcel_owner: uuid(
            server,
            "LandManagement",
            "DefaultAdministratorOwnerUUID",
            Some(Uuid::nil()),
        )?,
        god_parcel_group: uuid(
            server,
            "LandManagement",
            "DefaultAdministratorGroupUUID",
            Some(Uuid::nil()),
        )?,
        god_parcel_name: name
            .unwrap_or_else(|| ferroan_scene::parcels::god::GOD_PARCEL_NAME_DEFAULT.to_owned()),
    })
}

/// The three `[LandManagement]` ban keys `LandManagementModule.Initialise`
/// (143-148) reads, resolved as the pin resolves them (Q704, P5.12d): the
/// 147-148 fold forces the show flag off when `DisableParcelBans` is on, and
/// the height is kept as read, because the ini write at 146 writes the field
/// directly and bypasses the property's private setter — the setter snaps a
/// value outside (20, 5000] back to 100 (111-120) but has no call site
/// anywhere in `Source/`, so the snap is dead at the pin.
/// [docs/found/Q704.md](../../../docs/found/Q704.md) records the dead setter,
/// the `LandChannel` copy's wider `>= 20` divergence and the fold.
fn ban_lines(server: &Config) -> Result<ferroan_scene::BanLines, RegionConfigError> {
    // 143's default is `!m_allowedForcefulBans`, still the field initial true
    // (92) at the read, so an absent key leaves forceful bans on.
    let disable = boolean_or(server, "LandManagement", "DisableParcelBans", false)?;
    // 145: the show flag's own field initial (93) is the default.
    let show = boolean_or(server, "LandManagement", "ShowParcelBansLines", true)?;
    // 146: the height's default is the field initial (111), and a configured
    // value is kept as read — no range here, the dead setter's is not this
    // path's ([`ban_line_safe_height`]).
    let safe_height = ban_line_safe_height(
        server,
        "LandManagement",
        "BanLineSafeHeight",
        ferroan_scene::BanLines::default().safe_height,
    )?;
    // 147-148: forceful bans off forces the show flag off.
    let forceful = !disable;
    Ok(ferroan_scene::BanLines {
        show_lines: show && forceful,
        forceful,
        safe_height,
    })
}

/// Nini `GetFloat` over `[LandManagement] BanLineSafeHeight` (146), the
/// measured shape [`sounds_max_distance`] records for the same call: leading
/// ASCII white trimmed, trailing Unicode white and NUL trimmed, the bare
/// "inf" spellings refused (docs/found/Q610.md F8), thousands-grouping commas
/// in the integer part accepted, and everything else the parse answers the pin
/// answers, non-finite included. An absent key keeps `default`, the module's
/// field initial (111). The result is kept as read: unlike the property's dead
/// setter (111-120) there is no range here.
fn ban_line_safe_height(
    server: &Config,
    section: &str,
    key: &'static str,
    default: f32,
) -> Result<f32, RegionConfigError> {
    match server.get(section, key) {
        None => Ok(default),
        Some(text) => {
            let text = sounds_value_trailing_trim(sounds_leading_trim(text));
            let bare_inf = ["inf", "+inf", "-inf"]
                .iter()
                .any(|token| text.eq_ignore_ascii_case(token));
            if bare_inf {
                return Err(value(section, key, "expected a number"));
            }
            let numeric = sounds_strip_thousands(text)
                .ok_or_else(|| value(section, key, "expected a number"))?;
            numeric
                .parse::<f32>()
                .ok()
                .ok_or_else(|| value(section, key, "expected a number"))
        }
    }
}

/// Nini `GetInt` over `[NPC] MaxNumberNPCsPerScene`: absent keeps the field
/// initial 40 (`NPCModule.cs` 48, 74). [`csharp_int`] is the `trim` and `i32`
/// parse the region already applies to a region's `MaxPrims`, and the oracle
/// records both ends of its rule from the pin: `+12` answers 12 and `007`
/// answers 7, while `seven` throws `FormatException` and `2147483648` throws
/// `OverflowException` out of `Initialise`. Ferroan stops startup for all four
/// the same way, and `npc_verdicts_match_the_npc_oracle` compares them.
fn npc_int(config: &Config) -> Result<i32, RegionConfigError> {
    match config.get("NPC", "MaxNumberNPCsPerScene") {
        None => Ok(ferroan_scene::npc::DEFAULT_MAX_NPCS_PER_SCENE),
        Some(text) => csharp_int(text).ok_or_else(|| {
            value(
                "NPC",
                "MaxNumberNPCsPerScene",
                "expected a signed 32-bit integer",
            )
        }),
    }
}

/// Nini's two reads over `[Attachments]`, in `Initialise`'s own order
/// (AttachmentsModule.cs 64–76): a missing section answers the else branch —
/// `Enabled = true` (74) with the wear option at its field initial true (54) —
/// and a present section reads both keys at their `true` defaults (69–70),
/// the disabled section included, since no `Enabled` gate sits between the
/// reads. A value that is neither `true` nor `false` stops startup, as Nini's
/// `GetBoolean` throwing `ArgumentException` out of `Initialise` does; the
/// oracle records both throws with their messages, and the read order matters
/// — a garbage `Enabled` leaves `WearReplacesAll` unread, as the fixture's
/// `not-read` line records. [`boolean_or`] lowercases without trimming, and
/// the parser trims unquoted values and strips the quotes, so the padded and
/// quoted variants answer like the pin's.
fn attachments_config(
    server: &Config,
) -> Result<ferroan_scene::attachments::AttachmentsModuleConfig, RegionConfigError> {
    if !server.section_names().any(|name| name == "Attachments") {
        return Ok(ferroan_scene::attachments::AttachmentsModuleConfig::default());
    }
    Ok(ferroan_scene::attachments::AttachmentsModuleConfig {
        enabled: boolean_or(server, "Attachments", "Enabled", true)?,
        wear_replaces_all: boolean_or(server, "Attachments", "WearReplacesAll", true)?,
    })
}

/// `[BotPersistence]`: `BotPersistenceManager.Initialize` 121–144 at Pin10.
///
/// The section is absent from the shipped defaults, so a region that does not
/// name it leaves persistence off, as a missing `[NPC]` leaves the NPC module
/// off. `Enabled` defaults **false** here (129) where `[NPC]`'s defaults true
/// (58), and `Initialize` returns at 126 or 133 before it reads anything else,
/// so a disabled section leaves the caps at their field initials — `MaxPerParcel`
/// 10, `MaxPerOwner` 15 and `MaxPerRegion` 50 (87–89) — the TTL at 604800 (91)
/// and the three intervals at 60, 21600 and 2 (92–94), however the section
/// spells them. Nini matches the section and key names exactly, so
/// `[botpersistence]` and `enabled` are not the reads at 129 and 136–144.
///
/// The nine reads run in the pin's order (136–144), so a section with two bad
/// values stops startup on the first one the pin would have reached.
/// [`csharp_int`] is the `trim` and `i32` parse the region already applies, and
/// [`boolean_or`] the `GetBoolean` test: a value that is neither `true` nor
/// `false`, and an integer past the i32 range, stop startup as Nini's
/// `ArgumentException`, `FormatException` and `OverflowException` out of
/// `Initialize` do.
fn bot_persistence_config(
    server: &Config,
) -> Result<ferroan_scene::bot_persistence::BotPersistenceConfig, RegionConfigError> {
    use ferroan_scene::bot_persistence as persistence;
    if !server
        .section_names()
        .any(|name| name == persistence::SECTION)
    {
        return Ok(persistence::BotPersistenceConfig::disabled());
    }
    let mut config = persistence::BotPersistenceConfig::disabled();
    config.enabled = boolean_or(server, persistence::SECTION, "Enabled", false)?;
    if !config.enabled {
        // 130–134: the nine reads below sit under this return, so a disabled
        // section keeps every field initial.
        return Ok(config);
    }
    // 136–144, in the pin's order.
    config.database_file = Some(
        server
            .get(persistence::SECTION, "DatabaseFile")
            .unwrap_or(persistence::DEFAULT_DATABASE_FILE)
            .to_owned(),
    );
    config.max_per_parcel = bot_int(server, "MaxPerParcel", persistence::DEFAULT_MAX_PER_PARCEL)?;
    config.max_per_owner = bot_int(server, "MaxPerOwner", persistence::DEFAULT_MAX_PER_OWNER)?;
    config.max_per_region = bot_int(server, "MaxPerRegion", persistence::DEFAULT_MAX_PER_REGION)?;
    config.separate_agent_pool = boolean_or(
        server,
        persistence::SECTION,
        "SeparateAgentPool",
        persistence::DEFAULT_SEPARATE_AGENT_POOL,
    )?;
    config.default_ttl_seconds = bot_int(server, "DefaultTTL", persistence::DEFAULT_TTL_SECONDS)?;
    config.position_save_interval = bot_int(
        server,
        "PositionSaveInterval",
        persistence::DEFAULT_POSITION_SAVE_INTERVAL,
    )?;
    config.cleanup_interval = bot_int(
        server,
        "CleanupInterval",
        persistence::DEFAULT_CLEANUP_INTERVAL,
    )?;
    config.respawn_rate = bot_int(server, "RespawnRate", persistence::DEFAULT_RESPAWN_RATE)?;
    Ok(config)
}

/// Nini `GetInt` over `[BotPersistence]`: absent keeps the field initial the
/// pin declares at 87–94, which is the same number as the `GetInt` fallback at
/// 137–144, so a disabled and an enabled section that omits a key agree.
fn bot_int(config: &Config, key: &'static str, default: i32) -> Result<i32, RegionConfigError> {
    use ferroan_scene::bot_persistence as persistence;
    match config.get(persistence::SECTION, key) {
        None => Ok(default),
        Some(text) => csharp_int(text).ok_or_else(|| {
            value(
                persistence::SECTION,
                key,
                "expected a signed 32-bit integer",
            )
        }),
    }
}

fn number(
    config: &Config,
    section: &str,
    key: &'static str,
    default: &str,
) -> Result<u32, RegionConfigError> {
    config
        .get(section, key)
        .unwrap_or(default)
        .trim()
        .parse()
        .map_err(|_| value(section, key, "expected an unsigned integer"))
}

fn port(
    config: &Config,
    section: &str,
    key: &'static str,
    default: &str,
) -> Result<u16, RegionConfigError> {
    let port = number(config, section, key, default)?;
    u16::try_from(port)
        .ok()
        .filter(|value| *value != 0)
        .ok_or_else(|| value(section, key, "expected a port from 1 to 65535"))
}

fn uuid(
    config: &Config,
    section: &str,
    key: &'static str,
    default: Option<Uuid>,
) -> Result<Uuid, RegionConfigError> {
    match config.get(section, key) {
        Some(text) => {
            Uuid::parse_str(text.trim()).map_err(|_| value(section, key, "expected a UUID"))
        }
        None => default.ok_or_else(|| value(section, key, "is required")),
    }
}

fn ip(
    config: &Config,
    section: &str,
    key: &'static str,
    default: &str,
) -> Result<IpAddr, RegionConfigError> {
    let text = config.get(section, key).unwrap_or(default).trim();
    if text.is_empty() {
        return Ok(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    }
    text.parse()
        .map_err(|_| value(section, key, "expected an IP address"))
}

fn monitoring_settings(server: &Config) -> Result<MonitoringSettings, RegionConfigError> {
    let monitor_enabled = match server.get("Monitoring", "Enabled") {
        None => true,
        Some(text) => match text.trim().to_ascii_lowercase().as_str() {
            "true" => true,
            "false" => false,
            _ => {
                return Err(value("Monitoring", "Enabled", "expected true or false"));
            }
        },
    };
    let metrics_listen = if boolean(server, "Monitoring", "Metrics")? {
        Some(metrics_listen_address(server)?)
    } else {
        None
    };
    let managed_stats_uri = server
        .get("Startup", "ManagedStatsRemoteFetchURI")
        .unwrap_or("")
        .trim()
        .to_owned();
    if !managed_stats_uri.is_empty()
        && (managed_stats_uri.len() > 64
            || !managed_stats_uri
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
    {
        return Err(value(
            "Startup",
            "ManagedStatsRemoteFetchURI",
            "expected one ASCII path segment",
        ));
    }
    let managed_stats_password = server
        .get("Startup", "ManagedStatsRemoteFetchPassword")
        .unwrap_or("")
        .to_owned();
    if managed_stats_password.len() > 256
        || managed_stats_password
            .bytes()
            .any(|byte| byte == b'\n' || byte == b'\r' || byte == 0)
    {
        return Err(value(
            "Startup",
            "ManagedStatsRemoteFetchPassword",
            "expected a single line of at most 256 bytes",
        ));
    }
    Ok(MonitoringSettings {
        monitor_enabled,
        metrics_listen,
        managed_stats_uri,
        managed_stats_password,
        web_stats: boolean(server, "WebStats", "enabled")?,
    })
}

/// `[RemoteAdmin]`, as `RemoteAdminPlugin.Initialise` reads it at Pin10
/// `7dbaf74dd6` (`RemoteAdminPlugin.cs` 98–121 and 170). A key the pin reads as
/// a string is kept as written: only `bind_ip_address` is trimmed, because only
/// that one is trimmed at 119.
///
/// 91–92 gates the whole section, and every read below sits inside that gate's
/// `else`: a missing section or a false `enabled` takes the pin's "No config or
/// disabled" branch, which reaches neither the password at 100 nor the port at
/// 101 nor the address list at 103 nor the method table at 170. A section that
/// is off is therefore not validated here either, because a typo in a port would
/// otherwise stop a region whose listener the operator has disabled, where the
/// pin starts. [`bind_policy`] answers `Off` before it reads any of these, so
/// the values a disabled section is given are never used: the empty password and
/// the empty address list are the field defaults the disabled branch leaves
/// (`m_requiredPassword = String.Empty` at 61, `m_accessIP` never built at 62),
/// and the port 0 and `"all"` are the defaults the reads at 101 and 170 would
/// give.
fn remote_admin_settings(server: &Config) -> Result<RemoteAdminSettings, RegionConfigError> {
    let enabled = boolean(server, "RemoteAdmin", "enabled")?;
    if !enabled {
        return Ok(RemoteAdminSettings {
            enabled: false,
            port: 0,
            bind_ip_address: String::new(),
            access_password: String::new(),
            access_ip_addresses: Vec::new(),
            enabled_methods: "all".to_owned(),
            region_limit: None,
            create_region_enable_voice: None,
            create_region_public: None,
            region_file_template: None,
        });
    }
    let raw = |key: &'static str| server.get("RemoteAdmin", key).unwrap_or("").to_owned();
    // The four create keys keep their written form: the pin reads them per
    // create call, so a value only Nini's readers can answer is a fault of
    // that call. `get` keeps an empty value distinct from an absent key.
    let written = |key: &'static str| server.get("RemoteAdmin", key).map(str::to_owned);
    Ok(RemoteAdminSettings {
        enabled,
        port: remote_admin_port(server)?,
        bind_ip_address: raw("bind_ip_address").trim().to_owned(),
        access_password: raw("access_password"),
        access_ip_addresses: raw("access_ip_addresses")
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect(),
        enabled_methods: server
            .get("RemoteAdmin", "enabled_methods")
            .unwrap_or("all")
            .to_owned(),
        region_limit: written("region_limit"),
        create_region_enable_voice: written("create_region_enable_voice"),
        create_region_public: written("create_region_public"),
        region_file_template: written("region_file_template"),
    })
}

/// `[RemoteAdmin] port`, read as the pin's `GetInt` reads it (101): through
/// [`csharp_int`], the pinned runtime's own integer rule — the six ASCII
/// whitespaces at either end, the trailing NULs, then the trailing whitespaces
/// again — whose faces `ini.json`'s `int_probes` record from the pin's Nini and
/// docs/found/Q689.md records this round's probes over (`"21\0"` answers 21,
/// `"5\0 "` and a leading NUL refuse). The Rust trim-and-parse this replaces
/// met the pin in neither direction: it refused the trailing-NUL texts the pin
/// takes, and its Unicode trim took NBSP- and U+3000-wrapped texts the pin's
/// six-whitespace set refuses. Unlike [`port`], zero is allowed: it is the
/// shipped value and it means the region's own HTTP server
/// (`MainServer.GetHttpServer` 377–380). A value outside `u16` stops startup,
/// as the pin's `(uint)port` cast and the listener's bind fail there.
fn remote_admin_port(server: &Config) -> Result<u16, RegionConfigError> {
    let text = server.get("RemoteAdmin", "port").unwrap_or("0");
    let port =
        csharp_int(text).ok_or_else(|| value("RemoteAdmin", "port", "expected an integer"))?;
    u16::try_from(port).map_err(|_| value("RemoteAdmin", "port", "expected a port from 0 to 65535"))
}

fn metrics_listen_address(server: &Config) -> Result<SocketAddr, RegionConfigError> {
    match server
        .get("Monitoring", "Listen")
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        None => Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, 9109))),
        Some(text) => text
            .parse()
            .map_err(|_| value("Monitoring", "Listen", "expected host:port")),
    }
}

/// Which Pin8 permissions handlers participate in full-region admission.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StaffPermissions {
    NoModule,
    Bypass,
    Enforce,
}

impl StaffPermissions {
    pub(crate) fn read(config: &Config) -> Result<Self, RegionConfigError> {
        let modules = config
            .get("Permissions", "permissionmodules")
            .or_else(|| config.get("Startup", "permissionmodules"))
            .unwrap_or("DefaultPermissionsModule");
        let secure = config.get("Startup", "SecurePermissionsLoading").is_none()
            || boolean(config, "Startup", "SecurePermissionsLoading")?;
        let mut default_loaded = false;
        for name in modules.split(',').map(str::trim) {
            let loaded = match name {
                "DefaultPermissionsModule" => {
                    config.get("Modules", "Setup_DefaultPermissionsModule") != Some("disabled")
                }
                "PrimLimitsModule" => {
                    config.get("Modules", "Setup_PrimLimitsModule") != Some("disabled")
                }
                _ => false,
            };
            if secure && !loaded {
                return Err(RegionConfigError::MissingPermissionModule(name.to_owned()));
            }
            default_loaded |= loaded && name == "DefaultPermissionsModule";
        }
        if !default_loaded {
            return Ok(Self::NoModule);
        }
        if permission_flag(config, "serverside_object_permissions", true)? {
            Ok(Self::Enforce)
        } else {
            Ok(Self::Bypass)
        }
    }
}

/// Which user-management module `[Modules] UserManagementModule` selects, and
/// whether it selects one at all (Q920, row P6.46).
///
/// The pin has two modules and one key. Each reads it in its own `Initialise`
/// and turns itself on only when the value equals **its own** `Name`:
/// `UserManagementModule.cs` 97-104 against `Name` at 111-114
/// (`"BasicUserManagementModule"`), and `HGUserManagementModule.cs` 46-55
/// against 57-60 (`"HGUserManagementModule"`). Both are at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. Two details decide the four
/// answers below and both were measured over the pinned stack rather than
/// reasoned about:
///
/// * the two defaults differ. The base module passes its own `Name` as the
///   default at 97, so an **absent key enables it**; the hypergrid module passes
///   `null` at 48, so the same absent key leaves it off. `Standalone.ini`'s
///   `[Modules]` block (7-33) carries no `UserManagementModule` key at all, and
///   that is the shipped standalone region's answer: the base module, on.
/// * an absent **section** is a throw, not a default. `Configs["Modules"]`
///   answers null for a section the file does not hold — Nini 0.9.2.16's
///   `IniConfigSource`, the source the pin loads with (`ServerBase.cs` 536,
///   `Util.cs` 2302) — and 97 dereferences it with no null test, so `Initialise`
///   throws a `NullReferenceException`. `DotNetCorePluginLoader.cs` 169-194
///   catches every exception per plugin, logs "Failed to load registered plugin"
///   and moves on, so the module never reaches `m_Enabled = true` at 100 and the
///   region starts without it.
///
/// The value itself arrives unquoted: Nini strips a value's surrounding double
/// quotes, measured over the pinned `nini-core` 0.9.2.16 package, and
/// `ferroan-config`'s reader does the same (`crates/ferroan-config/src/parse.rs`
/// 400-434, the quote consumed at 409-415 and not stored), so the two shipped
/// hypergrid configurations that spell the key `"HGUserManagementModule"`
/// (`StandaloneHypergrid.ini` 28, `GridHypergrid.ini` 32) name the module on
/// both sides. The comparison is ordinal, as C#'s `==` on strings is, so a value
/// in another case selects nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserManagementModule {
    /// No `[Modules]` section, so both modules throw in `Initialise` and neither
    /// is ever enabled.
    NoSection,
    /// The base module: the key absent, which its own default at 97 reads as its
    /// `Name`, or the key naming it. [`Self::hypergrid`] is false, so
    /// `AddAdditionalUsers` (321) is the empty base method (262-264).
    Basic,
    /// The hypergrid module, which enables itself and leaves the base one off, so
    /// `AddAdditionalUsers` is `HGUserManagementModule.cs` 64-156.
    Hypergrid,
    /// The key names neither module — `Disabled`, or any other value — so both
    /// stay off and nothing subscribes `OnAvatarPickerRequest` (194).
    Disabled,
}

impl UserManagementModule {
    /// Whether any module is enabled, and so whether `AddRegion` (121-136) adds
    /// the scene and subscribes `OnNewClient` (133) and `EventManager_OnNewClient`
    /// (190-195) subscribes `OnAvatarPickerRequest` (194). False here means the
    /// region has **no subscriber** for a (26): no service call, no name-cache
    /// scan and no (28), which is what the review of 30 December observed on a
    /// local UDP probe against `[Modules] UserManagementModule=Disabled`.
    pub fn enabled(self) -> bool {
        !matches!(self, Self::NoSection | Self::Disabled)
    }

    /// Whether the enabled module is the hypergrid one, and so whether
    /// `AddAdditionalUsers` (321) is the override at
    /// `HGUserManagementModule.cs` 64-156 and not the empty base at
    /// `UserManagementModule.cs` 262-264.
    pub fn hypergrid(self) -> bool {
        matches!(self, Self::Hypergrid)
    }

    /// `[Modules] UserManagementModule`, read the way the two modules read it.
    pub(crate) fn read(config: &Config) -> Self {
        // 97 dereferences `Configs["Modules"]` with no null test, and Nini
        // answers null for a section the file does not hold, so the section's
        // absence is its own answer and not the base module's default.
        if !config.section_names().any(|name| name == "Modules") {
            return Self::NoSection;
        }
        match config.get("Modules", "UserManagementModule") {
            // 97 with 113: the base module's default is its own name, so an
            // absent key enables it, and 48 with 59: the hypergrid module's
            // default is null, so the same key leaves it off.
            None | Some("BasicUserManagementModule") => Self::Basic,
            Some("HGUserManagementModule") => Self::Hypergrid,
            Some(_) => Self::Disabled,
        }
    }
}

/// Who may save a script: `PermissionsModule.UserSet` (70-74), the two values
/// `allowed_script_editors` names, and all the region needs of it, because
/// `CanEditScript` (1426) tests nothing but `== UserSet.Administrators`. The
/// shipped `[Permissions]` block carries the key commented out with `all` as
/// its documented default (`RegionServerDefaults.ini` 599-603), so `All` is
/// what a stock region answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScriptEditors {
    All,
    Administrators,
}

impl ScriptEditors {
    /// `ParseUserSetConfigSetting` (`PermissionsModule.cs` 583-610) for
    /// `allowed_script_editors`: the sections 587-588 names, read by
    /// `Util.GetConfigVarFromSections`, which documents the latter as
    /// overwriting the former (`Util.cs` 2140-2174), so `[Permissions]` over
    /// `[Startup]`; the default spelled as its own name; `gods` folded into
    /// `Administrators` before the match (592-593); the parse at 598, which is
    /// `Enum.Parse` over the enum at 70-74 and answers what
    /// [`parses_as_administrators`] records; and anything it throws on left at
    /// the default behind the pin's error log (600-605). A value the pin cannot
    /// parse therefore does not stop the region here either, which is why this
    /// reads no `Result` where [`permission_flag`] does.
    ///
    /// The value is carried **verbatim**, and so is the walk. A section that
    /// holds the key answers it whatever it holds, an empty value included, and
    /// a section that does not hold it is skipped — which is what Nini 0.9.2.16
    /// does, measured over the pinned package: `Configs["Permissions"]
    /// .GetString(key, carried)` answers the stored value, `""` for `key =` in a
    /// file and for `Set(key, "")`, and the default only when the key is absent.
    /// Two reads of that rule decide an answer here, and [`nonempty`] gets both
    /// wrong. It trims, so it would hand 592-593 a padded `gods` where the fold
    /// compares the whole setting exactly and a padded one does not fold; and it
    /// filters the blank, so it would read `key =` in `[Permissions]` as no key
    /// at all and let `[Startup]` answer underneath — the opposite of 588's
    /// overwrite, and `Administrators` where the pin answers `All`. The trim
    /// belongs to the parse, which [`parses_as_administrators`] applies to the
    /// parts and not to the setting.
    pub(crate) fn read(config: &Config) -> Self {
        let raw = config
            .get("Permissions", "allowed_script_editors")
            .or_else(|| config.get("Startup", "allowed_script_editors"))
            .unwrap_or("All");
        if parses_as_administrators(raw) {
            Self::Administrators
        } else {
            Self::All
        }
    }
}

/// Whether `Enum.Parse(typeof(UserSet), rawSetting, true)` at
/// `PermissionsModule.cs` 598 answers `Administrators`, reduced to the one bit
/// the region reads: 1426 tests nothing but `== UserSet.Administrators`, so
/// every other outcome — `All`, a number that names no member such as `2` or
/// `-1`, and the default a thrown parse leaves behind at 600-605 — is the
/// permissive `All`. The enum carries the two values at 70-74, and the fold at
/// 592-593 turns any case of `gods` into the name `Administrators` before the
/// parse sees it, on the whole setting and not on a part of it: a padded `gods`
/// does not fold, and neither does `gods,All`.
///
/// The grammar is the pinned runtime's own, measured on the `net10.0` the pin
/// builds against (`Directory.Build.props` 3) with the pin's fold and parse and
/// recorded value by value in the `user_set_parse` section of
/// `fixtures/viewer-bakes/cases.json`:
///
/// * the parse trims the whitespace around the value and around every part of a
///   list, so `Administrators`, ` administrators ` and a leading tab all reach
///   it. That trim is the parse's and not the read's: the fold above sees the
///   setting exactly as the walk carried it, padded and blank included, which is
///   why ` gods ` and `GODS\n` are recorded as `All` while ` administrators ` is
///   recorded as `Administrators`;
/// * a single value is a name in any case, or a signed decimal naming a value by
///   its number — `1`, `01`, `+1` and any number of leading zeros reach
///   `Administrators`, while `0`, `-0`, `2`, `-1` and `2147483647` reach `All`
///   and `2147483648` overflows the enum's signed 32-bit underlying type;
/// * a comma-separated list is names only and the parse combines them, so it
///   answers `Administrators` when every part is a name and any part is that
///   one: `All,Administrators`, `Administrators,All`, `all,administrators` and
///   `All , Administrators` all do, while `All,All` and `All,all` do not.
///
/// Everything else throws and leaves the default: a number among the parts of a
/// list (`1,1`, `Administrators,1`, `1,Administrators`), a part that is no name
/// at all (`YEngine,All`, `one,All`), an empty part (`,`, `All,`, `,All`,
/// `All,,Administrators`), a form that is neither a name nor a decimal (`0x1`,
/// `1_0`, `1.0`, `1e0`, `one`, `true`, `false`, `null`), a digit run past the
/// signed 32-bit range, and a non-ASCII digit or letter.
fn parses_as_administrators(raw: &str) -> bool {
    let folded = if raw.eq_ignore_ascii_case("gods") {
        "Administrators"
    } else {
        raw
    };
    // `split` always yields at least one part, so this is the whole value when
    // there is no comma and the parts of a list when there is.
    let parts: Vec<&str> = folded.split(',').map(str::trim).collect();
    if let [only] = parts.as_slice() {
        return is_administrator_name(only)
            // A single value may also be a number, and the enum's underlying
            // type is the signed 32-bit one, so only 1 among them answers.
            || only.parse::<i32>().is_ok_and(|value| value == 1);
    }
    // A list is names only and the parse combines them.
    parts.iter().all(|part| is_enum_name(part))
        && parts.iter().any(|part| is_administrator_name(part))
}

/// Whether `part` is one of the two names the enum declares (70-74), compared
/// without regard to case as the parse at 598 does.
fn is_enum_name(part: &str) -> bool {
    part.eq_ignore_ascii_case("All") || is_administrator_name(part)
}

fn is_administrator_name(part: &str) -> bool {
    part.eq_ignore_ascii_case("Administrators")
}

/// The two `[EstateManagement]` ignore keys, as
/// `EstateManagementModule.Initialise` reads them (EstateManagementModule.cs
/// 88-97): with the section present each key defaults to true, and without it
/// the module's fields keep their initializer, false (60-61). `RegionLoaded`
/// (118-124) sets `EstateSettings.DoDenyMinors`/`DoDenyAnonymous` to their
/// negations, and the estate row's stored bits answer through the getters
/// `DoDenyMinors && m_DenyMinors` (EstateSettings.cs 236-239, 156-159), so the
/// region enforces a stored bit only when its ignore is false. The section is
/// read under its own name only — no `[Startup]` or `[Permissions]` fallback,
/// which `permission_flag` below models for the keys the module reads through
/// `GetConfigVarFromSections`. Only `true` and `false` are accepted, as the
/// other ini booleans here are.
fn estate_access_ignores(config: &Config) -> Result<(bool, bool), RegionConfigError> {
    if !config
        .section_names()
        .any(|name| name == "EstateManagement")
    {
        return Ok((false, false));
    }
    let minors = estate_ignore_key(config, "IgnoreEstateMinorAccessControl")?;
    let anonymous = estate_ignore_key(config, "IgnoreEstatePaymentAccessControl")?;
    Ok((minors, anonymous))
}

fn estate_ignore_key(config: &Config, key: &'static str) -> Result<bool, RegionConfigError> {
    match nonempty(config, "EstateManagement", key) {
        None => Ok(true),
        Some(text) => match text.to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(value("EstateManagement", key, "expected true or false")),
        },
    }
}

/// `[EstateManagement] AllowRegionRestartFromClient`, as
/// `EstateManagementModule.Initialise` reads it (EstateManagementModule.cs
/// 59, 84-96). Unlike the two ignore keys above, the field's initializer and
/// the `GetBoolean` default are both true, so the key is true without the
/// section as well as with it and an absent key; only an explicit `false` in a
/// present section turns the viewer's `restart` off. The section is read under
/// its own name only, as the pin's `source.Configs["EstateManagement"]` does.
fn allow_region_restart_from_client(config: &Config) -> Result<bool, RegionConfigError> {
    if !config
        .section_names()
        .any(|name| name == "EstateManagement")
    {
        return Ok(true);
    }
    match nonempty(config, "EstateManagement", "AllowRegionRestartFromClient") {
        None => Ok(true),
        Some(text) => match text.to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(value(
                "EstateManagement",
                "AllowRegionRestartFromClient",
                "expected true or false",
            )),
        },
    }
}

/// The `[Dwell]` section's `DwellModule` key, as
/// `DefaultDwellModule.Initialise` reads it (`DwellModule.cs` 52-63):
/// without the section the module's `m_Enabled` keeps its field initializer
/// false (40), and with it the key reads through `GetString("DwellModule",
/// "DefaultDwellModule")`, so an absent key enables the module and any other
/// value disables it. A string comparison, so no key value can fail the
/// parse. The section is read under its own name only, as the pin's
/// `m_Config.Configs["Dwell"]` does.
fn dwell_module_enabled(config: &Config) -> bool {
    if !config.section_names().any(|name| name == "Dwell") {
        return false;
    }
    match config.get("Dwell", "DwellModule") {
        None => true,
        Some(text) => text == "DefaultDwellModule",
    }
}

/// `[Messaging] MessageTransferModule`'s two selecting values: the `Name` of
/// each module that implements `IMessageTransferModule`, read by their own
/// `Initialise` and each disabling itself when the key names the other or a
/// third module (`MessageTransferModule.cs` 74-77, `HGMessageTransferModule.cs`
/// 65-77). [`crate::offline_message`] reads this list, because the addon's
/// `RegionLoaded` (98-110) asks the scene for the interface and stays off only
/// when nothing registered one — the same question the lure gate above answers,
/// and not the one `Messaging::enabled` answers, because that key asks whether
/// *one* module is on. `hg_arrival.rs` holds its own narrower pair for the
/// arrival's transfer gate, which needs the grid send and not merely a
/// registered interface.
pub(crate) const TRANSFER_MODULES: [&str; 2] = ["MessageTransferModule", "HGMessageTransferModule"];
/// `[Messaging] MessageTransferModule`'s selecting value for the hypergrid
/// module: `HGMessageTransferModule.Name` (`HGMessageTransferModule.cs`
/// 115-118), the second of `TRANSFER_MODULES`. [`crate::instant_message_door`]'s
/// offline arm compares the key against this once at construction, because the
/// hypergrid module's `SendInstantMessage` (125-204) decides the recipient's
/// grid at 173 and raises the undeliverable event at 199-200 only after a
/// failed send to a local-grid user — so under that selection the arm leaves
/// the store untouched while the routing outcome is unknown (Q869's
/// review-fix round).
pub(crate) const HG_TRANSFER_MODULE: &str = "HGMessageTransferModule";
/// `[Messaging] LureModule`'s selecting value for the local module:
/// `LureModule.Name` (125-128). `HGLureModule`'s `Initialise` (55-64) reads the
/// same key with an empty default, so the two never select together.
const LURE_MODULE: &str = "LureModule";
/// `[Messaging] InstantMessageModule`'s selecting value for this module:
/// `InstantMessageModule.Name` (123-126), which is also the `GetString` default
/// at 58-60, so an absent key selects it and any other value does not.
const INSTANT_MESSAGE_MODULE: &str = "InstantMessageModule";
/// `[Messaging] InventoryTransferModule`'s selecting value. The comparison at
/// 58-60 is against this literal twice and not against the module's own `Name`
/// (113-116), which answers "InventoryModule" — a module loaded under one name
/// and selected under another, so the two strings are not interchangeable and
/// neither is derived from the other here.
const INVENTORY_TRANSFER_MODULE: &str = "InventoryTransferModule";

/// The `[Messaging]` section's two keys, as `LureModule` reads them: the
/// section must exist, `LureModule` must be absent or `LureModule`
/// (`LureModule.cs` 50-56, whose `GetString` default is the module's own
/// name), and `MessageTransferModule` must be absent or name one of the two
/// modules that register `IMessageTransferModule`, because `RegionLoaded`
/// (74-96) disables the lure module and unsubscribes it (89-93) when the
/// request at 82 answers null. All three comparisons are strings, so no key
/// value can fail the parse. The section is read under its own name only, as
/// the pin's `config.Configs["Messaging"]` does.
fn lure_module_enabled(config: &Config) -> bool {
    if !config.section_names().any(|name| name == "Messaging") {
        return false;
    }
    if !matches!(
        config.get("Messaging", "LureModule"),
        None | Some(LURE_MODULE)
    ) {
        return false;
    }
    match config.get("Messaging", "MessageTransferModule") {
        None => true,
        Some(text) => TRANSFER_MODULES.contains(&text),
    }
}

/// `[Messaging] InstantMessageModule`'s selecting value: the module's own name,
/// which is `InstantMessageModule.Name` (123-126) and the `GetString` default at
/// 58-60. `Initialise` (54-64) leaves `m_enabled` false when the key names
/// anything else, and `RegionLoaded` (76-79) then returns before the client
/// subscription at 95, so `OnClientConnect` (110-112) never registers
/// `OnInstantMessage` and no viewer packet reaches the module.
///
/// The section check is the opposite of [`lure_module_enabled`]'s: here it is the
/// pin's own guard around the whole selection (56), so a region with no
/// `[Messaging]` section keeps the module, and only a section that names another
/// module turns it off. An empty value is the empty string and not the
/// `GetString` default, as the lure module's key reads.
fn instant_message_module_enabled(config: &Config) -> bool {
    if !config.section_names().any(|name| name == "Messaging") {
        return true;
    }
    matches!(
        config.get("Messaging", "InstantMessageModule"),
        None | Some(INSTANT_MESSAGE_MODULE)
    )
}

/// `PrimLimitsModule.Initialise` (56-68) over the controller's own gate
/// (`RegionModulesControllerPlugin.cs` 155, 260, 353): the module is enabled
/// when its name is in `permissionmodules` **and** `[Modules]` has not disabled
/// it with `Setup_PrimLimitsModule`. A module the controller did not load never
/// reaches `Initialise`, and one it loaded sets `m_enabled` on membership alone,
/// so the two conditions together are the flag `AddRegion` (74-86) tests before
/// it registers `OnRezObject`.
///
/// [`StaffPermissions::read`] walks the same list and the same key for the same
/// name (2859-2861) and answers a three-valued mode for
/// `DefaultPermissionsModule`; the enum cannot carry a second module's bit, so
/// this reads the two keys again rather than widen it. The one combination that
/// read refuses under secure loading — listed and disabled, which
/// `StaffPermissions::read` 2864-2866 answers `MissingPermissionModule` for —
/// answers false here, and startup has already stopped on it by then.
fn prim_limits_module_enabled(config: &Config) -> bool {
    let modules = config
        .get("Permissions", "permissionmodules")
        .or_else(|| config.get("Startup", "permissionmodules"))
        .unwrap_or("DefaultPermissionsModule");
    modules.split(',').map(str::trim).any(|name| {
        name == "PrimLimitsModule"
            && config.get("Modules", "Setup_PrimLimitsModule") != Some("disabled")
    })
}

/// `[Permissions]` overwrites `[Startup]`, as `GetConfigVarFromSections` does.
/// A missing key keeps `default`. Only `true` and `false` are accepted.
fn permission_flag(
    config: &Config,
    key: &'static str,
    default: bool,
) -> Result<bool, RegionConfigError> {
    let permissions = nonempty(config, "Permissions", key);
    let startup = nonempty(config, "Startup", key);
    let (section, raw) = if permissions.is_some() {
        ("Permissions", permissions)
    } else {
        ("Startup", startup)
    };
    match raw {
        None => Ok(default),
        Some(text) => match text.to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(value(section, key, "expected true or false")),
        },
    }
}

/// `PermissionsModule.ParseUserSetConfigSetting` (583-608 at Pin10) for the
/// `allowed_script_editors` key, which moves `m_allowedScriptEditors` from its
/// `UserSet.All` initializer (102, 177-178) and whose only test in the module is
/// `CanEditScript`'s `== UserSet.Administrators` (1426-1427).
///
/// The key is read through `Util.GetConfigVarFromSections` over
/// `{"Startup", "Permissions"}` (178), and that walk lets a later section
/// overwrite an earlier one (`Util.cs` 2154-2174), so `[Permissions]` wins when
/// it holds the key and `[Startup]` otherwise — the order [`permission_flag`]
/// gives for the booleans. A value the two-value enum (70-74) does not hold logs
/// an error and keeps the default (596-604), so an unreadable key leaves the
/// region admitting every owner and does **not** stop startup, unlike
/// [`permission_flag`]'s false answer. For the same reason the value is read raw
/// rather than through [`nonempty`]: reading an empty value as absent would let
/// `[Startup]` answer where 2163 has `[Permissions]` overwrite it.
///
/// What the parse answers is recorded rather than restated.
/// `fixtures/permissions/script-editors.json` is written by
/// `cargo xtask permissions generate` from the pin's own `Initialise` and
/// `CanEditScript`, and `script_editors_setting_matches_the_recorded_parse` in
/// this file's tests reads that recording back through this function, so the
/// conversion is compared against the pin and not against a reading of it.
fn script_editors_admins_only(config: &Config) -> bool {
    let raw = config
        .get("Permissions", "allowed_script_editors")
        .or_else(|| config.get("Startup", "allowed_script_editors"));
    raw.is_some_and(user_set_is_administrators)
}

/// `PermissionsModule.m_allowedScriptCreators`'s one question the region asks
/// of it: `CanCreateObjectInventory` (2463-2467) compares the field against
/// `UserSet.Administrators` and nowhere else, so a text the parse throws on
/// (596-604, which keeps the default at 96) and a text that parses to `All` both
/// leave an LSL item admitted.
///
/// The key is `allowed_script_creators` (175-176), read by the same
/// `ParseUserSetConfigSetting` (583-610) over the same two sections as
/// `allowed_script_editors`, so the walk is the one above documents and the
/// answer to the same question is [`user_set_is_administrators`]'s. The four
/// forms that reach the value 1 are measured there and recorded in
/// `fixtures/permissions/script-editors.json`, and that recording covers this
/// key with it: the pin reads both through one function and one enum, and
/// `the_script_editors_key_reads_the_pins_alias_and_its_two_sections` reads the
/// table back through that conversion while
/// `the_script_creators_key_reads_the_pins_alias_and_its_two_sections` reads the
/// walk back through this one. What the pin's *gate* answers for the two keys is
/// a different question and is recorded separately, by the permissions oracle
/// into the same fixture, because 1426 and 2465 do not answer it the same way.
///
/// What differs between the two keys is the gate, not the parse. 1426 exempts an
/// administrator from `m_allowedScriptEditors` and 2465 does not exempt one from
/// `m_allowedScriptCreators`, so a region that sets both keys to `gods` admits
/// an operator to the script checkbox and refuses them a new script. That is
/// [can-create-object-inventory-refuses-administrators](../../../docs/tranquillity-bugs/can-create-object-inventory-refuses-administrators.md),
/// and the scene ports it as the pin has it rather than as its sibling has it.
///
/// The field's other reader is Q912's link leg: `Scene.Inventory.cs` 1812 asks
/// `Permissions.CanCreateUserInventory`, which is this module's 2478-2488 behind
/// the facade at `Scene.Permissions.cs` 1185-1197, and whose 2484 spares an
/// administrator. The same key therefore admits an operator to the link and
/// refuses them the new script.
fn script_creators_admins_only(config: &Config) -> bool {
    let raw = config
        .get("Permissions", "allowed_script_creators")
        .or_else(|| config.get("Startup", "allowed_script_creators"));
    raw.is_some_and(user_set_is_administrators)
}

/// `ParseUserSetConfigSetting`'s answer to the one question the module asks of
/// it: 1426-1427 compares `m_allowedScriptEditors` against
/// `UserSet.Administrators` and nowhere else, so a text the parse throws on
/// (596-604, which keeps the default) and a text that parses to `All` need no
/// separate answer here — both leave the owner admitted.
///
/// The four forms that reach the value 1, measured on the pin's own runtime and
/// recorded in `fixtures/permissions/script-editors.json`:
///
/// * the alias at 590-593 compares `"gods"` after `ToLower` on the text **as
///   read**, so ` gods ` is not the alias and falls through to the parse, where
///   `gods` is neither a name of the enum nor a number. The comparison below is
///   ASCII and not `ToLower`'s, which for this target and no other agrees with
///   it;
/// * the comma-separated name list, which `Enum.Parse` (598) also accepts: a
///   text holding a `,` is read as a list of the enum's member names and their
///   values combined, so `All, Administrators` is 1 and 1426-1427 refuses the
///   ordinary owner exactly as the bare name does. Each part is matched as a
///   name only — never as a number — after trimming whitespace on both sides,
///   and a part that is empty or no member of the two-value enum (70-74) throws
///   at 598, so `1, 1`, `All, Maybe` and `All,` keep the default and leave the
///   gate open. [`user_set_comma_list_is_administrators`] holds that arm;
/// * the numeric arm of `Enum.Parse` (598) skips leading whitespace —
///   `Char.IsWhiteSpace`, the set Rust's [`char::is_whitespace`] gives — then
///   takes an optional sign, ASCII digits and leading zeros, and the result must
///   fit `Int32`, so `1`, ` 1 `, `01`, `+1` and `0000001` are 1 while
///   `2147483648` throws. Trailing whitespace beyond the ASCII set is not taken,
///   so `1\u{A0}` throws. A text holding a `,` never reaches this arm: the list
///   arm above has already answered it, and a number is not a name the list
///   accepts either way;
/// * otherwise the name arm matches case-insensitively after trimming whitespace
///   on both sides, so `Administrators` and ` ADMINISTRATORS ` are 1 and `All`
///   is not.
fn user_set_is_administrators(raw: &str) -> bool {
    if raw.eq_ignore_ascii_case("gods") {
        return true;
    }
    if raw.contains(',') {
        return user_set_comma_list_is_administrators(raw);
    }
    let head = raw.trim_start_matches(char::is_whitespace);
    match int32_text(head) {
        Some((value, rest)) if is_ascii_whitespace(rest) => value == 1,
        _ => head
            .trim_matches(char::is_whitespace)
            .eq_ignore_ascii_case("administrators"),
    }
}

/// The comma-separated name list's arm of `Enum.Parse` (598), for the texts that
/// reach it: `raw` holds at least one `,`, and the question is still the one
/// 1426-1427 asks, whether the parsed value is `UserSet.Administrators`.
///
/// The parse reads such a text as a list of member names and combines their
/// values, so `All, Administrators` and `Administrators, All` are both 1 and
/// `All, All` is 0. Every part is matched as a **name** and never as a number,
/// case-insensitively after trimming whitespace on both sides — the same
/// `Char.IsWhiteSpace` set [`char::is_whitespace`] gives and the same trimming
/// the name arm below does. A part that is empty, or neither name of the
/// two-value enum at 70-74, throws at 598; 596-604 logs it and keeps the
/// default, which 1426 reads the same way it reads any value that is not
/// `Administrators`, so this answers false for the whole text.
///
/// The accumulation is the parse's own and not a search for one name: `All`
/// contributes 0 and `Administrators` contributes 1, and the answer is whether
/// what the two combine to is 1. With the enum holding only those two values
/// that is the same question as "does any part name `Administrators`", and the
/// loop is written as the combination so a pin move that widens the enum reads
/// here as a changed arm rather than as a coincidence.
///
/// Nothing here allocates and nothing recurses: the text is walked once, one
/// part at a time, and the only state is the combined value. The size that comes
/// from outside is the key's own length, which the read at
/// [`script_editors_admins_only`] has already taken and which the walk neither
/// copies nor extends, so this arm adds no bound of its own to report.
fn user_set_comma_list_is_administrators(raw: &str) -> bool {
    /// `UserSet.Administrators` (70-74): the second of the enum's two values.
    const ADMINISTRATORS: i128 = 1;
    let mut combined = 0i128;
    for part in raw.split(',') {
        let name = part.trim_matches(char::is_whitespace);
        if name.eq_ignore_ascii_case("administrators") {
            combined |= ADMINISTRATORS;
        } else if !name.eq_ignore_ascii_case("all") {
            // Empty, or a name the two-value enum does not hold: 598 throws and
            // 596-604 keeps the default, which is not `Administrators`.
            return false;
        }
    }
    combined == ADMINISTRATORS
}

/// The numeric arm's own parse, kept to what the gate can read: an optional
/// sign, then ASCII digits, returning the value and the text after them.
///
/// Overflow is not answered. A text too wide for `Int32` throws at 598 and
/// 596-604 keeps the default, which 1426 reads the same way it reads any value
/// that is not `Administrators`; and leading zeros do not widen a number, so the
/// only text wide enough to overflow here that still reads as 1 is one of zeros
/// followed by a 1, which `i128` holds.
fn int32_text(text: &str) -> Option<(i128, &str)> {
    let (negative, body) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    };
    let end = body
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(body.len());
    let (digits, rest) = body.split_at(end);
    if digits.is_empty() {
        return None;
    }
    let value = digits.trim_start_matches('0').parse::<i128>().ok()?;
    Some((if negative { -value } else { value }, rest))
}

/// `Int32.Parse`'s trailing whitespace, which is the ASCII set and no more: the
/// Unicode whitespace [`char::is_whitespace`] takes at the head of a text does
/// not close the numeric arm, and a text it does not close reaches the name arm
/// and is not a name.
fn is_ascii_whitespace(text: &str) -> bool {
    text.chars()
        .all(|c| matches!(c, '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' '))
}

fn nonempty<'a>(config: &'a Config, section: &str, key: &str) -> Option<&'a str> {
    config
        .get(section, key)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Connection and driver for the region object store. The driver is `StorageProvider`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectStore {
    pub connection: String,
    pub kind: ferroan_scene::ObjectStoreKind,
}

/// `[SimulationDataStore]` replaces `[DatabaseService]` for a key that is present.
/// A SQLite provider, a MySQL provider, a PostgreSQL provider, or a SQLite connection with no provider, is the object store.
fn object_store(config: &Config) -> Option<ObjectStore> {
    let mut provider = nonempty(config, "DatabaseService", "StorageProvider").map(str::to_owned);
    let mut connection = nonempty(config, "DatabaseService", "ConnectionString").map(str::to_owned);
    if config
        .get("SimulationDataStore", "StorageProvider")
        .is_some()
    {
        provider = nonempty(config, "SimulationDataStore", "StorageProvider").map(str::to_owned);
    }
    if config
        .get("SimulationDataStore", "ConnectionString")
        .is_some()
    {
        connection = nonempty(config, "SimulationDataStore", "ConnectionString").map(str::to_owned);
    }
    let connection = connection?;
    let kind = provider_kind(provider.as_deref(), &connection)?;
    Some(ObjectStore { connection, kind })
}

fn provider_kind(
    provider: Option<&str>,
    connection: &str,
) -> Option<ferroan_scene::ObjectStoreKind> {
    match provider {
        Some(provider) if provider.to_ascii_lowercase().contains("null") => None,
        Some(provider) if provider.to_ascii_lowercase().contains("sqlite") => {
            Some(ferroan_scene::ObjectStoreKind::Sqlite)
        }
        Some(provider) if provider.to_ascii_lowercase().contains("mysql") => {
            Some(ferroan_scene::ObjectStoreKind::Mysql)
        }
        Some(provider)
            if provider.to_ascii_lowercase().contains("pgsql")
                || provider.to_ascii_lowercase().contains("postgres") =>
        {
            Some(ferroan_scene::ObjectStoreKind::Postgres)
        }
        Some(_) => None,
        None if sqlite_connection(connection) => Some(ferroan_scene::ObjectStoreKind::Sqlite),
        None => None,
    }
}

fn sqlite_connection(connection: &str) -> bool {
    let lower = connection.to_ascii_lowercase();
    if lower.contains("uri=file:") {
        return !lower.contains("mode=memory");
    }
    lower.contains("data source=") && lower.contains("version=3") && !lower.contains("database=")
}

/// Later keys replace earlier ones. An empty value clears the string.
fn estate_provider(config: &Config) -> Option<ferroan_scene::ObjectStoreKind> {
    let mut provider = nonempty(config, "DatabaseService", "StorageProvider");
    if config.get("EstateDataStore", "StorageProvider").is_some() {
        provider = nonempty(config, "EstateDataStore", "StorageProvider");
    }
    let connection = estate_connection(config).unwrap_or_default();
    provider_kind(provider, &connection)
}

fn estate_connection(config: &Config) -> Option<String> {
    let mut current = None;
    for (section, key) in [
        ("DatabaseService", "ConnectionString"),
        ("DatabaseService", "EstateConnectionString"),
        ("EstateDataStore", "ConnectionString"),
    ] {
        if config.get(section, key).is_some() {
            current = nonempty(config, section, key).map(str::to_owned);
        }
    }
    current
}

struct ScaleSettings {
    clamp: Option<ferroan_scene::PrimScaleLimits>,
    physics: ferroan_scene::PhysicsScaleLimits,
}

/// Scene.cs and RegionInfo.cs at Pin8 c401bceecd: positive region sizes
/// override Startup; the region setting can enable the startup clamp.
/// Physical limits are always applied by ClampScale. The nonphysical pair is
/// also the ClampPrimSize pass when that flag is set.
fn scale_limits(
    server: &Config,
    regions: &Config,
    name: &str,
) -> Result<ScaleSettings, RegionConfigError> {
    fn size(
        config: &Config,
        section: &str,
        key: &'static str,
        default: f32,
    ) -> Result<f32, RegionConfigError> {
        config.get(section, key).map_or(Ok(default), |s| {
            s.trim()
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| value(section, key, "expected a finite number"))
        })
    }
    fn region_int(
        regions: &Config,
        name: &str,
        key: &'static str,
    ) -> Result<i32, RegionConfigError> {
        regions
            .get(name, key)
            .unwrap_or("0")
            .trim()
            .parse::<i32>()
            .map_err(|_| value(name, key, "expected an integer"))
    }
    let startup_min = size(server, "Startup", "NonPhysicalPrimMin", 0.001)?;
    let startup_max = size(server, "Startup", "NonPhysicalPrimMax", 256.0)?;
    let region_min = size(regions, name, "NonPhysicalPrimMin", 0.0)?;
    let region_max = region_int(regions, name, "NonPhysicalPrimMax")?;
    let startup_phys_min = size(server, "Startup", "PhysicalPrimMin", 0.01)?;
    let startup_phys_max = size(server, "Startup", "PhysicalPrimMax", 10.0)?;
    let region_phys_min = size(regions, name, "PhysicalPrimMin", 0.0)?;
    let region_phys_max = region_int(regions, name, "PhysicalPrimMax")?;
    let startup_clamp = boolean(server, "Startup", "ClampPrimSize")?;
    let region_clamp = boolean(regions, name, "ClampPrimSize")?;
    let min = if region_min > 0.0 {
        region_min
    } else {
        startup_min
    };
    let max = if region_max > 0 {
        region_max as f32
    } else {
        startup_max
    };
    let phys_min = if region_phys_min > 0.0 {
        region_phys_min
    } else {
        startup_phys_min
    };
    let phys_max = if region_phys_max > 0 {
        region_phys_max as f32
    } else {
        startup_phys_max
    };
    let nonphys_min = min.max(0.001);
    let nonphys_max = max.min(65536.0);
    Ok(ScaleSettings {
        clamp: (startup_clamp || region_clamp).then_some(ferroan_scene::PrimScaleLimits {
            min: nonphys_min,
            max: nonphys_max,
        }),
        physics: ferroan_scene::PhysicsScaleLimits {
            nonphys_min,
            nonphys_max,
            phys_min: phys_min.max(0.01),
            phys_max: phys_max.min(2048.0),
        },
    })
}

pub(crate) fn boolean(
    config: &Config,
    section: &str,
    key: &'static str,
) -> Result<bool, RegionConfigError> {
    boolean_or(config, section, key, false)
}

/// `[InterestManagement]` float. Absent uses `default`. A non-finite value
/// stops startup, as the other distance readers do.
fn interest_f32(
    config: &Config,
    key: &'static str,
    default: f32,
) -> Result<f32, RegionConfigError> {
    match config.get("InterestManagement", key) {
        None => Ok(default),
        Some(text) => text
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| value("InterestManagement", key, "expected a finite number")),
    }
}

/// `[Sounds] MaxDistance`, read the way `SoundModule.Initialise`
/// (`SoundModule.cs` 64–80) reads it: an absent section is 100.0f and so is an
/// absent key inside it, and `RegionServerDefaults.ini` 2957–2962 ships that
/// same 100.0. `ferroan_scene`'s own fallback for a scene with no region
/// installed is the same number.
///
/// The pin reads the key through Nini's `GetFloat`, which is not Rust's float
/// parser, so this reader matches the answer measured on the pin shape for
/// shape (`docs/found/Q610.md` F8; the shapes are recorded in the fixture).
/// A key that is not a number stops startup
/// as the other float keys do, and so does the bare `inf` family — `inf`,
/// `+inf`, `-inf` in any case — which the pin throws on but Rust's parser
/// answers as an infinity. The non-finite tokens the pin answers, `Infinity`,
/// `-Infinity`, `NaN` and an overflowing literal such as `1E+40`, are answered
/// here as the non-finite floats they spell, because the pin runs with them
/// and the frame's arithmetic is NaN- and infinity-safe the way
/// `SoundModule`'s is.
///
/// D243 in `docs/decisions/D243-the-sounds-maxdistance-reader.md` measured
/// the comma-grouped spellings the pin answers — `1,000` reads 1000 there,
/// and only a **leading** separator throws — and routed the fix to this row,
/// which Q613 applies and measures to completion: the fixture's
/// `max_distance` section carries the whole table now, including the four
/// spellings the decision left unmeasured (`1,2,3`, a bare `,`, `1,,` and a
/// comma inside an exponent) plus the two that bound where a separator lives
/// (`1.5,5` and `1,5e3`), and [`sounds_strip_thousands`] holds the reader to
/// all of them. D243 routed the trim axis here as well, and the measurement
/// answered with an asymmetric pair: the leading white set is the ASCII one
/// ([`sounds_leading_trim`]) while the trailing set is Unicode whitespace
/// plus NUL ([`sounds_value_trailing_trim`]) — `str::trim()`'s single Unicode
/// set on both ends was the divergence. `sounds_max_distance_matches_the_measured_nini_answers`
/// replays every recorded shape.
///
/// The section's `Module` key is read beside this one, as
/// [`sounds_module_enabled`] carries (Q613): the gate leaves `MaxDistance`
/// reading its own key whatever the module name says, which is the fixture's
/// `other_module` answer — disabled at 25.0.
fn sounds_max_distance(server: &Config) -> Result<f32, RegionConfigError> {
    match server.get("Sounds", "MaxDistance") {
        None => Ok(100.0),
        Some(text) => {
            let text = sounds_value_trailing_trim(sounds_leading_trim(text));
            // Rust parses the bare "inf" spellings the pin's Nini GetFloat
            // throws on (docs/found/Q610.md F8), so they are refused here as
            // the pin refuses them; everything else the parse answers, the pin
            // answers, non-finite included.
            let bare_inf = ["inf", "+inf", "-inf"]
                .iter()
                .any(|token| text.eq_ignore_ascii_case(token));
            if bare_inf {
                return Err(value("Sounds", "MaxDistance", "expected a number"));
            }
            // D243's direction with the measured domain: a comma is a
            // thousands grouping of the integer part alone.
            let numeric = sounds_strip_thousands(text)
                .ok_or_else(|| value("Sounds", "MaxDistance", "expected a number"))?;
            numeric
                .parse::<f32>()
                .ok()
                .ok_or_else(|| value("Sounds", "MaxDistance", "expected a number"))
        }
    }
}

/// D243's comma rule with the domain the fixture measured: a comma is a
/// thousands grouping inside the **integer part** — between the optional sign
/// and the first `.` or exponent marker — where it may sit anywhere, including
/// at the integer part's end (`1,` reads 1, `1,,024` reads 1024 and
/// `10,00,000` reads 1000000, the pin validating neither a separator's
/// position nor its group size). It may not be the integer part's first
/// character — `,5` and a bare `,` are the pin's FormatExceptions — and it is
/// not a digit separator anywhere else: `1.5,5` (after the decimal point) and
/// `1e1,0` (inside the exponent) throw there while `1,5e3` reads 15000.
/// `None` is a refused spelling.
fn sounds_strip_thousands(text: &str) -> Option<String> {
    let sign_len = usize::from(text.starts_with(['+', '-']));
    let body = &text[sign_len..];
    // The leading-separator refusal, after the sign: the pin's parser takes a
    // sign and then a digit, so `,5` dies there exactly as a bare `,` does.
    if body.starts_with(',') {
        return None;
    }
    let split = body.find(['.', 'e', 'E']).unwrap_or(body.len());
    let (integer, rest) = body.split_at(split);
    // A comma past the integer part is a refused spelling, not a grouping.
    if rest.contains(',') {
        return None;
    }
    let mut numeric = String::with_capacity(text.len());
    numeric.push_str(&text[..sign_len]);
    numeric.extend(integer.chars().filter(|c| *c != ','));
    numeric.push_str(rest);
    Some(numeric)
}

/// The module name `SoundModule.Initialise` (75–78) compares the `[Sounds]
/// Module` key against: the assembly file name plus the type name, which for
/// the pinned build is `OpenSim.Region.CoreModules.dll:SoundModule` — the
/// string the oracle records as `module_name` and the shipped
/// `RegionServerDefaults.ini` 2957–2962 sets. Ferroan has no assembly of that
/// name; the constant is the comparison's other side, and the row's
/// "The shipped module name and the 100 m default match" is this pair plus
/// [`sounds_max_distance`]'s 100.
const SOUNDS_MODULE_NAME: &str = "OpenSim.Region.CoreModules.dll:SoundModule";

/// The `[Sounds] Module` gate (Q613): `Initialise` 75–78 takes `Enabled` from
/// the string comparison, not from the section's presence, so an absent
/// section **and** an absent key both leave the module on — the key's default
/// is the compared name — and another module's name turns it off while its
/// own `MaxDistance` still reads. [`RegionConfig::sound_enabled`] carries the
/// answer and the module's own doors in the frame gate on it, as
/// `RegionLoaded` 89–98's unregistered module does; the gain change is the
/// pin's one exception and carries no gate — `llAdjustSoundVolume`
/// (`LSL_Api.cs` 7379–7383) calls the part's `AdjustSoundGain` with no
/// module check (docs/found/Q613.md F7).
///
/// The trim is the measured one and is **not** the float reader's: the
/// comparison has no parser behind it, so the trailing set is Unicode
/// whitespace alone ([`sounds_module_trailing_trim`]) — `module_nbsp_suffix`
/// and `module_en_space_suffix` compare equal while `module_nul_suffix`, with
/// the NUL only the float path's parser eats, answers disabled — and the
/// leading set is the ASCII one both readers share ([`sounds_leading_trim`],
/// `module_tab_prefix` against `module_nbsp_prefix`). The fixture's
/// `other_module` shape and the five `module_*` spellings are the recorded
/// answers, replayed by `the_sounds_module_gate_answers_as_the_pin_did`.
fn sounds_module_enabled(server: &Config) -> bool {
    match server.get("Sounds", "Module") {
        None => true,
        Some(value) => {
            sounds_module_trailing_trim(sounds_leading_trim(value)) == SOUNDS_MODULE_NAME
        }
    }
}

/// The leading white set Nini's value readers trim — both `[Sounds]` readers
/// and the `[LandManagement]` height reader (Q704) — measured at the pin:
/// U+0009 through U+000D and U+0020 — the set D243 recorded for the integer
/// path and the float path's own spellings confirm (`vt_prefix`, `tab_prefix`
/// and `leading_space` read 42.5, while `nbsp_prefix`, `nul_prefix`,
/// `en_space_prefix` and `nel_prefix` all throw FormatException with their
/// character still in the message). `str::trim()`'s Unicode set is **wider**
/// than this and was the divergence D243 routed here: a leading NBSP reads
/// 42.5 under `trim()` and throws at the pin.
fn sounds_leading_trim(text: &str) -> &str {
    let start = text
        .find(|c: char| !matches!(c, '\t'..='\r' | ' '))
        .unwrap_or(text.len());
    // The set is ASCII, so `start` is a char boundary.
    &text[start..]
}

/// The trailing white set the float readers trim — `MaxDistance` and the
/// `[LandManagement]` height reader (Q704): Unicode whitespace
/// plus NUL, both measured. Nini's own value trim answers the Unicode half —
/// the `module_*` shapes run the `Module` key through a bare `==` with no
/// parser behind it, and `module_nbsp_suffix` and `module_en_space_suffix`
/// still compare equal while `module_nul_suffix` does not — and the float
/// path's parser adds the trailing NUL (`nul_suffix` reads 42.5). The
/// fixture's `nbsp_suffix`, `en_space_suffix`, `nel_suffix` and `tab_suffix`
/// hold the reader to the pair.
fn sounds_value_trailing_trim(text: &str) -> &str {
    // The walk hands the last out-of-set char's index and its `len_utf8`
    // together, so the end is a char boundary by construction: no slice can
    // start mid-char, and the invariant needs no `expect` to state it.
    let end = text
        .char_indices()
        .rev()
        .find(|&(_, c)| !(c.is_whitespace() || c == '\0'))
        .map(|(index, c)| index + c.len_utf8())
        .unwrap_or(0);
    &text[..end]
}

/// The trailing white set the `Module` gate trims: Unicode whitespace and
/// **not** NUL — the comparison the pin runs has no parser behind it to eat a
/// trailing NUL, and `module_nul_suffix` records the module off for exactly
/// that spelling. A gate that trimmed NUL here would answer enabled where the
/// pin answers disabled.
fn sounds_module_trailing_trim(text: &str) -> &str {
    // The same boundary-by-construction walk as
    // [`sounds_value_trailing_trim`], over the narrower set: whitespace only,
    // NUL standing.
    let end = text
        .char_indices()
        .rev()
        .find(|&(_, c)| !c.is_whitespace())
        .map(|(index, c)| index + c.len_utf8())
        .unwrap_or(0);
    &text[..end]
}

/// `UseSceneBackup` defaults true. `UpdateStorageEveryNFrames` defaults to 200.
/// A value outside 1..=`MAX_BACKUP_FRAMES` stops startup. The second counts are
/// `GetLong` results multiplied by 10_000_000. Overflow stops startup.
fn backup_policy(server: &Config) -> Result<ferroan_scene::BackupPolicy, RegionConfigError> {
    let use_backup = boolean_or(server, "Startup", "UseSceneBackup", true)?;
    let every_n_frames = match server.get("Startup", "UpdateStorageEveryNFrames") {
        None => ferroan_scene::DEFAULT_BACKUP_FRAMES,
        Some(text) => {
            let configured = text.trim().parse::<i64>().map_err(|_| {
                value(
                    "Startup",
                    "UpdateStorageEveryNFrames",
                    "expected a signed integer",
                )
            })?;
            ferroan_scene::backup_interval(configured).map_err(|_| {
                value(
                    "Startup",
                    "UpdateStorageEveryNFrames",
                    "expected a frame count from 1 to 1000000",
                )
            })?
        }
    };
    let min_ticks = persist_ticks(
        server,
        "MinimumTimeBeforePersistenceConsidered",
        ferroan_scene::DEFAULT_MIN_SECONDS,
    )?;
    let max_ticks = persist_ticks(
        server,
        "MaximumTimeBeforePersistenceConsidered",
        ferroan_scene::DEFAULT_MAX_SECONDS,
    )?;
    Ok(ferroan_scene::BackupPolicy {
        use_backup,
        periodic: true,
        every_n_frames,
        min_ticks,
        max_ticks,
    })
}

/// The linkset capacity `LinkPartsToGroup` refuses a merge against:
/// `[Startup] LinksetPrims`, default 0 (`Scene.cs` 1048, `GetInt` with the
/// field's zero initial value), replaced by the region's own `LinksetPrims`
/// when that reads positive — `RegionInfo` reads it from the region's
/// Regions.ini section with a 0 default (`RegionInfo.cs` 683) and `Scene.cs`
/// 1049–1051 overrides the startup capacity with it. A value that is not a
/// signed 32-bit integer stops startup, as each `GetInt` throws; a negative
/// one reads 0, as the C# `> 0` gate does (Q71).
fn linkset_prims(server: &Config, regions: &Config, name: &str) -> Result<u32, RegionConfigError> {
    // The pin parses the region section first: `RegionInfo` reads its
    // section's `LinksetPrims` when the region config loads (`RegionInfo.cs`
    // 683, the `RegionInfo` built at `OpenSim.cs` 727 before `CreateRegion`
    // hands it to the `Scene` constructor that reads `[Startup]` at
    // `Scene.cs` 1048), so a bad region value throws before the startup key
    // is read. This function resolves the startup default first and then
    // applies the region override, matching the value resolution at
    // `Scene.cs` 1048–1051; with both values bad it names the startup key
    // where the pin's throw names the region section. Both stop startup
    // either way (docs/found/Q71.md, 10 December review NIT).
    let startup = match server.get("Startup", "LinksetPrims") {
        None => 0,
        Some(text) => text
            .trim()
            .parse::<i32>()
            .map_err(|_| value("Startup", "LinksetPrims", "expected a signed integer"))?,
    };
    let region = match regions.get(name, "LinksetPrims") {
        None => 0,
        Some(text) => csharp_int(text)
            .ok_or_else(|| value(name, "LinksetPrims", "expected a signed 32-bit integer"))?,
    };
    let effective = if region > 0 { region } else { startup };
    Ok(u32::try_from(effective).unwrap_or(0))
}

fn persist_ticks(
    server: &Config,
    key: &'static str,
    default_seconds: i64,
) -> Result<i64, RegionConfigError> {
    let seconds = match server.get("Startup", key) {
        None => default_seconds,
        Some(text) => text
            .trim()
            .parse::<i64>()
            .map_err(|_| value("Startup", key, "expected a signed integer"))?,
    };
    seconds
        .checked_mul(ferroan_scene::TICKS_PER_SECOND)
        .ok_or_else(|| {
            value(
                "Startup",
                key,
                "expected a persistence window that fits in ticks",
            )
        })
}

/// The region's engine layout for the script start's routing (see
/// [`RegionConfig::script_engines`]). Each engine reads `Enabled` only from
/// its own section, and an absent section or key leaves it unloaded
/// (`XMREngine.cs` 196-204, `PhloxEngine.cs` 251-258).
pub(crate) fn script_engines(
    server: &Config,
) -> Result<ferroan_scene::EngineLayout, RegionConfigError> {
    let default_engine = server
        .get("Startup", "DefaultScriptEngine")
        .unwrap_or("YEngine");
    let yengine = boolean(server, "YEngine", "Enabled")?;
    let phlox = boolean(server, "InWorldz.Phlox", "Enabled")?;
    Ok(ferroan_scene::EngineLayout::from_region(
        default_engine,
        yengine,
        phlox,
    ))
}

/// `[InWorldz.Phlox] AllowGodFunctions`, else `[YEngine]
/// AllowGodFunctions`, else false (Q496, D222).
///
/// `PhloxEngine.cs` 294-298 reads the two sections in that order and the
/// shipped ini carries neither key uncommented (`RegionServerDefaults.ini`
/// 2431 and 2538-2539 under `[YEngine]` and `[InWorldz.Phlox]`, with 2171
/// noting the key is read from `[YEngine]`), so a stock region refuses
/// every god function. C# evaluates the fallback eagerly — the second
/// argument of `GetBoolean` is an argument — so a malformed `[YEngine]`
/// value stops startup even where `[InWorldz.Phlox]` answers it; this read
/// does the same, and a value other than true or false is an error in
/// either section as `boolean_or` makes it.
fn allow_god_functions(server: &Config) -> Result<bool, RegionConfigError> {
    let yengine = boolean_or(server, "YEngine", "AllowGodFunctions", false)?;
    boolean_or(server, "InWorldz.Phlox", "AllowGodFunctions", yengine)
}

pub(crate) fn boolean_or(
    config: &Config,
    section: &str,
    key: &'static str,
    default: bool,
) -> Result<bool, RegionConfigError> {
    let Some(text) = config.get(section, key) else {
        return Ok(default);
    };
    match text.to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(value(section, key, "expected true or false")),
    }
}

fn optional_uri(
    config: &Config,
    section: &str,
    key: &'static str,
) -> Result<String, RegionConfigError> {
    match config
        .get(section, key)
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        None => Ok(String::new()),
        Some(text) => {
            check_uri(text).map_err(|reason| value(section, key, reason))?;
            Ok(text.to_owned())
        }
    }
}

fn library_settings(config: &Config) -> Result<(bool, String), RegionConfigError> {
    if !config.section_names().any(|name| name == "LibraryService") {
        return Ok((false, String::new()));
    }
    let name = config
        .get("LibraryService", "LibraryName")
        .unwrap_or("OpenSim Library")
        .trim();
    if name.len() > 256 {
        return Err(value("LibraryService", "LibraryName", "exceeds 256 bytes"));
    }
    Ok((true, name.to_owned()))
}

/// `DefaultLibrary` may be absolute. A relative path is joined to the region directory.
fn library_file(config_dir: &Path, config: &Config) -> Result<Option<PathBuf>, RegionConfigError> {
    if !config.section_names().any(|name| name == "LibraryService") {
        return Ok(None);
    }
    let Some(raw) = config
        .get("LibraryService", "DefaultLibrary")
        .map(str::trim)
        .filter(|text| !text.is_empty())
    else {
        return Ok(None);
    };
    if raw.len() > 4096 {
        return Err(value(
            "LibraryService",
            "DefaultLibrary",
            "exceeds 4096 bytes",
        ));
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        Ok(Some(path.to_path_buf()))
    } else {
        Ok(Some(config_dir.join(path)))
    }
}

pub(crate) fn check_uri(text: &str) -> Result<(), &'static str> {
    if text.len() > 2048 {
        return Err("URI exceeds 2048 bytes");
    }
    let uri = reqwest::Url::parse(text).map_err(|_| "expected an HTTP service URI")?;
    if !matches!(uri.scheme(), "http" | "https")
        || uri.host_str().is_none()
        || !uri.username().is_empty()
        || uri.password().is_some()
        || uri.query().is_some()
        || uri.fragment().is_some()
    {
        return Err("expected an HTTP service URI without credentials, query or fragment");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::fs;

    /// The region's server ini, with the two sections the friends module reads
    /// and no `[Modules]` section of its own.
    ///
    /// `[Friends] Connector` and `[FriendsService] FriendsServerURI` are here
    /// because `FriendsModule.Initialise` (152-166) enables the module on the
    /// `[Modules]` section's presence and the key inside it, and `InitModule`
    /// (168-192) throws when the connector it names cannot load — so a case that
    /// merges a `[Modules]` fragment onto this ini is a region that selected the
    /// module and has to name what it loaded, exactly as `Standalone.ini` 7, 91
    /// and 94-95 do together. Nothing connects: the connector stores its endpoint
    /// and the doors are the only readers, and no case below opens one. A case
    /// that merges no `[Modules]` leaves the module off with these two sections
    /// unread, as the pin's `Initialise` leaves it.
    fn server() -> Config {
        Config::parse("[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n[Friends]\nConnector=OpenSim.Services.Connectors.dll:FriendsServicesConnector\n[FriendsService]\nFriendsServerURI=http://127.0.0.1:8003\n").unwrap()
    }

    fn regions() -> Config {
        Config::parse("[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n").unwrap()
    }

    /// [`server`] with `extra` merged over it, which is how the module-gate cases
    /// below put a `[Modules]`, `[Dwell]`, `[Messaging]` or `[Startup]` fragment
    /// onto a region ini that already names the friends connector that fragment's
    /// `[Modules]` section selects. An empty `extra` leaves [`server`] alone.
    fn server_with(extra: &str) -> Config {
        let mut config = server();
        if !extra.is_empty() {
            config
                .merge(&Config::parse(extra).unwrap())
                .unwrap_or_else(|error| panic!("the fragment did not parse: {error}"));
        }
        config
    }

    /// A server ini carrying `[Map] GenerateMaptiles=false` and whatever the
    /// case adds: `[Map]` keys, a whole `[Startup]` section, or neither.
    fn world_map_config(map: &str, startup: &str) -> Config {
        let mut text = String::from(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n",
        );
        if !map.is_empty() {
            text.push_str(map);
            text.push('\n');
        }
        if !startup.is_empty() {
            text.push_str("[Startup]\n");
            text.push_str(startup);
            text.push('\n');
        }
        Config::parse(&text).unwrap()
    }

    /// `WorldMapModule.Initialise` (138–154) at Pin10: the four keys over
    /// `["Map", "Startup"]`, `Startup` the later section, and the Nini throw on
    /// a value it refuses ending the region's start. Every shape below is one
    /// the pin's own Nini reading records in
    /// `fixtures/world-map/layer.json`'s `config` cases.
    #[test]
    fn the_world_map_keys_read_map_then_startup() {
        let read = |map: &str, startup: &str| {
            RegionConfig::from_configs(&world_map_config(map, startup), &regions())
                .expect("a configuration the pin reads")
                .world_map
        };
        // Neither key present: 600 seconds times 1000 (146–147) and the three
        // flags at their field initials (93–95).
        let defaults = read("", "");
        assert_eq!(defaults, crate::world_map::WorldMapSettings::default());
        assert_eq!(defaults.blacklist_timeout_ms, 600_000);
        assert!(!defaults.export_map_add_scale);
        assert!(!defaults.export_map_add_region_name);
        assert!(!defaults.local_v1_map_assets);

        // All four from `[Map]`.
        let map = read(
            "BlacklistTimeout = 30\nExportMapAddScale = true\n\
             ExportMapAddRegionName = true\nLocalV1MapAssets = true\n",
            "",
        );
        assert_eq!(map.blacklist_timeout_ms, 30_000);
        assert!(map.export_map_add_scale);
        assert!(map.export_map_add_region_name);
        assert!(map.local_v1_map_assets);

        // `Startup` is the later section and overwrites `Map` for every key
        // (Util.cs 2154–2174), including one it carries and `Map` does not.
        let overridden = read(
            "BlacklistTimeout = 30\nExportMapAddScale = false\n",
            "BlacklistTimeout = 90\nExportMapAddScale = true\n",
        );
        assert_eq!(overridden.blacklist_timeout_ms, 90_000);
        assert!(overridden.export_map_add_scale);

        // A section that carries no key leaves the value the earlier one found.
        let untouched = read("ExportMapAddScale = true\n", "LocalV1MapAssets = true\n");
        assert!(untouched.export_map_add_scale);
        assert!(untouched.local_v1_map_assets);

        // A negative seconds value reads, and the multiply at 147 wraps on the
        // pin's `int` field under C#'s unchecked default.
        assert_eq!(
            read("BlacklistTimeout = -5\n", "").blacklist_timeout_ms,
            -5_000
        );
        assert_eq!(
            read("BlacklistTimeout = 2147484\n", "").blacklist_timeout_ms,
            2_147_484_i32.wrapping_mul(1000)
        );

        // Nini's section and key names are case-sensitive, so a lower-case
        // spelling misses its read and the flag keeps its default. The recorded
        // `lower-case-section` and `lower-case-key` cases measure the same two
        // misses at the pin; this is the port's half of them.
        let mut lower_section = world_map_config("", "");
        lower_section.set("map", "ExportMapAddScale", "true");
        assert!(
            !RegionConfig::from_configs(&lower_section, &regions())
                .unwrap()
                .world_map
                .export_map_add_scale,
            "a lower-case section is not the section the pin reads"
        );
        assert!(
            !read("exportMapAddScale = true\n", "").export_map_add_scale,
            "a lower-case key is not the key the pin reads"
        );
    }

    /// The two throws the pin's Nini makes out of `Initialise`, which nothing
    /// catches (`RegionModulesControllerPlugin.cs` 401, `OpenSimBase.cs` 457,
    /// `LoadRegionsPlugin.cs` 131) and which therefore end the region's start.
    /// An explicitly empty value in the later section is a value that section
    /// carries, so it overwrites `Map`'s and is then refused.
    #[test]
    fn a_world_map_key_nini_refuses_stops_the_start() {
        let read = |map: &str, startup: &str| {
            RegionConfig::from_configs(&world_map_config(map, startup), &regions())
        };
        for (map, startup, key) in [
            ("ExportMapAddScale = yes\n", "", "ExportMapAddScale"),
            ("LocalV1MapAssets = 1\n", "", "LocalV1MapAssets"),
            ("ExportMapAddRegionName =\n", "", "ExportMapAddRegionName"),
            ("BlacklistTimeout = soon\n", "", "BlacklistTimeout"),
            ("BlacklistTimeout = 99999999999\n", "", "BlacklistTimeout"),
            (
                "ExportMapAddScale = true\n",
                "ExportMapAddScale =\n",
                "ExportMapAddScale",
            ),
            ("", "LocalV1MapAssets = maybe\n", "LocalV1MapAssets"),
        ] {
            let error = read(map, startup)
                .err()
                .unwrap_or_else(|| panic!("Nini throws on this value"));
            let RegionConfigError::Value { key: found, .. } = &error else {
                panic!("{key} refused as {error}, not as a value error");
            };
            assert_eq!(*found, key, "{map}{startup} refused the wrong key");
        }
    }

    /// `GetConfigVarFromSections` reassigns its accumulator inside the loop
    /// (Util.cs 2156-2172), so the earlier section's value is read before the
    /// later one overwrites it and a refused value in `[Map]` throws even where
    /// `[Startup]` carries a good one. The recorded `bad-map-good-startup` and
    /// `bad-map-timeout-good-startup` cases measure both halves of that; this is
    /// the port's half of it, and a reader that stopped at the first section
    /// carrying the key would pass the recording's throw as a good value.
    #[test]
    fn a_refused_map_value_stops_the_start_behind_a_good_startup_one() {
        let read = |map: &str, startup: &str| {
            RegionConfig::from_configs(&world_map_config(map, startup), &regions())
        };
        let error = read(
            "ExportMapAddScale = yes\n",
            "ExportMapAddScale = true\nBlacklistTimeout = 30\n",
        )
        .err()
        .unwrap_or_else(|| {
            panic!("Map is visited before Startup, so its value is read and refused")
        });
        let RegionConfigError::Value { key, section, .. } = &error else {
            panic!("{error} is not a value error");
        };
        assert_eq!(*key, "ExportMapAddScale");
        assert_eq!(
            section, "Map",
            "the refusal names the section that carried it"
        );

        let error = read("BlacklistTimeout = soon\n", "BlacklistTimeout = 30\n")
            .err()
            .unwrap_or_else(|| panic!("the timeout is read first, at 146"));
        let RegionConfigError::Value { key, section, .. } = &error else {
            panic!("{error} is not a value error");
        };
        assert_eq!(*key, "BlacklistTimeout");
        assert_eq!(section, "Map");

        // The same key refused in the later section names that section, and a
        // good `[Map]` value does not rescue it.
        let error = read("ExportMapAddScale = true\n", "ExportMapAddScale = 1\n")
            .err()
            .unwrap_or_else(|| panic!("Startup carries the key too, and Nini refuses its value"));
        let RegionConfigError::Value { section, .. } = &error else {
            panic!("{error} is not a value error");
        };
        assert_eq!(section, "Startup");

        // And a good value in both reads the later one, which is what the
        // overwrite inside the loop is for.
        let settings = read("ExportMapAddScale = false\n", "ExportMapAddScale = true\n")
            .expect("a configuration the pin reads")
            .world_map;
        assert!(settings.export_map_add_scale);
    }

    /// Every configuration case the pinned oracle recorded, read through the
    /// same two readers. The recording's `ini` text is what the pin's
    /// `IniConfigSource` was given, and `ferroan_config` is Nini 0.9.2.16's own
    /// grammar, so both sides parse the same text; what is compared is the value
    /// `Initialise` left on the module's four fields, or the throw it made.
    #[test]
    fn the_world_map_keys_match_the_pinned_reading_of_every_recorded_case() {
        let recording = fixture();
        let cases = recording["config"].as_array().expect("config cases");
        assert!(
            cases.len() >= 10,
            "the recording carries {} cases",
            cases.len()
        );
        for case in cases {
            let name = case["name"].as_str().unwrap_or("?");
            let ini = case["ini"].as_str().unwrap_or("");
            let mut server = world_map_config("", "");
            let parsed = Config::parse(ini)
                .unwrap_or_else(|error| panic!("{name}: the recorded ini did not parse: {error}"));
            for (section, key, value) in parsed.entries() {
                server.set(section, key, value);
            }
            let resolved = RegionConfig::from_configs(&server, &regions());
            let thrown = case["thrown"].as_str();
            match thrown {
                None => {
                    let settings = resolved
                        .unwrap_or_else(|error| {
                            panic!("{name}: the pin read this, Ferroan refused: {error}")
                        })
                        .world_map;
                    assert_eq!(
                        settings.blacklist_timeout_ms,
                        case["blacklist_timeout_ms"].as_i64().expect("timeout") as i32,
                        "{name}: BlacklistTimeout"
                    );
                    for (field, key) in [
                        (settings.export_map_add_scale, "export_map_add_scale"),
                        (
                            settings.export_map_add_region_name,
                            "export_map_add_region_name",
                        ),
                        (settings.local_v1_map_assets, "local_v1_map_assets"),
                    ] {
                        assert_eq!(
                            field,
                            case[key]
                                .as_bool()
                                .unwrap_or_else(|| panic!("{name}: {key}")),
                            "{name}: {key}"
                        );
                    }
                }
                Some(thrown) => {
                    let error = resolved.err().unwrap_or_else(|| {
                        panic!("{name}: Nini throws, so the region does not start")
                    });
                    let RegionConfigError::Value { key, .. } = &error else {
                        panic!("{name}: the pin threw {thrown}, Ferroan answered {error}");
                    };
                    // The recording names the key each case sets; a case that
                    // sets two and refuses the second still names one.
                    assert!(
                        ini.contains(*key),
                        "{name}: Ferroan refused {key}, which the recorded ini does not name"
                    );
                }
            }
        }
    }

    fn fixture() -> serde_json::Value {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("fixtures/world-map/layer.json");
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"))
    }

    #[test]
    fn enableflyslow_is_read_from_startup_and_false_by_default() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        assert!(!read(&server).unwrap().fly_slow);
        server.set("Startup", "enableflyslow", "True");
        assert!(read(&server).unwrap().fly_slow);
        server.set("Startup", "enableflyslow", "maybe");
        assert!(read(&server).is_err());
    }

    /// Q663: the `[Estates]` section as `EstateModule.Initialise` (67–96 at
    /// Pin10 `7dbaf74dd6`) resolves it, read through the production resolver
    /// rather than from the section alone.
    ///
    /// The section is absent from the shipped defaults, so an absent
    /// `[Estates]` leaves the module on with the Nini defaults: no port and
    /// no token (83–86 read through `GetBoolean`/`GetInt`/`GetString`
    /// defaults). A handler named elsewhere returns at 77 before the port
    /// and token reads, so a disabled section is not validated and its keys
    /// do not reach the settings. An unparsable `Port` is `GetInt`'s throw,
    /// which stops startup here — the empty value included, measured at the
    /// pin's own Nini.
    #[test]
    fn estates_is_on_without_a_section_and_off_when_another_handler_is_named() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        // No section at all: the shipped region's state. The module is on
        // and the token is unset — every request refused until the operator
        // sets one (the published default is not shipped, section 5 Q16).
        let absent = read(&server()).expect("the stock region");
        assert!(absent.estates.enabled);
        assert_eq!(absent.estates.port, 0);
        assert_eq!(absent.estates.token, None);

        // The module's own name spelled out: on, with the keys read.
        let mut named = server();
        named.set("Estates", "EstateCommunicationsHandler", "EstateModule");
        named.set("Estates", "Port", "8008");
        named.set("Estates", "Token", "secret");
        let resolved = read(&named).expect("the named module");
        assert!(resolved.estates.enabled);
        assert_eq!(resolved.estates.port, 8008);
        assert_eq!(resolved.estates.token.as_deref(), Some("secret"));

        // Another handler: off, and the port and token reads below the
        // return at 77 never run — an invalid port does not stop startup.
        let mut other = server();
        other.set("Estates", "EstateCommunicationsHandler", "SomeOtherModule");
        other.set("Estates", "Port", "not-an-int");
        other.set("Estates", "Token", "secret");
        let disabled = read(&other).expect("a disabled section still resolves");
        assert!(!disabled.estates.enabled);
        assert_eq!(disabled.estates.port, 0);
        assert_eq!(disabled.estates.token, None);

        // A section spelled `[estates]` is not the one `Configs["Estates"]`
        // finds (Nini is case-sensitive): the defaults stand, on and
        // tokenless, whatever the lowercase keys say.
        let mut lower = server();
        lower.set("estates", "EstateCommunicationsHandler", "SomeOtherModule");
        lower.set("estates", "Port", "8008");
        let missed = read(&lower).expect("the lowercase section is missed");
        assert!(missed.estates.enabled);
        assert_eq!(missed.estates.port, 0);
        assert_eq!(missed.estates.token, None);
    }

    /// Q663: `Port` is read with Nini's `GetInt` semantics — the value's
    /// edges trimmed, `+7` and `" 5 "` accepted, anything else a throw that
    /// stops startup — and `Token` is read with `GetString`'s: absent `None`,
    /// an empty value `Some("")`, which the handler's ordinal comparison
    /// then matches an empty `TOKEN=` field against.
    #[test]
    fn estates_port_and_token_take_the_nini_reads() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());

        let mut spaced = server();
        spaced.set("Estates", "Port", " 8008 ");
        spaced.set("Estates", "Token", "");
        let resolved = read(&spaced).expect("the trimmed port");
        assert_eq!(resolved.estates.port, 8008);
        assert_eq!(resolved.estates.token.as_deref(), Some(""));

        let mut plus = server();
        plus.set("Estates", "Port", "+7");
        assert_eq!(read(&plus).unwrap().estates.port, 7);

        for bad in ["", "abc", "5.0", "2147483648", "-2147483649"] {
            let mut server = server();
            server.set("Estates", "Port", bad);
            assert!(
                read(&server).is_err(),
                "the pin's GetInt throws on {bad:?}, and startup stops"
            );
        }
    }

    /// Q726: `[EstateManagement] AllowRegionRestartFromClient`, as
    /// `EstateManagementModule.Initialise` reads it (EstateManagementModule.cs
    /// 59, 84–96 at Pin10 `7dbaf74dd6`): the field starts true, the section's
    /// presence is what makes the key read at all, and the read is
    /// `GetBoolean("AllowRegionRestartFromClient", true)`, so an absent key is
    /// true and only `false` turns the viewer's `restart` off.
    ///
    /// The wire rows in this crate's binary reach two of the four outcomes —
    /// the disabled answer's row sets `false`, and every other restart row runs
    /// on the stock region, which carries no section. The absent key and the
    /// refusal are read here because a resolver that answered false for an
    /// absent key would disable the viewer's restart on every region that names
    /// the section, and the shipped `RegionServerDefaults.ini` 636–645 names it
    /// with the key commented out; no wire row would notice. An empty value is
    /// the absent key's read and not a fourth outcome: `nonempty` trims and
    /// drops it before the match, as it does for the section's other booleans.
    #[test]
    fn allow_region_restart_from_client_is_true_unless_the_key_says_false() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        // No section at all: the stock region, and the field keeps its
        // initializer.
        assert!(read(&server()).unwrap().allow_region_restart_from_client);

        // The section named and the key absent: `GetBoolean`'s own default,
        // with another of the section's keys present so the section is there.
        let mut keyed = server();
        keyed.set(
            "EstateManagement",
            "IgnoreEstateMinorAccessControl",
            "false",
        );
        assert!(
            read(&keyed).unwrap().allow_region_restart_from_client,
            "an absent key reads the default true, so a stock region with the \
             section keeps the viewer's restart"
        );

        // The key spelled out, in both directions.
        for (value, expected) in [("true", true), ("false", false)] {
            let mut server = server();
            server.set("EstateManagement", "AllowRegionRestartFromClient", value);
            assert_eq!(
                read(&server).unwrap().allow_region_restart_from_client,
                expected,
                "{value:?} is the key's own reading"
            );
        }

        // An empty value is the absent key, not a refusal.
        let mut empty = server();
        empty.set("EstateManagement", "AllowRegionRestartFromClient", "");
        assert!(read(&empty).unwrap().allow_region_restart_from_client);

        // Anything else stops startup, as the section's other booleans do.
        for bad in ["yes", "no", "0", "1", "true false"] {
            let mut server = server();
            server.set("EstateManagement", "AllowRegionRestartFromClient", bad);
            assert!(
                read(&server).is_err(),
                "a value other than true or false stops startup on {bad:?}"
            );
        }
    }

    /// Q632: the `[BotPersistence]` section as `BotPersistenceManager.Initialize`
    /// 121–144 resolves it, read through the production resolver rather than
    /// from the section alone.
    ///
    /// The section is absent from the shipped defaults, so a region that does not
    /// name it leaves persistence off with every field at its initial (85–94).
    /// `Enabled` defaults false here (129) where `[NPC]`'s defaults true (58),
    /// and both early returns sit above the nine reads, so a disabled section
    /// keeps the caps at 10, 15 and 50 however it spells them.
    #[test]
    fn bot_persistence_is_off_without_an_enabled_section() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        // No section at all: the shipped region's state.
        let absent = read(&server()).expect("the stock region");
        assert_eq!(
            absent.bot_persistence,
            ferroan_scene::bot_persistence::BotPersistenceConfig::disabled()
        );
        assert!(!absent.bot_persistence.enabled);
        assert_eq!(absent.bot_persistence.database_file, None);
        assert_eq!(absent.bot_persistence.max_per_parcel, 10);
        assert_eq!(absent.bot_persistence.max_per_owner, 15);
        assert_eq!(absent.bot_persistence.max_per_region, 50);
        assert_eq!(absent.bot_persistence.default_ttl_seconds, 604_800);

        // A section with `Enabled = false` and every cap set to something else:
        // the reads at 136–144 sit below the return at 133, so none of them
        // runs and the field initials stand.
        let mut off = server();
        off.set("BotPersistence", "Enabled", "false");
        off.set("BotPersistence", "MaxPerParcel", "3");
        off.set("BotPersistence", "MaxPerOwner", "4");
        off.set("BotPersistence", "MaxPerRegion", "5");
        off.set("BotPersistence", "DefaultTTL", "600");
        let resolved = read(&off).expect("a disabled section still resolves");
        assert!(!resolved.bot_persistence.enabled);
        assert_eq!(resolved.bot_persistence.database_file, None);
        assert_eq!(resolved.bot_persistence.max_per_parcel, 10);
        assert_eq!(resolved.bot_persistence.max_per_owner, 15);
        assert_eq!(resolved.bot_persistence.max_per_region, 50);
        assert_eq!(resolved.bot_persistence.default_ttl_seconds, 604_800);

        // A section with no `Enabled` key: `GetBoolean`'s default is false (129).
        let mut keyless = server();
        keyless.set("BotPersistence", "MaxPerParcel", "3");
        assert!(
            !read(&keyless)
                .expect("a keyless section")
                .bot_persistence
                .enabled
        );
    }

    /// Q632: the section name and the key names are matched exactly, as Nini
    /// matches them, so a lowercase spelling is not the read at 129.
    #[test]
    fn bot_persistence_matches_the_section_and_key_names_exactly() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        let mut lower_section = server();
        lower_section.set("botpersistence", "Enabled", "true");
        assert!(
            !read(&lower_section)
                .expect("a lowercase section")
                .bot_persistence
                .enabled,
            "[botpersistence] is not Configs[\"BotPersistence\"]"
        );
        let mut lower_key = server();
        lower_key.set("BotPersistence", "enabled", "true");
        assert!(
            !read(&lower_key)
                .expect("a lowercase key")
                .bot_persistence
                .enabled,
            "enabled is not GetBoolean(\"Enabled\")"
        );
        // The exact spelling turns it on.
        let mut exact = server();
        exact.set("BotPersistence", "Enabled", "true");
        assert!(
            read(&exact)
                .expect("the exact spelling")
                .bot_persistence
                .enabled
        );
    }

    /// Q632: an enabled section resolves the nine reads at 136–144, at their
    /// defaults when the section omits them and at the configured value when it
    /// carries one. The oracle's `defaults` and `explicit-values` scenarios
    /// record both from the pin; this test holds the resolver to them.
    #[test]
    fn bot_persistence_reads_the_nine_keys_in_the_pins_order() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        let mut bare = server();
        bare.set("BotPersistence", "Enabled", "true");
        let resolved = read(&bare).expect("an enabled section");
        assert_eq!(
            resolved.bot_persistence,
            ferroan_scene::bot_persistence::BotPersistenceConfig {
                enabled: true,
                database_file: Some("botpersistence.db".to_owned()),
                max_per_parcel: 10,
                max_per_owner: 15,
                max_per_region: 50,
                separate_agent_pool: false,
                default_ttl_seconds: 604_800,
                position_save_interval: 60,
                cleanup_interval: 21_600,
                respawn_rate: 2,
            }
        );

        // Every key set to a distinct non-default value, so a key the resolver
        // never reads shows as its default.
        let mut full = server();
        full.set("BotPersistence", "Enabled", "true");
        full.set("BotPersistence", "DatabaseFile", "custom.db");
        full.set("BotPersistence", "MaxPerParcel", "3");
        full.set("BotPersistence", "MaxPerOwner", "4");
        full.set("BotPersistence", "MaxPerRegion", "5");
        full.set("BotPersistence", "SeparateAgentPool", "true");
        full.set("BotPersistence", "DefaultTTL", "600");
        full.set("BotPersistence", "PositionSaveInterval", "7");
        full.set("BotPersistence", "CleanupInterval", "8");
        full.set("BotPersistence", "RespawnRate", "9");
        assert_eq!(
            read(&full).expect("every key").bot_persistence,
            ferroan_scene::bot_persistence::BotPersistenceConfig {
                enabled: true,
                database_file: Some("custom.db".to_owned()),
                max_per_parcel: 3,
                max_per_owner: 4,
                max_per_region: 5,
                separate_agent_pool: true,
                default_ttl_seconds: 600,
                position_save_interval: 7,
                cleanup_interval: 8,
                respawn_rate: 9,
            }
        );
    }

    /// The oracle escapes a recorded newline as `\n` and a tab as `\t`, the same
    /// convention `table_sql` and the index statements use, so a section text comes
    /// back as one line and has to be put back before Nini sees it.
    fn unesc(value: &str) -> String {
        value.replace("\\n", "\n").replace("\\t", "\t")
    }

    /// `fixtures/bot-persistence/store.txt` parsed into scenario blocks: one map
    /// per scenario, one string per key. A value may carry spaces, so only the
    /// first space separates.
    type PersistenceFixture =
        std::collections::HashMap<String, std::collections::HashMap<String, String>>;

    fn bot_persistence_fixture() -> PersistenceFixture {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/bot-persistence/store.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut table: PersistenceFixture = Default::default();
        let mut block: Option<String> = None;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("scenario ") {
                block = Some(name.to_owned());
                table.entry(name.to_owned()).or_default();
                continue;
            }
            let Some(name) = block.as_deref() else {
                continue;
            };
            let Some((key, value)) = line.split_once(' ') else {
                continue;
            };
            table
                .get_mut(name)
                .expect("the scenario was opened")
                .insert(key.to_owned(), value.to_owned());
        }
        table
    }

    /// One recorded key, failing by name when the scenario or the key is gone.
    fn recorded_from(table: &PersistenceFixture, scenario: &str, key: &str) -> String {
        table
            .get(scenario)
            .unwrap_or_else(|| panic!("the fixture has no {scenario} scenario"))
            .get(key)
            .unwrap_or_else(|| panic!("the fixture's {scenario} records no {key}"))
            .clone()
    }

    /// The region id the oracle ran, read off the base name `defaults` records so
    /// the literal is the fixture's and not a second transcription.
    fn oracle_region_id(table: &PersistenceFixture) -> Uuid {
        let basename = recorded_from(table, "defaults", "db_basename");
        let stem = basename
            .strip_prefix("botpersistence_")
            .and_then(|rest| rest.strip_suffix(".db"))
            .unwrap_or_else(|| panic!("{basename:?} is not botpersistence_<id>.db"));
        uuid::Uuid::parse_str(stem).unwrap_or_else(|error| panic!("{stem:?}: {error}"))
    }

    /// Q632's closing comparison for the section: every verdict the pinned
    /// `BotPersistenceManager.Initialize` recorded in
    /// `fixtures/bot-persistence/store.txt` is reproduced by the resolver, on the
    /// section text that scenario ran on.
    ///
    /// That text is the oracle's own. Each of the six configuration scenarios
    /// records the ini section it handed the real Nini as `section_text`, escaped
    /// the way `table_sql` and the index statements are, and this test unescapes
    /// it and appends it to the base the other resolver tests use. It used to
    /// rebuild the text by hand and differ from the run: `enabled-key-missing`
    /// carried `MaxPerParcel = 3` where the oracle ran a section with no such key
    /// and a `[Terrain]` section besides, and `section-missing` carried nothing
    /// where the oracle ran a `[Terrain]`-only ini. The oracle ran the pin's own
    /// Nini over the recorded text and read the module's private fields back by
    /// reflection; this runs `Initialize`'s reads through
    /// `RegionConfig::from_configs` and compares all nine.
    #[test]
    fn bot_persistence_verdicts_match_the_persistence_oracle() {
        let table = bot_persistence_fixture();
        let recorded =
            |scenario: &str, key: &str| -> String { recorded_from(&table, scenario, key) };
        // The same base the other resolver tests use, with the scenario's
        // section appended, so `from_configs` still finds the sections it
        // requires and the only variable is `[BotPersistence]`.
        let base = "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n";
        let read = |section: &str| -> ferroan_scene::bot_persistence::BotPersistenceConfig {
            let server = Config::parse(&format!("{base}{section}")).expect("the section parses");
            RegionConfig::from_configs(&server, &regions())
                .expect("the section resolves")
                .bot_persistence
        };

        // The four ways persistence stays off (121–134), each on the section text
        // the oracle recorded for that scenario.
        for scenario in [
            "section-missing",
            "enabled-false",
            "enabled-key-missing",
            "section-lower-miss",
        ] {
            let resolved = read(&unesc(&recorded(scenario, "section_text")));
            assert!(!resolved.enabled, "{scenario} should leave it off");
            assert_eq!(
                resolved.database_file, None,
                "{scenario}: the reads at 136–144 sit below the return"
            );
            assert_eq!(resolved.max_per_parcel, 10, "{scenario}");
            assert_eq!(resolved.max_per_owner, 15, "{scenario}");
            assert_eq!(resolved.max_per_region, 50, "{scenario}");
            assert_eq!(resolved.default_ttl_seconds, 604_800, "{scenario}");
            assert_eq!(
                recorded(scenario, "enabled"),
                "false",
                "{scenario}: the pin answered true"
            );
            assert_eq!(recorded(scenario, "file_created"), "false", "{scenario}");
        }
        // The two log lines the pin answers for distinguish the missing section
        // from a disabled one (125 and 132), and a lower-case section is the
        // former: Nini does not find it.
        assert_eq!(
            recorded("section-missing", "log_is_missing_section"),
            "true"
        );
        assert_eq!(
            recorded("section-lower-miss", "log_is_missing_section"),
            "true"
        );
        assert_eq!(
            recorded("enabled-false", "log_is_disabled_in_config"),
            "true"
        );
        assert_eq!(
            recorded("enabled-key-missing", "log_is_disabled_in_config"),
            "true"
        );

        // The nine defaults (136–144), and the nine explicit values, each on the
        // section text the oracle recorded for it.
        for scenario in ["defaults", "explicit-values"] {
            let resolved = read(&unesc(&recorded(scenario, "section_text")));
            assert!(resolved.enabled, "{scenario}");
            for (field, key) in [
                ("database_file", "database_file"),
                ("max_per_parcel", "max_per_parcel"),
                ("max_per_owner", "max_per_owner"),
                ("max_per_region", "max_per_region"),
                ("separate_agent_pool", "separate_agent_pool"),
                ("default_ttl_seconds", "default_ttl"),
                ("position_save_interval", "position_save_interval"),
                ("cleanup_interval", "cleanup_interval"),
                ("respawn_rate", "respawn_rate"),
            ] {
                let want = recorded(scenario, key);
                let got = match field {
                    "database_file" => resolved
                        .database_file
                        .as_deref()
                        .unwrap_or("<none>")
                        .to_owned(),
                    "max_per_parcel" => resolved.max_per_parcel.to_string(),
                    "max_per_owner" => resolved.max_per_owner.to_string(),
                    "max_per_region" => resolved.max_per_region.to_string(),
                    "separate_agent_pool" => resolved.separate_agent_pool.to_string(),
                    "default_ttl_seconds" => resolved.default_ttl_seconds.to_string(),
                    "position_save_interval" => resolved.position_save_interval.to_string(),
                    "cleanup_interval" => resolved.cleanup_interval.to_string(),
                    _ => resolved.respawn_rate.to_string(),
                };
                assert_eq!(got, want, "{scenario} {field}");
            }
            assert_eq!(recorded(scenario, "initialized"), "true", "{scenario}");
            assert_eq!(recorded(scenario, "file_created"), "true", "{scenario}");
        }

        // The six configured names `connect-string` runs, each on the section
        // text the oracle recorded for it. What this resolver has to hand the
        // store is the name Nini handed the manager, and that is what lets the
        // store's refusal sit on the resolved path and not on the configured
        // text: an unquoted `;` is cut by the comment rule on both sides, so
        // `semicolon` answers `bots` and not `bots;x.db`, and a quoted one
        // survives both and answers `bots;x.db`.
        for label in [
            "question",
            "percent",
            "hash",
            "badescape",
            "semicolon",
            "quotedsemicolon",
        ] {
            let resolved = read(&unesc(&recorded(
                "connect-string",
                &format!("{label}_section_text"),
            )));
            assert!(resolved.enabled, "{label}: the section is enabled");
            assert_eq!(
                resolved.database_file.as_deref(),
                Some(recorded("connect-string", &format!("{label}_configured")).as_str()),
                "{label}: the resolver handed the store a different name than Nini handed the manager"
            );
        }
    }

    /// The `connect-string` labels `the_connect_string_is_wired_from_the_ini_to_the_store`
    /// drives a store over, since each of them reaches the filesystem.
    ///
    /// `?` is not a legal Windows filename character, so on that host SQLite
    /// cannot create the file the pin created for `bots?v2.db` and the store
    /// answers an `Err` there rather than the open the recording carries; the
    /// gate drops that one label and keeps the other five, which are legal there
    /// — `;` included, since the store refuses that name before it opens. macOS
    /// allows `?` in a name, so this is gated on `windows` and not on `unix`.
    /// The resolver comparison in
    /// `bot_persistence_verdicts_match_the_persistence_oracle` reads ini text and
    /// creates no file, so it carries all six on every host.
    #[cfg(not(windows))]
    const CONNECT_STORE_LABELS: [&str; 6] = [
        "question",
        "percent",
        "hash",
        "badescape",
        "semicolon",
        "quotedsemicolon",
    ];
    #[cfg(windows)]
    const CONNECT_STORE_LABELS: [&str; 5] = [
        "percent",
        "hash",
        "badescape",
        "semicolon",
        "quotedsemicolon",
    ];

    /// Q632's connect string, wired end to end: the ini text `connect-string`
    /// handed the pin's Nini goes through this repository's own reader and
    /// resolver and into `BotPersistenceStore::initialize`, and what that store
    /// does with it is what the pinned `Initialize` did — the file it created,
    /// or the refusal its catch at 162–166 made.
    ///
    /// The two tests in `ferroan-scene` compare the store against the recording
    /// from the configured name onward. This adds the reader and the resolver
    /// between the ini and the store, because the refusal's design rests on
    /// their agreeing with Nini about what the name is: cut at an unquoted `;`,
    /// kept inside quotes, and kept whole for `?`, `%` and `#`.
    #[tokio::test]
    async fn the_connect_string_is_wired_from_the_ini_to_the_store() {
        use ferroan_scene::bot_persistence::{BotPersistenceError, BotPersistenceStore};

        let table = bot_persistence_fixture();
        let region = oracle_region_id(&table);
        // The same base the resolver tests use, with the scenario's section
        // appended, so the only variable is `[BotPersistence]`.
        let base = "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[GridService]\nGridServerURI=http://127.0.0.1:8003\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n[Map]\nGenerateMaptiles=false\n";
        for label in CONNECT_STORE_LABELS {
            let section = unesc(&recorded_from(
                &table,
                "connect-string",
                &format!("{label}_section_text"),
            ));
            let server = Config::parse(&format!("{base}{section}")).expect("the section parses");
            let config = RegionConfig::from_configs(&server, &regions())
                .expect("the section resolves")
                .bot_persistence;
            let dir = ferroan_testkit::TempDir::new(&format!(
                "ferroan-region-bot-persistence-connect-{label}"
            ));
            let opened = BotPersistenceStore::initialize(&config, dir.path(), region).await;
            let pin_enabled = recorded_from(&table, "connect-string", &format!("{label}_enabled"));
            assert!(
                pin_enabled == "true" || pin_enabled == "false",
                "{label}: {pin_enabled:?} is not a flag"
            );
            if pin_enabled == "false" {
                // The pin's catch ran: persistence off, and nothing written.
                let error = opened.expect_err("the pin left persistence off for this name");
                assert!(
                    matches!(error, BotPersistenceError::SeparatorInDatabasePath { .. }),
                    "{label}: the refusal was {error:?}, not the separator one"
                );
                let written: Vec<_> = std::fs::read_dir(dir.path())
                    .expect("the scratch folder")
                    .collect();
                assert!(written.is_empty(), "{label}: the refusal wrote {written:?}");
            } else {
                let store = opened.unwrap_or_else(|error| panic!("{label}: {error}"));
                assert!(store.is_enabled(), "{label}: persistence stayed off");
                let want = recorded_from(&table, "connect-string", &format!("{label}_basename"));
                assert_eq!(
                    store
                        .database_file()
                        .expect("open")
                        .file_name()
                        .and_then(|name| name.to_str()),
                    Some(want.as_str()),
                    "{label}: the store opened a different file than the pin did"
                );
                store.close().await;
            }
            dir.assert_removed();
        }
    }

    /// Q632: a value Nini's `GetBoolean` or `GetInt` throws on stops startup, as
    /// the `ArgumentException`, `FormatException` and `OverflowException` out of
    /// `Initialize` do. The reason names the key, and the first bad value in the
    /// pin's read order is the one reported.
    #[test]
    fn bot_persistence_stops_startup_on_a_value_nini_throws_on() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        let mut bad_boolean = server();
        bad_boolean.set("BotPersistence", "Enabled", "maybe");
        assert!(matches!(
            read(&bad_boolean),
            Err(RegionConfigError::Value { section, key, .. })
                if section == "BotPersistence" && key == "Enabled"
        ));

        let mut bad_int = server();
        bad_int.set("BotPersistence", "Enabled", "true");
        bad_int.set("BotPersistence", "MaxPerParcel", "seven");
        assert!(matches!(
            read(&bad_int),
            Err(RegionConfigError::Value { section, key, .. })
                if section == "BotPersistence" && key == "MaxPerParcel"
        ));

        // Past the i32 range, as `2147483648` is in the NPC oracle.
        let mut overflow = server();
        overflow.set("BotPersistence", "Enabled", "true");
        overflow.set("BotPersistence", "MaxPerRegion", "2147483648");
        assert!(matches!(
            read(&overflow),
            Err(RegionConfigError::Value { key, .. }) if key == "MaxPerRegion"
        ));

        // A disabled section never reaches the reads, so a bad value below it
        // is not reported.
        let mut unused = server();
        unused.set("BotPersistence", "Enabled", "false");
        unused.set("BotPersistence", "MaxPerParcel", "seven");
        assert!(read(&unused).is_ok());

        // The pin's own accepted spellings still resolve: `+12` and `007` are
        // what `Convert.ToSingle`-style parses answer, as the NPC oracle records.
        let mut signed = server();
        signed.set("BotPersistence", "Enabled", "true");
        signed.set("BotPersistence", "MaxPerParcel", "+12");
        signed.set("BotPersistence", "MaxPerOwner", "007");
        let resolved = read(&signed).expect("the pin's spellings").bot_persistence;
        assert_eq!(resolved.max_per_parcel, 12);
        assert_eq!(resolved.max_per_owner, 7);
    }

    /// Q496's god-function switch (D222): false by default, the `[YEngine]`
    /// key when `[InWorldz.Phlox]` carries none, the Phlox key winning over
    /// it, and a malformed value in either section stopping startup — the
    /// fallback is read eagerly, as `PhloxEngine.cs` 294-298's argument list
    /// reads it.
    #[test]
    fn allow_god_functions_reads_phlox_then_yengine_and_defaults_false() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        assert!(!read(&server).unwrap().allow_god_functions);
        server.set("YEngine", "AllowGodFunctions", "true");
        assert!(read(&server).unwrap().allow_god_functions);
        server.set("InWorldz.Phlox", "AllowGodFunctions", "false");
        assert!(!read(&server).unwrap().allow_god_functions);
        server.set("InWorldz.Phlox", "AllowGodFunctions", "true");
        assert!(read(&server).unwrap().allow_god_functions);
        server.set("YEngine", "AllowGodFunctions", "maybe");
        assert!(read(&server).is_err());
        server.set("YEngine", "AllowGodFunctions", "true");
        server.set("InWorldz.Phlox", "AllowGodFunctions", "perhaps");
        assert!(read(&server).is_err());
        // The key lives in the engine's two sections and nowhere else: a
        // read that also picked it up from an unrelated section would pass
        // every case above and fail here, both engine sections refusing and
        // `[Startup]` answering true. The pin reads the two sections and
        // nothing third (`PhloxEngine.cs` 294-298).
        server.set("YEngine", "AllowGodFunctions", "false");
        server.set("InWorldz.Phlox", "AllowGodFunctions", "false");
        server.set("Startup", "AllowGodFunctions", "true");
        assert!(!read(&server).unwrap().allow_god_functions);
    }

    /// Q654: the `[Dwell]` verdict `DefaultDwellModule.Initialise`
    /// (`DwellModule.cs` 52-63) reaches — off without the section, on with
    /// it and the key `DefaultDwellModule` or absent (the `GetString`
    /// default), and off with any other value. The comparison is a string
    /// one, so no key value stops startup, as a module's own `Initialise`
    /// cannot.
    #[test]
    fn the_dwell_module_follows_the_dwell_section() {
        let read = |text: &str| {
            RegionConfig::from_configs(&server_with(text), &regions())
                .unwrap()
                .dwell_module
        };
        // No section: the module's field initializer, false (DwellModule.cs 40).
        assert!(!read(""));
        // The shipped `RegionServerDefaults.ini` 2969-2971.
        assert!(read(
            "[Dwell]\n    ;; This enables the built in basic dwell module\n    DwellModule = DefaultDwellModule\n"
        ));
        // The section with the key absent reads the `GetString` default.
        assert!(read("[Dwell]\n"));
        assert!(read("[Dwell]\n    ;; nothing set\n"));
        // Any other value disables the module.
        assert!(!read("[Dwell]\n    DwellModule = SampleDwellModule\n"));
        // An empty value is the empty string, not the default.
        assert!(!read("[Dwell]\n    DwellModule =\n"));
        // The key lives in its own section: a `[Startup]` or `[Modules]`
        // copy does not answer for it, as `m_Config.Configs["Dwell"]` reads.
        assert!(!read("[Startup]\n    DwellModule = DefaultDwellModule\n"));
        assert!(!read("[Modules]\n    DwellModule = DefaultDwellModule\n"));
    }

    /// Q863: the `[Messaging]` verdict `LureModule` reaches — off without the
    /// section, on with it and the key `LureModule` or absent
    /// (`LureModule.cs` 48-58, whose `GetString` default is the module's own
    /// name at 125-128), and off with `HGLureModule` or any other value — and
    /// then off a second way when `[Messaging] MessageTransferModule` names a
    /// module neither transfer module accepts, because `RegionLoaded` (74-96)
    /// clears `m_Enabled` (89) and unsubscribes (91-93) when the request at 82
    /// answers null. Both comparisons are string ones, so no key value stops
    /// startup, as a module's own `Initialise` cannot.
    #[test]
    fn the_lure_module_follows_the_messaging_section() {
        let read = |text: &str| {
            RegionConfig::from_configs(&server_with(text), &regions())
                .unwrap()
                .lure_module
        };
        // No section: the module's field initializer, false (LureModule.cs 46).
        assert!(!read(""));
        // The shipped `RegionServerDefaults.ini` 1052-1063 carries the section
        // with `InstantMessageModule` set and neither lure key, so a stock
        // region answers.
        assert!(read(
            "[Messaging]\n    InstantMessageModule = InstantMessageModule\n"
        ));
        // The section with the key absent reads the `GetString` default.
        assert!(read("[Messaging]\n"));
        assert!(read("[Messaging]\n    ;; nothing set\n"));
        // The key present and equal selects the local module.
        assert!(read("[Messaging]\n    LureModule = LureModule\n"));
        // `GridHypergrid.ini` 81-82 selects the hypergrid handler, whose ids
        // are pending invitations; Q37e owns that one.
        assert!(!read("[Messaging]\n    LureModule = HGLureModule\n"));
        // An empty value is the empty string, not the `GetString` default.
        assert!(!read("[Messaging]\n    LureModule =\n"));
        // Any other value selects neither handler.
        assert!(!read("[Messaging]\n    LureModule = SampleLureModule\n"));
        // Either transfer module registers `IMessageTransferModule` and keeps
        // the selection alive (`MessageTransferModule.cs` 74-77,
        // `HGMessageTransferModule.cs` 65-77).
        assert!(read(
            "[Messaging]\n    MessageTransferModule = MessageTransferModule\n"
        ));
        assert!(read(
            "[Messaging]\n    MessageTransferModule = HGMessageTransferModule\n"
        ));
        // A third module leaves the request at `LureModule.cs` 82 answering
        // null, so the module disables itself and unsubscribes even though the
        // selection above is the local one.
        assert!(!read(
            "[Messaging]\n    MessageTransferModule = SampleTransferModule\n"
        ));
        assert!(!read(
            "[Messaging]\n    LureModule = LureModule\n\
             MessageTransferModule = SampleTransferModule\n"
        ));
        // Both keys live in their own section: a `[Startup]` or `[Modules]`
        // copy does not answer for them, as `config.Configs["Messaging"]` reads.
        assert!(!read("[Startup]\n    LureModule = LureModule\n"));
        assert!(!read("[Modules]\n    LureModule = LureModule\n"));
        assert!(!read(
            "[Startup]\n    MessageTransferModule = MessageTransferModule\n"
        ));
    }

    /// Q943: the `[Messaging]` verdict `InstantMessageModule.Initialise`
    /// (`InstantMessageModule.cs` 54-64 at Pin10 `7dbaf74dd6`) reaches — on with
    /// no section at all, because the whole selection sits inside the pin's own
    /// `if (config.Configs["Messaging"] != null)` at 56; on with the section and
    /// the key absent, since 58-60's `GetString` default is the module's own
    /// name; on with the key set to that name; and off with any other value,
    /// which leaves `m_enabled` false so `RegionLoaded` (76-79) returns before
    /// the subscription at 95. The shipped `RegionServerDefaults.ini` carries the
    /// section with the key set, so a stock region answers.
    #[test]
    fn the_instant_message_module_follows_the_messaging_section() {
        let read = |text: &str| {
            RegionConfig::from_configs(&server_with(text), &regions())
                .unwrap()
                .instant_message_module
        };
        // No section: 56's guard is false and 64 sets `m_enabled` (LureModule's
        // reader answers the other way for the same section, which is why the
        // two are not one function).
        assert!(read(""));
        // The section with the key absent reads the `GetString` default at 59.
        assert!(read("[Messaging]\n"));
        assert!(read("[Messaging]\n    ;; nothing set\n"));
        // The shipped ini's own line.
        assert!(read(
            "[Messaging]\n    InstantMessageModule = InstantMessageModule\n"
        ));
        assert!(read("[Messaging]\n    LureModule = LureModule\n"));
        // An operator selecting another module: 60-62's comparison fails, 64 is
        // never reached and the module stays disabled.
        assert!(!read(
            "[Messaging]\n    InstantMessageModule = SampleInstantMessageModule\n"
        ));
        // An empty value is the empty string and not the `GetString` default.
        assert!(!read("[Messaging]\n    InstantMessageModule =\n"));
        // The lure module's own name is not this module's name.
        assert!(!read(
            "[Messaging]\n    InstantMessageModule = LureModule\n"
        ));
        // Both keys live in their own section: a `[Startup]` or `[Modules]`
        // copy does not answer for them, as `config.Configs["Messaging"]` reads.
        assert!(read(
            "[Startup]\n    InstantMessageModule = SampleInstantMessageModule\n"
        ));
        assert!(read(
            "[Modules]\n    InstantMessageModule = SampleInstantMessageModule\n"
        ));
        assert!(!read(
            "[Messaging]\n    InstantMessageModule = SampleInstantMessageModule\n\
             LureModule = LureModule\n"
        ));
    }

    /// Q851: the `permissionmodules` verdict `PrimLimitsModule.Initialise`
    /// (`PrimLimitsModule.cs` 56-68 at Pin10) reaches, over the controller's own
    /// gate — on when the list names the module and `[Modules]` has not disabled
    /// it with `Setup_PrimLimitsModule`, off otherwise. The stock list is
    /// `DefaultPermissionsModule` alone, so a region that added nothing answers
    /// false and `m_enabled` keeps its field default (49); `AddRegion` (74-86)
    /// then returns before it subscribes `CanRezObject` (80) and the parcel bound
    /// `Scene::parcel_capacity_allows` reads is never read.
    ///
    /// `[Permissions]` overwrites `[Startup]`, as the pin's
    /// `GetConfigVarFromSections` does with its `{"Startup", "Permissions"}`
    /// order and its "latter sections overwrite any values previously found"
    /// (`Util.cs` 2141-2172): a section that exists without the key leaves the
    /// earlier section's value standing, and a section that exists with the key
    /// empty overwrites it with the empty string. That is the precedence
    /// [`StaffPermissions::read`] (2859-2861) already walks for the same name.
    #[test]
    fn the_prim_limits_module_follows_the_permission_modules_key() {
        let load = |text: &str| RegionConfig::from_configs(&server_with(text), &regions());
        let read = |text: &str| load(text).unwrap().prim_limits_module;
        // No key at all: the `GetString` default, which names no PrimLimitsModule.
        assert!(!read(""));
        // The shipped list, in either section.
        assert!(!read(
            "[Startup]\n    permissionmodules = DefaultPermissionsModule\n"
        ));
        assert!(!read(
            "[Permissions]\n    permissionmodules = DefaultPermissionsModule\n"
        ));
        // Listed beside the stock module, in either section, with or without the
        // space `split(',')` and `trim` have to survive.
        assert!(read(
            "[Startup]\n    permissionmodules = DefaultPermissionsModule,PrimLimitsModule\n"
        ));
        assert!(read(
            "[Permissions]\n    permissionmodules = DefaultPermissionsModule, PrimLimitsModule\n"
        ));
        assert!(read(
            "[Startup]\n    permissionmodules = PrimLimitsModule\n"
        ));
        // A list that names a module Ferroan does not load stops startup instead
        // of answering a flag: `StaffPermissions::read` 2871-2884 refuses every
        // name but the two it knows under secure loading, and
        // `secure_permissions_loading_names_the_first_missing_module` (6866-6890)
        // records that verdict for this same key. The bound is therefore never
        // read for such a region, which is the pin's own answer: its controller
        // loads neither module and `AddRegion` returns at 74-76.
        assert!(matches!(
            load("[Startup]\n    permissionmodules = SamplePermissionsModule\n"),
            Err(RegionConfigError::MissingPermissionModule(name))
                if name == "SamplePermissionsModule"
        ));
        // An empty value is the empty string, not the default: `GetString`
        // returns it and overwrites the earlier section's value. Secure loading
        // is off for this read only, because under it the empty name is itself
        // the missing module — `split(',')` on the empty string yields one empty
        // element and the loader refuses it as `MissingPermissionModule("")`,
        // the verdict `secure_permissions_loading_names_the_first_missing_module`
        // already records for the `("", "")` case — and the overwrite the comment
        // is about is still witnessed here by the named module it displaces.
        assert!(!read(
            "[Startup]\n    SecurePermissionsLoading=false\n\
             permissionmodules = PrimLimitsModule\n\
             [Permissions]\n    permissionmodules =\n"
        ));
        // The latter section overwrites the former, in both directions.
        assert!(!read(
            "[Startup]\n    permissionmodules = PrimLimitsModule\n\
             [Permissions]\n    permissionmodules = DefaultPermissionsModule\n"
        ));
        assert!(read(
            "[Startup]\n    permissionmodules = DefaultPermissionsModule\n\
             [Permissions]\n    permissionmodules = DefaultPermissionsModule,PrimLimitsModule\n"
        ));
        // A section that exists without the key leaves the earlier value standing.
        assert!(read(
            "[Startup]\n    permissionmodules = PrimLimitsModule\n[Permissions]\n"
        ));
        // The controller's own disable, which stops `Initialise` ever running.
        // Under secure loading the loader refuses the pair before the flag is
        // read, as `a_disabled_required_module_is_missing_at_startup` (6893-6918)
        // records for this same key, so startup never reaches the bound; with
        // secure loading off — the one region that can name a module the
        // controller skipped and still start — the flag is false, which is the
        // pin's answer: the controller skips a module whose `Setup_*` is the word
        // `disabled` (`RegionModulesControllerPlugin.cs` 157, 267, 356) and a
        // module it never loads never reaches `Initialise` to set `m_enabled`.
        assert!(matches!(
            load(
                "[Startup]\n    permissionmodules = PrimLimitsModule\n\
                 [Modules]\n    Setup_PrimLimitsModule = disabled\n"
            ),
            Err(RegionConfigError::MissingPermissionModule(name)) if name == "PrimLimitsModule"
        ));
        assert!(!read(
            "[Startup]\n    SecurePermissionsLoading=false\n\
             permissionmodules = PrimLimitsModule\n\
             [Modules]\n    Setup_PrimLimitsModule = disabled\n"
        ));
        // Any other value leaves the module enabled, as `Setup_*` reads do.
        assert!(read(
            "[Startup]\n    permissionmodules = PrimLimitsModule\n\
             [Modules]\n    Setup_PrimLimitsModule = Disabled\n"
        ));
        // The disable key in a section of its own does nothing when the module is
        // not listed: the list is tested first (64-66).
        assert!(!read("[Modules]\n    Setup_PrimLimitsModule = disabled\n"));
    }

    /// Q654: every config the dwell oracle recorded replays through the
    /// loader — the fixture's `registered` verdict is what the pinned
    /// `DefaultDwellModule.Initialise` reached, and the region's flag must
    /// agree with it for the same text.
    #[test]
    fn the_dwell_fixture_configs_agree_with_the_pin() {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/dwell/observations.json"),
        )
        .expect("the fixture reads");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
        let cases = fixture["cases"].as_array().expect("the cases");
        assert!(!cases.is_empty(), "the fixture carries cases");
        for case in cases {
            let name = case["name"].as_str().expect("the case name");
            let config = Config::parse(case["config"].as_str().expect("the config")).unwrap();
            let registered = case["observed"]["registered"]
                .as_bool()
                .expect("registered");
            assert_eq!(
                dwell_module_enabled(&config),
                registered,
                "{name}: the loader disagrees with the pin's module"
            );
        }
    }

    /// `[Startup] LegacySitOffsets` reads true unless the ini says false, the
    /// pin's scene field default (`Scene.cs` 236, read at 985), and a value
    /// other than true or false stops startup as the other boolean readers do.
    #[test]
    fn legacy_sit_offsets_is_read_from_startup_and_true_by_default() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        assert!(read(&server).unwrap().legacy_sit_offsets);
        server.set("Startup", "LegacySitOffsets", "False");
        assert!(!read(&server).unwrap().legacy_sit_offsets);
        server.set("Startup", "LegacySitOffsets", "True");
        assert!(read(&server).unwrap().legacy_sit_offsets);
        server.set("Startup", "LegacySitOffsets", "maybe");
        assert!(read(&server).is_err());
    }

    /// `[SimulatorFeatures] ExportSupported` reads false unless the ini says
    /// true — the field initialiser at `SimulatorFeaturesModule.cs` 68, read at
    /// 83 — and the section's other key `ScriptSyntax` (84) moves nothing,
    /// because the leg it belongs to is not here. The shipped ini's
    /// `[ClientStack.LindenCaps]` key `Cap_SimulatorFeatures` also moves
    /// nothing: the pin's module reads no such key, and the oracle's
    /// `script-syntax-false` row records the same 1301 bytes as its
    /// no-section row. A value Nini's `GetBoolean` refuses stops startup as the
    /// pin's `ArgumentException` out of `Initialise` does.
    #[test]
    fn export_supported_reads_its_own_section_and_no_cap_key() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        assert!(!read(&server).unwrap().simulator_features.export_supported);
        server.set("SimulatorFeatures", "ScriptSyntax", "True");
        assert!(!read(&server).unwrap().simulator_features.export_supported);
        server.set("SimulatorFeatures", "ExportSupported", "True");
        assert!(read(&server).unwrap().simulator_features.export_supported);
        server.set("SimulatorFeatures", "ExportSupported", "false");
        assert!(!read(&server).unwrap().simulator_features.export_supported);
        server.set("ClientStack.LindenCaps", "Cap_SimulatorFeatures", "");
        assert!(!read(&server).unwrap().simulator_features.export_supported);
        server.set("SimulatorFeatures", "ExportSupported", "maybe");
        assert!(read(&server).is_err());
    }

    #[test]
    fn use_scene_backup_defaults_true_and_reads_the_window() {
        let mut server = server();
        let loaded = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(loaded.backup.use_backup);
        assert!(loaded.backup.periodic);
        assert_eq!(loaded.backup.every_n_frames, 200);
        assert_eq!(
            loaded.backup.min_ticks,
            60 * ferroan_scene::TICKS_PER_SECOND
        );
        assert_eq!(
            loaded.backup.max_ticks,
            600 * ferroan_scene::TICKS_PER_SECOND
        );
        server.set("Startup", "UseSceneBackup", "false");
        server.set("Startup", "UpdateStorageEveryNFrames", "10");
        server.set("Startup", "MinimumTimeBeforePersistenceConsidered", "1");
        server.set("Startup", "MaximumTimeBeforePersistenceConsidered", "-2");
        let loaded = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(!loaded.backup.use_backup);
        assert_eq!(loaded.backup.every_n_frames, 10);
        assert_eq!(loaded.backup.min_ticks, ferroan_scene::TICKS_PER_SECOND);
        assert_eq!(
            loaded.backup.max_ticks,
            -2 * ferroan_scene::TICKS_PER_SECOND
        );
        server.set("Startup", "UpdateStorageEveryNFrames", "0");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
        server.set("Startup", "UpdateStorageEveryNFrames", "10");
        server.set("Startup", "UseSceneBackup", "maybe");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
    }

    #[test]
    fn login_connect_wait_matches_csharp_default_zero_and_negative_settings() {
        let mut server = server();
        assert_eq!(
            RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .login_connect_wait,
            Duration::from_secs(120)
        );
        for (setting, expected) in [("0", 0), ("-1", 0), ("17", 17)] {
            server.set("Startup", "LoginConnectWaitSeconds", setting);
            assert_eq!(
                RegionConfig::from_configs(&server, &regions())
                    .unwrap()
                    .login_connect_wait,
                Duration::from_secs(expected)
            );
        }
        for invalid in ["not seconds", "2147483648"] {
            server.set("Startup", "LoginConnectWaitSeconds", invalid);
            assert!(RegionConfig::from_configs(&server, &regions()).is_err());
        }
    }

    #[test]
    fn viewer_objects_cache_defaults_true_in_the_lindenudp_section() {
        assert!(
            RegionConfig::from_configs(&server(), &regions())
                .unwrap()
                .viewer_objects_cache
        );
        let mut configured = server();
        configured.set(
            "ClientStack.LindenUDP",
            "SupportViewerObjectsCache",
            "false",
        );
        assert!(
            !RegionConfig::from_configs(&configured, &regions())
                .unwrap()
                .viewer_objects_cache
        );
        configured.set("ClientStack.LindenUDP", "SupportViewerObjectsCache", "true");
        assert!(
            RegionConfig::from_configs(&configured, &regions())
                .unwrap()
                .viewer_objects_cache
        );
        let mut wrong = server();
        wrong.set("Startup", "SupportViewerObjectsCache", "false");
        assert!(
            RegionConfig::from_configs(&wrong, &regions())
                .unwrap()
                .viewer_objects_cache
        );
    }

    #[test]
    fn max_prims_is_the_region_object_capacity() {
        let loaded = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert_eq!(loaded.object_capacity, 15_000);
        let mut regions = regions();
        regions.set("Ferroan Test", "MaxPrims", "2");
        assert_eq!(
            RegionConfig::from_configs(&server(), &regions)
                .unwrap()
                .object_capacity,
            2
        );
        regions.set("Ferroan Test", "MaxPrims", "-3");
        assert_eq!(
            RegionConfig::from_configs(&server(), &regions)
                .unwrap()
                .object_capacity,
            -3
        );
        regions.set("Ferroan Test", "MaxPrims", "not prims");
        assert!(RegionConfig::from_configs(&server(), &regions).is_err());
    }

    /// The region-section reads are the pin's Nini `GetInt` over what Nini's
    /// parser stored, so the two spellings the first-pass review flagged
    /// answer as the probe does (`docs/found/Q460.md`, on the pin's own
    /// `nini-core.dll` under .NET 10.0.15): a NUL tail parses, and a leading
    /// U+00A0 throws out of `Initialise` and stops startup.
    #[test]
    fn the_region_int_sites_take_the_pinned_nini_edges() {
        let mut regions = regions();
        regions.set("Ferroan Test", "MaxPrims", "\u{a0}5");
        assert!(RegionConfig::from_configs(&server(), &regions).is_err());
        regions.set("Ferroan Test", "MaxPrims", "4\u{0}");
        assert_eq!(
            RegionConfig::from_configs(&server(), &regions)
                .unwrap()
                .object_capacity,
            4
        );
    }

    /// Q614: no `[Economy]` keys is the shipped region — the master ini's
    /// section exists with every key commented out, so the Nini defaults
    /// apply and the module is registered.
    #[test]
    fn money_defaults_are_the_shipped_region() {
        let mut cfg = server();
        // The shipped `[Economy]` section (RegionServerDefaults.ini
        // 2384–2427), its keys commented out.
        let shipped = Config::parse(
            "[Economy]\n\
             ; the economy module in use\n\
             ; default is the provided BetaGridLikeMoneyModule\n\
             ; economymodule = BetaGridLikeMoneyModule\n\
             ;; Enables selling things for $0.  Default is true.\n\
             ; SellEnabled = true\n\
             ;; Money Unit fee to upload textures, animations etc.  Default is 0.\n\
             ;PriceUpload = 0\n\
             ;; Money Unit fee to create groups.  Default is 0.\n\
             ;PriceGroupCreate = 0\n\
             ;PricePublicObjectDecay = 0\n",
        )
        .unwrap();
        cfg.merge(&shipped).unwrap();
        let money = RegionConfig::from_configs(&cfg, &regions()).unwrap().money;
        assert!(money.enabled);
        assert!(money.sell_enabled);
        assert_eq!(money.price_upload, 0);
        assert_eq!(money.price_group_create, -1);
        assert_eq!(money.price_public_object_decay, 4);
        assert_eq!(money.energy_efficiency, 1.0);
        assert_eq!(money.price_object_scale_factor, 10.0);
        assert_eq!(money.teleport_price_exponent, 2.0);
        // The plain default, with no `[Economy]` section at all, is the same
        // shipped region: Ferroan has no `inimaster`, so an absent section
        // means the master's commented-out section (docs/found/Q614.md).
        let plain = RegionConfig::from_configs(&server(), &regions())
            .unwrap()
            .money;
        assert_eq!(plain, money);
    }

    /// Q614: `ReadConfigAndPopulate` 254–263. Nini's keys are case-sensitive,
    /// so the pin reads `economymodule` then `EconomyModule`; an empty or
    /// missing name leaves the module enabled, and any other name — `None`
    /// included — disables it. The name comparison is ordinal, so a wrongly
    /// cased `BetaGridLikeMoneyModule` disables the shipped module too.
    #[test]
    fn money_module_name_decides_registration() {
        let read = |server: &Config| {
            RegionConfig::from_configs(server, &regions())
                .unwrap()
                .money
                .enabled
        };
        let mut cfg = server();
        assert!(read(&cfg), "no section keeps the module");
        cfg.set("Economy", "EconomyModule", "BetaGridLikeMoneyModule");
        assert!(read(&cfg), "its own name keeps the module");
        cfg.set("Economy", "EconomyModule", "None");
        assert!(!read(&cfg), "None registers nothing");
        cfg.set("Economy", "EconomyModule", "DTLNSLMoneyModule");
        assert!(!read(&cfg), "another module registers nothing");
        cfg.set("Economy", "EconomyModule", "betagridlikemoneymodule");
        assert!(!read(&cfg), "the name comparison is ordinal");
        cfg.set("Economy", "EconomyModule", "");
        assert!(read(&cfg), "an empty name keeps the module");
        // The lowercase key is read first (254–256).
        let mut lower = server();
        lower.set("Economy", "economymodule", "None");
        assert!(!read(&lower), "the lowercase key disables too");
        // Both spellings present: the first non-empty one wins.
        lower.set("Economy", "EconomyModule", "BetaGridLikeMoneyModule");
        assert!(!read(&lower), "economymodule wins when non-empty");
        // An uppercase spelling misses both reads: Nini's keys are
        // case-sensitive, so the module stays enabled. The oracle records
        // the same quirk from the pin's own Nini.
        let mut upper = server();
        upper.set("Economy", "ECONOMYMODULE", "None");
        assert!(read(&upper), "ECONOMYMODULE misses both reads");
        // An empty first key falls through to the second.
        let mut empty_first = server();
        empty_first.set("Economy", "economymodule", "");
        empty_first.set("Economy", "EconomyModule", "None");
        assert!(!read(&empty_first), "the second key is read");
    }

    /// Q614: the sixteen price reads (268–283), with their Nini defaults and
    /// their exact-case keys. A wrongly cased key misses, as the probe of
    /// the pin's Nini records.
    #[test]
    fn money_prices_read_with_nini_defaults_and_exact_case() {
        let mut cfg = server();
        cfg.set("Economy", "PriceEnergyUnit", "1");
        cfg.set("Economy", "PriceObjectClaim", "2");
        cfg.set("Economy", "PricePublicObjectDecay", "4");
        cfg.set("Economy", "PricePublicObjectDelete", "5");
        cfg.set("Economy", "PriceParcelClaim", "6");
        cfg.set("Economy", "PriceParcelClaimFactor", "1.5");
        cfg.set("Economy", "PriceUpload", "7");
        cfg.set("Economy", "PriceRentLight", "8");
        cfg.set("Economy", "TeleportMinPrice", "9");
        cfg.set("Economy", "TeleportPriceExponent", "3.5");
        cfg.set("Economy", "EnergyEfficiency", "0.25");
        cfg.set("Economy", "PriceObjectRent", "11.5");
        cfg.set("Economy", "PriceObjectScaleFactor", "12");
        cfg.set("Economy", "PriceParcelRent", "13");
        cfg.set("Economy", "PriceGroupCreate", "-2");
        cfg.set("Economy", "SellEnabled", "false");
        let money = RegionConfig::from_configs(&cfg, &regions()).unwrap().money;
        assert!(money.enabled);
        assert_eq!(money.price_energy_unit, 1);
        assert_eq!(money.price_object_claim, 2);
        assert_eq!(money.price_public_object_decay, 4);
        assert_eq!(money.price_public_object_delete, 5);
        assert_eq!(money.price_parcel_claim, 6);
        assert_eq!(
            money.price_parcel_claim_factor, 1.5,
            "PriceParcelClaimFactor"
        );
        assert_eq!(money.price_upload, 7);
        assert_eq!(money.price_rent_light, 8);
        assert_eq!(money.teleport_min_price, 9);
        assert_eq!(money.teleport_price_exponent, 3.5);
        assert_eq!(money.energy_efficiency, 0.25);
        assert_eq!(money.price_object_rent, 11.5);
        assert_eq!(money.price_object_scale_factor, 12.0);
        assert_eq!(money.price_parcel_rent, 13);
        assert_eq!(money.price_group_create, -2);
        assert!(!money.sell_enabled);
        // A wrongly cased key misses its exact-case read: the pin's Nini is
        // case-sensitive, and the oracle records `priceupload = 7` leaving
        // `PriceUpload` at its default.
        let text = "[Economy]\npriceupload = 7\n";
        let parsed = Config::parse(text).unwrap();
        let mut with_case = server();
        for (section, key, value) in parsed.entries() {
            with_case.set(section, key, value);
        }
        let money = RegionConfig::from_configs(&with_case, &regions())
            .unwrap()
            .money;
        assert_eq!(money.price_upload, 0, "the lowercase key misses");
        // A float key accepts what `Convert.ToSingle` accepts.
        let mut floats = server();
        floats.set("Economy", "TeleportPriceExponent", "NaN");
        assert!(
            RegionConfig::from_configs(&floats, &regions())
                .unwrap()
                .money
                .teleport_price_exponent
                .is_nan()
        );
        floats.set("Economy", "TeleportPriceExponent", "1e40");
        assert!(
            RegionConfig::from_configs(&floats, &regions())
                .unwrap()
                .money
                .teleport_price_exponent
                .is_infinite()
        );
    }

    /// Q614: a value the pin's `GetInt`/`GetFloat`/`GetBoolean` rejects throws
    /// out of `Initialise` and stops the region; Ferroan stops startup too.
    #[test]
    fn money_bad_values_stop_startup() {
        for (section, key, value) in [
            ("Economy", "PriceUpload", "abc"),
            ("Economy", "PriceUpload", "12.0"),
            ("Economy", "PriceUpload", "2147483648"),
            ("Economy", "PriceGroupCreate", "0x10"),
            ("Economy", "TeleportPriceExponent", "abc"),
            ("Economy", "EnergyEfficiency", "1.2.3"),
            ("Economy", "SellEnabled", "maybe"),
            ("Economy", "SellEnabled", "1"),
            ("Economy", "SellEnabled", ""),
        ] {
            let mut server = server();
            server.set(section, key, value);
            let error = RegionConfig::from_configs(&server, &regions())
                .err()
                .unwrap_or_else(|| panic!("{key} = {value} must stop startup"));
            assert!(error.to_string().contains(key), "{error} must name {key}");
        }
    }

    /// Q614: the Rust resolver and the pinned module agree on every verdict
    /// the money oracle recorded. Each variant's section text goes through
    /// the same parse the region does, and the resolved `MoneyModuleConfig`
    /// is compared with the fields the oracle read back out of the module. A
    /// disabled module's price rows are the C# field initialisers, which the
    /// resolver does not model: a disabled module answers nothing, so its
    /// prices are unobservable and only `enabled` is compared. The packets
    /// block ties the fixture's identities to the protocol template.
    #[test]
    fn money_verdicts_match_the_money_oracle() {
        use ferroan_protocol::msgs::{AlertMessage, EconomyData, MoneyBalanceReply};
        use ferroan_protocol::{Msg, MsgId};
        use ferroan_scene::money::{MoneyModule, UploadMoney};
        use std::collections::HashMap;

        let table = include_str!("../../../fixtures/money/config.txt");

        // The variant blocks: `=== variant <name>`, then the escaped
        // `section` row and the `key value` rows; the `=== packets` block
        // holds the probed identities.
        let mut sections: HashMap<String, String> = HashMap::new();
        let mut rows: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut packets: HashMap<String, String> = HashMap::new();
        let mut block: Option<String> = None;
        for line in table.lines() {
            if let Some(rest) = line.strip_prefix("=== variant ") {
                block = Some(rest.to_owned());
                rows.insert(rest.to_owned(), HashMap::new());
                continue;
            }
            if line == "=== economy" {
                block = Some("economy".to_owned());
                continue;
            }
            if line.starts_with("=== ") {
                block = Some("packets".to_owned());
                continue;
            }
            match block.as_deref() {
                None => {}
                // The economy block belongs to
                // economy_url_precedence_matches_the_money_oracle.
                Some("economy") => {}
                Some("packets") => {
                    let mut parts = line.splitn(3, ' ');
                    if let (Some(label), Some(key), Some(value)) =
                        (parts.next(), parts.next(), parts.next())
                    {
                        packets.insert(format!("{label}.{key}"), value.to_owned());
                    }
                }
                Some(name) => {
                    if let Some((key, value)) = line.split_once(' ') {
                        if key == "section" {
                            sections.insert(name.to_owned(), unescape_oracle(value));
                        } else {
                            rows.get_mut(name)
                                .unwrap()
                                .insert(key.to_owned(), value.to_owned());
                        }
                    }
                }
            }
        }
        assert!(!rows.is_empty() && !sections.is_empty() && !packets.is_empty());

        let resolve = |section: &str| {
            let mut cfg = server();
            let parsed = Config::parse(section).unwrap();
            for (name, key, value) in parsed.entries() {
                cfg.set(name, key, value);
            }
            RegionConfig::from_configs(&cfg, &regions()).map(|config| config.money)
        };

        for (name, row) in &rows {
            let section = &sections[name];
            if row.contains_key("initialise") {
                assert!(
                    resolve(section).is_err(),
                    "{name}: the resolver must stop startup where the module throws"
                );
                continue;
            }
            let money = resolve(section).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                row["enabled"].parse::<bool>().unwrap(),
                money.enabled,
                "{name}: enabled"
            );
            if !money.enabled {
                // The C# rows are the field initialisers: unobservable.
                continue;
            }
            assert_eq!(
                row["sell_enabled"].parse::<bool>().unwrap(),
                money.sell_enabled,
                "{name}: sell"
            );
            let ints = [
                ("price_energy_unit", money.price_energy_unit),
                ("price_group_create", money.price_group_create),
                ("price_object_claim", money.price_object_claim),
                ("price_parcel_claim", money.price_parcel_claim),
                ("price_parcel_rent", money.price_parcel_rent),
                ("price_public_object_decay", money.price_public_object_decay),
                (
                    "price_public_object_delete",
                    money.price_public_object_delete,
                ),
                ("price_rent_light", money.price_rent_light),
                ("price_upload", money.price_upload),
                ("teleport_min_price", money.teleport_min_price),
            ];
            for (key, value) in ints {
                assert_eq!(
                    rows[name][key].parse::<i32>().unwrap(),
                    value,
                    "{name}: {key}"
                );
            }
            let floats = [
                ("price_parcel_claim_factor", money.price_parcel_claim_factor),
                ("price_object_rent", money.price_object_rent),
                ("price_object_scale_factor", money.price_object_scale_factor),
                ("teleport_price_exponent", money.teleport_price_exponent),
                ("energy_efficiency", money.energy_efficiency),
            ];
            for (key, value) in floats {
                assert_eq!(
                    rows[name][key].parse::<f32>().unwrap(),
                    value,
                    "{name}: {key}"
                );
            }
            // Q708: the upload members the cap reads — the charge the offer
            // prices with, the covered answer both upload stages run, and
            // the charge the inventory applies once the bytes are stored —
            // against the module the resolver built from the same section,
            // and the balance that charge leaves in place: the row carries
            // the pin's `GetBalance` answer (780–783), recorded before the
            // pin's own before/after probe, whose equality the `silent` row
            // above records.
            let module = MoneyModule::new(money);
            assert_eq!(
                rows[name]["upload_charge"].parse::<i32>().unwrap(),
                module.upload_charge(),
                "{name}: upload_charge"
            );
            assert_eq!(
                rows[name]["upload_covered"].parse::<bool>().unwrap(),
                module.upload_covered(Uuid::nil(), 100),
                "{name}: upload_covered"
            );
            assert_eq!(
                rows[name]["apply_upload_charge"], "silent true",
                "{name}: apply_upload_charge"
            );
            module.apply_upload_charge(Uuid::nil(), 100, "Asset upload");
            assert_eq!(
                rows[name]["get_balance"].parse::<i32>().unwrap(),
                module.get_balance(),
                "{name}: get_balance"
            );
        }

        // The identities the oracle probed from the loaded OpenMetaverse
        // assembly are the template's.
        assert_eq!(packets["money_balance_reply.id"], "314");
        assert_eq!(packets["economy_data.id"], "25");
        assert_eq!(packets["alert_message.id"], "134");
        assert_eq!(<MoneyBalanceReply as Msg>::ID, MsgId::Low(314));
        assert_eq!(<EconomyData as Msg>::ID, MsgId::Low(25));
        assert_eq!(<AlertMessage as Msg>::ID, MsgId::Low(134));
        assert_eq!(packets["money_balance_reply.zerocoded"], "true");
        assert_eq!(packets["economy_data.zerocoded"], "true");
        assert_eq!(packets["alert_message.zerocoded"], "false");
        const { assert!(<MoneyBalanceReply as Msg>::ZEROCODED) };
        const { assert!(<EconomyData as Msg>::ZEROCODED) };
        const { assert!(!<AlertMessage as Msg>::ZEROCODED) };
    }

    /// The fixture's `=== economy` block carries exactly this many cases, and
    /// `recorded_economy_cases` below counts them from the fixture text under
    /// a scan that shares nothing with the case parser's own reading except
    /// the block's two boundary rules — the shape `recorded_answered_cases`
    /// carries in `tests/currency_endpoints.rs`: the literal anchors the
    /// scan, so a block that grows past the parser's reach, or a parser that
    /// stops early, reddens the count instead of passing unseen.
    const RECORDED_ECONOMY_CASES: usize = 11;

    fn recorded_economy_cases(fixture: &str) -> usize {
        let mut count = 0;
        let mut in_block = false;
        for line in fixture.lines() {
            if line == "=== economy" {
                in_block = true;
                continue;
            }
            if line.starts_with("=== ") {
                in_block = false;
                continue;
            }
            if in_block && line.starts_with("case ") {
                count += 1;
            }
        }
        count
    }

    /// Q709's review fix: the economy URL behind the `currency-base-uri`
    /// guard is read from the region's own ini — `economy` in `[Economy]`,
    /// then in `[GridInfo]`, the later section overwriting
    /// (`Util.GetConfigVarFromSections`, `Util.cs` 2135–2173, called by
    /// `GridInfo.cs` 507 for the `SceneGridInfo` `Scene.cs` 948 builds from
    /// the region's config) — and every verdict the money oracle measured
    /// over the pin's own Nini and `Util` agrees with the resolver's. Each
    /// case's ini text and verdict come from the fixture's `=== economy`
    /// block, so a resolver that read one section only, let the earlier
    /// section win, dropped an empty value or matched a key or section
    /// insensitively goes red on a named case.
    #[test]
    fn economy_url_precedence_matches_the_money_oracle() {
        let table = include_str!("../../../fixtures/money/config.txt");

        // `=== economy`, then per case a `case <name>` line, the escaped ini
        // on its `section` line and the pin's verdict on its `verdict` line;
        // the next `===` block ends it.
        let mut cases: Vec<(String, String, String)> = Vec::new();
        let mut in_block = false;
        let mut name = String::new();
        let mut section = String::new();
        let mut verdict = String::new();
        for line in table.lines() {
            if line == "=== economy" {
                in_block = true;
                continue;
            }
            if in_block && line.starts_with("=== ") {
                in_block = false;
            }
            if !in_block {
                continue;
            }
            if let Some(rest) = line.strip_prefix("case ") {
                if !name.is_empty() {
                    cases.push((
                        std::mem::take(&mut name),
                        std::mem::take(&mut section),
                        std::mem::take(&mut verdict),
                    ));
                }
                name = rest.to_owned();
            } else if let Some((key, value)) = line.split_once(' ') {
                match key {
                    "section" => section = unescape_oracle(value),
                    "verdict" => verdict = value.to_owned(),
                    other => panic!("the economy block carries no {other} row"),
                }
            }
        }
        if !name.is_empty() {
            cases.push((name, section, verdict));
        }
        let recorded = recorded_economy_cases(table);
        assert_eq!(
            recorded, RECORDED_ECONOMY_CASES,
            "the fixture's economy block holds {recorded} cases under the independent scan"
        );
        let got = cases.len();
        assert_eq!(
            got, recorded,
            "the case parser read {got} of the {recorded} cases the fixture's economy block holds"
        );

        for (case, ini, expected) in &cases {
            let mut cfg = server();
            let parsed = Config::parse(ini).unwrap();
            for (name, key, value) in parsed.entries() {
                cfg.set(name, key, value);
            }
            let config = RegionConfig::from_configs(&cfg, &regions())
                .unwrap_or_else(|error| panic!("{case}: {error}"));
            match expected.as_str() {
                "null" => assert_eq!(config.grid_economy_url, None, "{case}"),
                value => assert_eq!(
                    config.grid_economy_url,
                    Some(unescape_oracle(value)),
                    "{case}"
                ),
            }
        }
    }

    /// Q627: every recorded variant of the NPC oracle runs through the
    /// resolver, and the resolved section matches the pin's module field for
    /// field — `Enabled`, the four option flags and the cap the oracle read
    /// back by reflection. A variant the pin threw on must stop startup here.
    ///
    /// `shipped-master` carries no section text (the oracle ran the whole
    /// embedded ini), so the resolver compares on `shipped-section`, the
    /// `[NPC]` block extracted from that same file, and the two agreeing is
    /// what proves the stock region: enabled, the four flags at their Nini
    /// defaults, and the cap at the field initial 40.
    ///
    /// The six `gate-` variants go past `Initialise`: the oracle runs the pinned
    /// `CreateNPC` and records how many circuits it registered, which the cap
    /// test at 162–166 returns before. This test then requires `cap_allows` to
    /// answer what the pin's gate answered for the same count, so the `> 0` test
    /// and the `>=` comparison are evidence and not a reading.
    #[test]
    fn npc_verdicts_match_the_npc_oracle() {
        use std::collections::HashMap;

        /// The oracle's marker for the variant that ran the whole embedded ini
        /// and therefore recorded no section text.
        const WHOLE_FILE: &str = "<the pin's RegionServerDefaults.ini, embedded>";

        let table = include_str!("../../../fixtures/npc/config.txt");
        let mut sections: HashMap<String, String> = HashMap::new();
        let mut rows: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut block: Option<String> = None;
        for line in table.lines() {
            if let Some(name) = line.strip_prefix("variant ") {
                block = Some(name.to_owned());
                rows.entry(name.to_owned()).or_default();
                continue;
            }
            let Some(name) = block.as_deref() else {
                continue;
            };
            let Some((key, value)) = line.split_once(' ') else {
                continue;
            };
            if key == "section" {
                sections.insert(name.to_owned(), unescape_oracle(value));
            } else {
                rows.get_mut(name)
                    .unwrap()
                    .insert(key.to_owned(), value.to_owned());
            }
        }
        // The variants the row's claims rest on must all be present.
        for required in [
            "shipped-section",
            "shipped-master",
            "missing",
            "bare",
            "enabled-false",
            "enabled-true",
            "enabled-garbage",
            "enabled-empty",
            "enabled-padded-case",
            "lower-key-miss",
            "section-lower-miss",
            "cap-default",
            "cap-zero",
            "cap-negative",
            "cap-seven",
            "cap-plus-sign",
            "cap-leading-zero",
            "cap-garbage",
            "cap-overflow",
            "flags-false",
            "flags-not-owned-false",
            "flags-sense-false",
            "flags-clone-false",
            "flags-group-false",
            "disabled-keeps-initial-cap",
            "lower-flag-miss",
            "gate-cap40-at-40",
            "gate-cap40-below-40",
            "gate-cap7-at-7",
            "gate-cap7-below-7",
            "gate-cap0-unlimited",
            "gate-cap-negative-unlimited",
        ] {
            assert!(rows.contains_key(required), "the fixture lost {required}");
        }

        let resolve = |section: &str| {
            let mut cfg = server();
            // `merge`, not the `entries` loop: the shipped `[NPC]` section has
            // every key commented, so it parses to a section with no keys at
            // all, and `entries` would drop it. Nini keeps an empty section and
            // answers `Configs["NPC"] != null` for it, which is what turns the
            // module on; the resolver's presence test needs the same section to
            // survive into the merged config.
            cfg.merge(&Config::parse(section).unwrap()).unwrap();
            RegionConfig::from_configs(&cfg, &regions()).map(|config| config.npc)
        };

        let mut compared = 0;
        let mut skipped = Vec::new();
        for (name, row) in &rows {
            let Some(section) = sections.get(name) else {
                skipped.push(name.as_str());
                continue;
            };
            // `shipped-master` runs the whole embedded ini and so has no
            // section text to resolve: `WHOLE_FILE` is the oracle's marker for
            // it. The resolver compares on `shipped-section`, that same file's
            // `[NPC]` block, so nothing the pin recorded goes unchecked.
            if section == WHOLE_FILE {
                skipped.push(name.as_str());
                continue;
            }
            if row.contains_key("threw") {
                assert!(
                    resolve(section).is_err(),
                    "{name}: the resolver must stop startup where the module throws {}",
                    row["threw"]
                );
                compared += 1;
                continue;
            }
            let npc = resolve(section).unwrap_or_else(|error| panic!("{name}: {error}"));
            for (key, value) in [
                ("enabled", npc.enabled),
                ("allow_not_owned", npc.allow_not_owned),
                ("allow_sense_as_avatar", npc.allow_sense_as_avatar),
                ("allow_clone_other_avatars", npc.allow_clone_other_avatars),
                ("no_npc_group", npc.no_npc_group),
            ] {
                assert_eq!(row[key].parse::<bool>().unwrap(), value, "{name}: {key}");
            }
            // The flag int as well as the four booleans, because the booleans
            // do not cover every bit: `NPCOptionsFlags` (`INPCModule.cs`
            // 35–43) is `None` 0x00, `AllowNotOwned` 0x01, `AllowSenseAsAvatar`
            // 0x02, `AllowCloneOtherAvatars` 0x04, `NoNPCGroup` 0x08 and
            // `objectGroup` 0x10, and `Initialise` sets none of the last. The
            // recorded 15 is therefore the proof that the four booleans are the
            // whole of what the module read, and a resolver that answered a
            // fifth bit would not pass on the booleans alone.
            let flags = u32::from(npc.allow_not_owned)
                | u32::from(npc.allow_sense_as_avatar) << 1
                | u32::from(npc.allow_clone_other_avatars) << 2
                | u32::from(npc.no_npc_group) << 3;
            assert_eq!(row["flags"].parse::<u32>().unwrap(), flags, "{name}: flags");
            assert_eq!(
                row["max"].parse::<i32>().unwrap(),
                npc.max_npcs_per_scene,
                "{name}: max"
            );
            // The cap gate, recorded from the pinned `CreateNPC` rather than read
            // off its five lines: `circuits` counts the circuits the create
            // registered (`NPCModule.cs` 227), which the cap test at 162–166
            // returns before, so 0 is a refusal at the gate and 1 is a create it
            // admitted. `cap_allows` must answer what the pin's gate answered for
            // the same count — which is what tells a `>` from a `>=`, and a cap
            // of 0 that refuses everything from one the gate widens to unlimited.
            if let (Some(count), Some(circuits)) = (row.get("create_count"), row.get("circuits")) {
                let gate =
                    ferroan_scene::npc::NpcModule::new(ferroan_scene::npc::NpcModuleConfig {
                        enabled: row["enabled"].parse().unwrap(),
                        allow_not_owned: row["allow_not_owned"].parse().unwrap(),
                        allow_sense_as_avatar: row["allow_sense_as_avatar"].parse().unwrap(),
                        allow_clone_other_avatars: row["allow_clone_other_avatars"]
                            .parse()
                            .unwrap(),
                        no_npc_group: row["no_npc_group"].parse().unwrap(),
                        max_npcs_per_scene: row["max"].parse().unwrap(),
                    });
                let admitted = circuits.parse::<i32>().unwrap() == 1;
                assert_eq!(
                    row.get("avatar_exception"),
                    Some(&"false".to_owned()),
                    "{name}: a create that failed after the gate proves nothing about it"
                );
                assert_eq!(
                    admitted,
                    gate.cap_allows(count.parse::<usize>().unwrap()),
                    "{name}: the cap gate at count {count}"
                );
            }
            compared += 1;
        }
        assert_eq!(
            compared + skipped.len(),
            rows.len(),
            "every variant accounted for"
        );
        assert_eq!(
            skipped,
            ["shipped-master"],
            "only the whole-file run is skipped"
        );

        // The stock region, and the two claims the row states outright.
        let shipped = resolve(&sections["shipped-section"]).unwrap();
        assert!(shipped.enabled, "the shipped section leaves the module on");
        assert_eq!(shipped.max_npcs_per_scene, 40);
        let missing = resolve(&sections["missing"]).unwrap();
        assert!(!missing.enabled, "a missing section leaves the module off");
        assert_eq!(missing.max_npcs_per_scene, 40);
        // The section name is exact-case the way the keys are, so `[npc]` is not
        // the section `Configs["NPC"]` finds and the module stays off. The
        // spelling matters: a lowercase section carrying `Enabled = false`
        // answers false either way, and only the keyless `[npc]` tells a case
        // fold from an exact match (`section-lower-miss`).
        let lower = resolve(&sections["section-lower-miss"]).unwrap();
        assert!(
            !lower.enabled,
            "a lowercase section name misses the exact-case test"
        );
        assert_eq!(lower.max_npcs_per_scene, 40);
        // A disabled module reads neither the flags nor the cap: the section
        // sets 7 and false everywhere and the field keeps its initial.
        let disabled = resolve(&sections["disabled-keeps-initial-cap"]).unwrap();
        assert!(!disabled.enabled);
        assert_eq!(disabled.max_npcs_per_scene, 40);
    }

    /// Q571b's `[Attachments]` verdicts against the attachments oracle: every
    /// recorded read the resolver answers, every recorded throw the resolver
    /// refuses, and the two shipped runs from the pin's own bytes. The
    /// fixture's `shipped-master` carries no section text (the oracle ran the
    /// whole embedded ini), so the resolver compares on `shipped-section`,
    /// the `[Attachments]` block extracted from that same file; the two
    /// agreeing is what proves the stock region: the module on with both
    /// verdicts at their Nini defaults.
    ///
    /// The read order matters and the fixture records it: a garbage
    /// `Enabled` throws before `WearReplacesAll` is read, which the
    /// `not-read` line names — the resolver's `?` on the first read leaves
    /// the second unevaluated, the same way. A disabled section still reads
    /// `WearReplacesAll` (69–70 sit together with no `Enabled` gate between
    /// them), which `disabled-reads-wear` records; and a missing section
    /// answers the else branch — both verdicts true — which `missing`
    /// records.
    #[test]
    fn attachments_verdicts_match_the_attachments_oracle() {
        use std::collections::HashMap;

        /// The oracle's marker for the variant that ran the whole embedded ini
        /// and therefore recorded no section text.
        const WHOLE_FILE: &str = "<the pin's RegionServerDefaults.ini, embedded>";

        let table = include_str!("../../../fixtures/attachments/config.txt");
        let mut sections: HashMap<String, String> = HashMap::new();
        let mut rows: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut inventory_access: HashMap<String, String> = HashMap::new();
        let mut gate_warning = String::new();
        let mut block: Option<String> = None;
        for line in table.lines() {
            if let Some(name) = line.strip_prefix("variant ") {
                block = Some(name.to_owned());
                rows.entry(name.to_owned()).or_default();
                order.push(name.to_owned());
                continue;
            }
            if let Some(rest) = line.strip_prefix("inventory-access ") {
                let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
                inventory_access.insert(name.to_owned(), value.to_owned());
                continue;
            }
            if let Some(warning) = line.strip_prefix("gate-warning ") {
                gate_warning = warning.to_owned();
                continue;
            }
            let Some(name) = block.as_deref() else {
                continue;
            };
            let row = rows.get_mut(name).expect("variant row");
            if let Some(rest) = line.strip_prefix("read ") {
                let (key, value) = rest.split_once(' ').expect("read line");
                row.insert(key.to_owned(), value.to_owned());
            } else if let Some((key, value)) = line.split_once(' ') {
                if key == "section" {
                    sections.insert(name.to_owned(), unescape_oracle(value));
                } else {
                    row.insert(key.to_owned(), value.to_owned());
                }
            }
        }
        // The variants the row's claims rest on must all be present.
        for required in [
            "shipped-section",
            "shipped-master",
            "bare",
            "missing",
            "enabled-false",
            "enabled-true",
            "enabled-garbage",
            "enabled-empty",
            "enabled-padded-case",
            "enabled-quoted",
            "lower-key-miss",
            "section-lower-miss",
            "wear-false",
            "wear-garbage",
            "wear-missing-key-default",
            "disabled-reads-wear",
        ] {
            assert!(rows.contains_key(required), "the fixture lost {required}");
        }

        let resolve = |section: &str| {
            let mut cfg = server();
            // `merge`, not the `entries` loop: the shipped `[Attachments]`
            // block's keys carry comments around them, and a section with no
            // keys at all must survive the merge for `bare` — Nini keeps the
            // empty section and answers `Configs["Attachments"] != null` for
            // it, which is what the resolver's presence test needs.
            cfg.merge(&Config::parse(section).unwrap()).unwrap();
            RegionConfig::from_configs(&cfg, &regions()).map(|config| config.attachments)
        };

        let mut compared = 0;
        let mut skipped = Vec::new();
        for name in &order {
            let row = &rows[name];
            let Some(section) = sections.get(name) else {
                skipped.push(name.as_str());
                continue;
            };
            if section == WHOLE_FILE {
                skipped.push(name.as_str());
                continue;
            }
            let threw = ["enabled", "wear-replaces-all"]
                .iter()
                .filter_map(|key| row.get(*key))
                .any(|value| value.starts_with("threw"));
            if threw {
                assert!(
                    resolve(section).is_err(),
                    "{name}: the resolver must stop startup where the module throws"
                );
                compared += 1;
                continue;
            }
            let config = resolve(section).unwrap_or_else(|error| panic!("{name}: {error}"));
            for (key, value) in [
                ("enabled", config.enabled),
                ("wear-replaces-all", config.wear_replaces_all),
            ] {
                match row.get(key).map(String::as_str) {
                    Some("true") => assert!(value, "{name}: {key}"),
                    Some("false") => assert!(!value, "{name}: {key}"),
                    // The else branch (74): no section, no read, the
                    // defaults — `Enabled = true` and the wear option's field
                    // initial.
                    Some("section-absent") => {
                        assert!(
                            value,
                            "{name}: {key} answers its default without the section"
                        )
                    }
                    Some(other) => panic!("{name}: the fixture lost {key} ({other})"),
                    None => panic!("{name}: the fixture lost the {key} read"),
                }
            }
            compared += 1;
        }
        assert_eq!(
            compared + skipped.len(),
            order.len(),
            "every variant accounted for"
        );
        assert_eq!(
            skipped,
            ["shipped-master"],
            "only the whole-file run is skipped"
        );

        // The stock region: the shipped section's block leaves the module on
        // with both verdicts at their Nini defaults.
        let shipped = resolve(&sections["shipped-section"]).unwrap();
        assert!(shipped.enabled, "the shipped section leaves the module on");
        assert!(
            shipped.wear_replaces_all,
            "the shipped WearReplacesAll is commented, so the read answers true"
        );
        // A missing section leaves the module ON — the opposite of `[NPC]`'s
        // missing section — because `Initialise`'s else branch (74) sets
        // `Enabled = true`.
        let missing = resolve(&sections["missing"]).unwrap();
        assert!(missing.enabled, "a missing section leaves the module on");
        assert!(missing.wear_replaces_all);

        // The gate's input, from the pin's own shipped bytes: the standalone
        // include names the module (quoted in the file, Nini stripping the
        // quotes) and the master does not set the key. The resolver's verdict
        // is the exact-name comparison; the quoted spelling must reach it the
        // same, as the parser strips the quotes the way the pin's Nini does.
        assert_eq!(
            inventory_access
                .get("shipped-standalone")
                .map(String::as_str),
            Some("BasicInventoryAccessModule")
        );
        assert_eq!(
            inventory_access.get("shipped-master").map(String::as_str),
            Some(""),
            "the master sets no such key"
        );
        for (variant, value) in &inventory_access {
            let mut cfg = server();
            if !value.is_empty() {
                cfg.merge(
                    &Config::parse(&format!("[Modules]\nInventoryAccessModule = {value}\n"))
                        .unwrap(),
                )
                .unwrap();
            }
            let config = RegionConfig::from_configs(&cfg, &regions()).unwrap();
            // The gate's input is the comparison each of the two shipped modules
            // makes to its own name (`InventoryAccessModule.cs` 82,
            // `HGInventoryAccessModule.cs` 87), so the expectation states the
            // rule rather than the one name this fixture happens to carry: a row
            // the oracle adds for the hypergrid spelling has to reach the same
            // verdict here or the test is comparing against a transcription.
            assert_eq!(
                config.inventory_access,
                matches!(
                    value.as_str(),
                    "BasicInventoryAccessModule" | "HGInventoryAccessModule"
                ),
                "{variant}: the gate's input"
            );
        }
        // The hypergrid spelling, whose module derives from the first and whose
        // `AddRegion` (120-125) reaches the registration through `base.AddRegion`
        // at 125 before the `HasHGConfig` guard at 126-130 can disable it, so a
        // region configured with it registers the interface too. Its own save
        // (289-291) runs the base first, which is why
        // `a-local-resident-saves-on-the-hypergrid-configuration` in
        // `fixtures/viewer-bakes/cases.json` records the same completion.
        let mut hypergrid = server();
        hypergrid
            .merge(
                &Config::parse("[Modules]\nInventoryAccessModule = HGInventoryAccessModule\n")
                    .unwrap(),
            )
            .unwrap();
        assert!(
            RegionConfig::from_configs(&hypergrid, &regions())
                .unwrap()
                .inventory_access,
            "the hypergrid module registers the interface too"
        );
        // The quoted spelling the file carries reaches the same verdict.
        let mut quoted = server();
        quoted
            .merge(
                &Config::parse(
                    "[Modules]\nInventoryAccessModule = \"BasicInventoryAccessModule\"\n",
                )
                .unwrap(),
            )
            .unwrap();
        assert!(
            RegionConfig::from_configs(&quoted, &regions())
                .unwrap()
                .inventory_access,
            "the quoted value strips like the pin's"
        );

        // The gate's warning is the pin's verbatim, typo included.
        assert!(
            !gate_warning.is_empty(),
            "the fixture lost the gate warning"
        );
        assert_eq!(gate_warning, ferroan_scene::attachments::GATE_WARNING);
    }

    /// The money oracle's escape, reversed: `\n`, `\r`, `\t` and `\\` become
    /// a newline, a carriage return, a tab and one backslash.
    fn unescape_oracle(text: &str) -> String {
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }
        out
    }

    /// `RegionInfo.cs` 698 reads `MaxAgents` from the region's own section,
    /// the same `config` object and the same `GetInt` as `MaxPrims` at 677,
    /// and `JoltConfig.cs` 419 names both as region-section keys. A
    /// `[Startup]` section does not carry it, so a `[Startup] MaxAgents`
    /// beside a region one reads the region's.
    #[test]
    fn max_agents_is_the_region_agent_capacity() {
        let loaded = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert_eq!(loaded.agent_capacity, 100, "the RegionInfo.cs 698 default");
        let mut section = regions();
        section.set("Ferroan Test", "MaxAgents", "250");
        assert_eq!(
            RegionConfig::from_configs(&server(), &section)
                .unwrap()
                .agent_capacity,
            250
        );
        section.set("Ferroan Test", "MaxAgents", "-1");
        assert_eq!(
            RegionConfig::from_configs(&server(), &section)
                .unwrap()
                .agent_capacity,
            -1,
            "GetInt keeps a negative; the packet's unchecked uint cast does not"
        );
        section.set("Ferroan Test", "MaxAgents", "not agents");
        assert!(RegionConfig::from_configs(&server(), &section).is_err());
        // A `[Startup] MaxAgents` beside a region one does not reach this
        // reader: `from_configs` reads the region section only, and the region
        // config holds exactly one section, so the startup key lives in the
        // server config here. `MaxPrims` is untouched by either.
        let mut with_startup = server();
        with_startup.set("Startup", "MaxAgents", "7");
        let mut section = regions();
        section.set("Ferroan Test", "MaxAgents", "250");
        let loaded = RegionConfig::from_configs(&with_startup, &section).unwrap();
        assert_eq!(loaded.agent_capacity, 250, "the region section wins");
        assert_eq!(loaded.object_capacity, 15_000);
        // And with no region key, the default stands even when `[Startup]`
        // carries one.
        let bare = RegionConfig::from_configs(&with_startup, &regions()).unwrap();
        assert_eq!(bare.agent_capacity, 100);
    }

    #[test]
    fn an_other_prioritization_scheme_is_stored_for_the_startup_warning() {
        let plain = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(plain.prioritization_scheme.is_none());
        assert!(!prioritization_scheme_differs(
            plain.prioritization_scheme.as_deref()
        ));

        let mut server = server();
        server.set(
            "InterestManagement",
            "UpdatePrioritizationScheme",
            "BestAvatarResponsiveness",
        );
        let named = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            named.prioritization_scheme.as_deref(),
            Some("BestAvatarResponsiveness")
        );
        assert!(!prioritization_scheme_differs(
            named.prioritization_scheme.as_deref()
        ));

        server.set(
            "InterestManagement",
            "UpdatePrioritizationScheme",
            "  bestavatarresponsiveness ",
        );
        let folded = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(!prioritization_scheme_differs(
            folded.prioritization_scheme.as_deref()
        ));

        server.set(
            "InterestManagement",
            "UpdatePrioritizationScheme",
            "SimpleAngularDistance",
        );
        let angular = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            angular.prioritization_scheme.as_deref(),
            Some("SimpleAngularDistance")
        );
        assert!(prioritization_scheme_differs(
            angular.prioritization_scheme.as_deref()
        ));
    }

    #[test]
    fn interest_management_uses_the_shipped_interval_and_clamps_distance() {
        let plain = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert_eq!(plain.reprioritization_interval_ms, 5000.0);
        assert_eq!(plain.root_reprioritization_distance, 32.0);
        assert!(!plain.objects_culling_by_distance);
        assert!(plain.support_viewer_objects_cache);

        let mut server = server();
        server.set("InterestManagement", "ReprioritizationInterval", "2000.0");
        server.set("InterestManagement", "RootReprioritizationDistance", "10.0");
        let shipped = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(shipped.reprioritization_interval_ms, 2000.0);
        assert_eq!(shipped.root_reprioritization_distance, 32.0);

        server.set("InterestManagement", "ReprioritizationInterval", "2500");
        server.set("InterestManagement", "RootReprioritizationDistance", "64");
        let wider = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(wider.reprioritization_interval_ms, 2500.0);
        assert_eq!(wider.root_reprioritization_distance, 64.0);

        server.set("InterestManagement", "RootReprioritizationDistance", "0");
        let floored = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(floored.root_reprioritization_distance, 32.0);

        server.set("InterestManagement", "ObjectsCullingByDistance", "true");
        assert!(
            RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .objects_culling_by_distance
        );
        server.set(
            "ClientStack.LindenUDP",
            "SupportViewerObjectsCache",
            "false",
        );
        assert!(
            !RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .support_viewer_objects_cache
        );
        server.set("InterestManagement", "ObjectsCullingByDistance", "maybe");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
        server.set("InterestManagement", "ObjectsCullingByDistance", "false");
        server.set("InterestManagement", "ReprioritizationInterval", "nope");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
    }

    /// `[Sounds] MaxDistance`, read the way `SoundModule.Initialise`
    /// (`SoundModule.cs` 64–80) reads it: an absent section and an absent key
    /// inside it are both the code default 100.0f, a key is read as a `float`,
    /// and a value that is not a finite number stops startup. The section's
    /// `Module` key changes nothing **here**: Q613 reads the gate
    /// ([`sounds_module_enabled`], carried by `RegionConfig::sound_enabled`),
    /// and the two keys stay independent — the fixture's `other_module` shape
    /// records the pin disabling the module at a 25.0 distance that still
    /// reads. `the_sounds_module_gate_answers_as_the_pin_did` replays the
    /// gate's own recorded answers.
    #[test]
    fn sounds_max_distance_defaults_to_a_hundred_and_the_module_key_leaves_it_alone() {
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        assert_eq!(read(&server()).unwrap().sound_max_distance, 100.0);

        let mut keyed = server();
        keyed.set("Sounds", "MaxDistance", "42.5");
        assert_eq!(read(&keyed).unwrap().sound_max_distance, 42.5);
        keyed.set("Sounds", "MaxDistance", " 100.0 ");
        assert_eq!(read(&keyed).unwrap().sound_max_distance, 100.0);

        // A section with no key is the code default, and a `Module` naming this
        // assembly or another changes neither the default nor the read: the two
        // keys are independent, as the pin's Initialise answers them.
        let mut named = server();
        named.set(
            "Sounds",
            "Module",
            "OpenSim.Region.CoreModules.dll:SoundModule",
        );
        assert_eq!(read(&named).unwrap().sound_max_distance, 100.0);
        named.set("Sounds", "MaxDistance", "25");
        named.set(
            "Sounds",
            "Module",
            "OpenSim.Region.CoreModules.dll:OtherModule",
        );
        assert_eq!(read(&named).unwrap().sound_max_distance, 25.0);

        for junk in ["", "  ", "nope", "1.0.0"] {
            let mut bad = server();
            bad.set("Sounds", "MaxDistance", junk);
            assert!(
                matches!(
                    read(&bad),
                    Err(RegionConfigError::Value { key, .. }) if key == "MaxDistance"
                ),
                "{junk:?} must be refused as a MaxDistance value"
            );
        }
    }

    /// The measured table behind `sounds_max_distance`, replayed from the
    /// fixture (`docs/found/Q610.md` F8 for the fifteen non-finite and junk
    /// shapes; D243's comma family and trim axis, routed to P5.73a and
    /// measured to completion by Q613 for the other twenty-six): every
    /// `max_distance` entry that carries a `value` was run through the pin's
    /// own `SoundModule.Initialise` by `tools/sound-oracle`, and the reader
    /// must answer exactly what the pin answered — the non-finite float it
    /// gave, down to the bits, or the refusal for a shape the pin threw on.
    /// The one difference in kind: the pin answers NaN as the negative quiet
    /// NaN `ffc00000` and Rust's parser as the positive `7fc00000`, and the
    /// sign is not observable in the distance arithmetic, where every
    /// comparison is false against either, so a NaN answer is asserted by
    /// kind and not by bits.
    #[test]
    fn sounds_max_distance_matches_the_measured_nini_answers() {
        let document: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/sound/geometry.json"))
                .expect("sound geometry fixture");
        let sounds = &document["max_distance"];
        let mut seen = 0;
        for (name, case) in sounds.as_object().expect("the recorded shapes") {
            let Some(value) = case.get("value").and_then(|entry| entry.as_str()) else {
                continue;
            };
            seen += 1;
            let mut server = server();
            server.set("Sounds", "MaxDistance", value);
            let read = RegionConfig::from_configs(&server, &regions())
                .map(|region| region.sound_max_distance);
            if case["threw"].as_bool().expect("the threw flag") {
                let refused = match &read {
                    Err(RegionConfigError::Value { key, .. }) => *key == "MaxDistance",
                    _ => false,
                };
                assert!(
                    refused,
                    "{name}: the pin threw on {value:?}, so the reader must refuse it"
                );
                continue;
            }
            let distance = read.unwrap_or_else(|error| panic!("{name}: {error}"));
            let bits = u32::from_str_radix(
                case["max_distance_bits"]
                    .as_str()
                    .expect("the recorded bits"),
                16,
            )
            .expect("hex bits");
            let nan = bits & 0x7f80_0000 == 0x7f80_0000 && bits & 0x007f_ffff != 0;
            if nan {
                assert!(distance.is_nan(), "{name}: the pin answered NaN");
            } else {
                assert_eq!(distance.to_bits(), bits, "{name}: the pin's answer");
            }
        }
        assert_eq!(seen, 41, "every recorded value shape was replayed");
    }

    /// The `[Sounds] Module` gate (Q613), replayed from the fixture: every
    /// `max_distance` entry carrying an `enabled` answer also records the
    /// `Module` key exactly as the ini carried it (`null` where the key is
    /// absent), and [`sounds_module_enabled`] must answer what the pin's
    /// `Initialise` 75–78 answered — an absent section and an absent key both
    /// on, another module's name off with its own `MaxDistance` still reading,
    /// and the five `module_*` trim spellings holding the reader to the
    /// measured pair of trim sets: the ASCII leading set against a trailing
    /// set that strips NBSP and EN SPACE but **not** NUL, because the
    /// comparison has no float parser behind it to eat one.
    #[test]
    fn the_sounds_module_gate_answers_as_the_pin_did() {
        let document: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/sound/geometry.json"))
                .expect("sound geometry fixture");
        let sounds = &document["max_distance"];
        let mut seen = 0;
        for (name, case) in sounds.as_object().expect("the recorded shapes") {
            let Some(enabled) = case.get("enabled").and_then(|entry| entry.as_bool()) else {
                continue;
            };
            seen += 1;
            let mut server = server();
            match case.get("module_value") {
                Some(value) if !value.is_null() => server.set(
                    "Sounds",
                    "Module",
                    value.as_str().expect("the recorded module value"),
                ),
                _ => {}
            }
            let region = RegionConfig::from_configs(&server, &regions())
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                region.sound_enabled, enabled,
                "{name}: the pin's gate answer for the recorded Module key"
            );
        }
        assert_eq!(seen, 36, "every recorded gate shape was replayed");
    }

    /// The `[Map]`/`[Startup]` `WorldMapModule` key (Q740): the registration
    /// the `refreshmapvisibility` case's `RequestModuleInterface<IWorldMapModule>()`
    /// finds, replayed off the pin. The fixture's `mapkey` rows run the
    /// pin's own `WorldMapModule.Initialise` (WorldMapModule.cs 138-153) and
    /// `HGWorldMapModule.Initialise` (HGWorldMapModule.cs 55-64) over Nini
    /// configs and record both instances' `m_Enabled` — the flag
    /// `AddRegion`'s registration gate (WorldMapModule.cs 156-181, the
    /// inherited HGWorldMapModule.cs 83-88) reads. The stock plugin
    /// registration loads both classes (PluginRegistration.cs 157/159), and
    /// the resolver above enables on either word, so every recorded row is
    /// asserted as `base || hg`. The rows carry the absent-key default the
    /// shipped region resolves (`RegionServerDefaults.ini` 503 leaves the
    /// key commented out), the two enabling words, the empty, `None` and
    /// case-mismatched values — the pin's string `==` is exact — and the
    /// three section-overwrite shapes `Util.GetConfigVarFromSections`
    /// (Util.cs 2154-2173) decides, an explicitly empty value included.
    #[test]
    fn the_world_map_module_key_registers_the_module_it_names() {
        let recording = include_str!("../../../fixtures/map-refresh/cases.txt");
        let mut rows = 0;
        for line in recording.lines().filter(|line| line.starts_with("mapkey ")) {
            let rest = &line["mapkey ".len()..];
            let name = rest.split_whitespace().next().unwrap_or_default();
            let field = |key: &str| {
                rest.split_whitespace()
                    .find_map(|word| word.strip_prefix(key))
                    .unwrap_or_else(|| panic!("{name}: the row has no {key} field"))
            };
            let flag = |value: &str, key: &str| match value {
                "true" => true,
                "false" => false,
                other => panic!("{name}: {key} is {other:?}"),
            };
            let (map, startup) = (field("map="), field("startup="));
            let (base, hg) = (flag(field("base="), "base="), flag(field("hg="), "hg="));

            let mut server = server();
            if map != "-" {
                server.set("Map", "WorldMapModule", map);
            }
            if startup != "-" {
                server.set("Startup", "WorldMapModule", startup);
            }
            // The layered-ini rows: a [Startup] section present without the
            // key, carrying another key instead.
            if let Some(other) = rest
                .split_whitespace()
                .find_map(|word| word.strip_prefix("startup-other="))
            {
                let (key, value) = other
                    .split_once('=')
                    .unwrap_or_else(|| panic!("{name}: startup-other is not key=value"));
                server.set("Startup", key, value);
            }
            let config = RegionConfig::from_configs(&server, &regions()).unwrap();
            assert_eq!(
                config.world_map_module.enabled(),
                base || hg,
                "{name}: [Map]={map:?} [Startup]={startup:?} (base={base}, hg={hg})"
            );
            rows += 1;
        }
        assert_eq!(rows, 13, "the fixture's mapkey rows");
    }

    #[test]
    fn stored_prim_collisions_follow_startup_and_default_to_enabled() {
        let mut server = server();
        let regions = regions();
        assert!(
            RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .collidable_prims
        );
        server.set("Startup", "collidable_prim", "false");
        assert!(
            !RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .collidable_prims
        );
    }

    /// The engine layout follows the pin's keys and defaults: `YEngine` is
    /// the default engine when `DefaultScriptEngine` is absent, and an engine
    /// is loaded only when its own section says `Enabled = true`.
    #[test]
    fn script_engines_follow_the_pin_keys_and_defaults() {
        let mut server = server();
        let regions = regions();
        let read = |server: &Config| {
            RegionConfig::from_configs(server, &regions)
                .unwrap()
                .script_engines
        };
        let absent = read(&server);
        assert_eq!(absent.default_engine, "YEngine");
        assert!(!absent.yengine_loaded);
        assert!(!absent.phlox_loaded);
        assert!(absent.module_order.is_empty());

        server.set("Startup", "DefaultScriptEngine", "InWorldz.Phlox");
        server.set("YEngine", "Enabled", "true");
        server.set("InWorldz.Phlox", "Enabled", "True");
        let shipped = read(&server);
        assert_eq!(shipped.default_engine, "InWorldz.Phlox");
        assert!(shipped.yengine_loaded);
        assert!(shipped.phlox_loaded);
        assert!(!shipped.yengine_state && !shipped.phlox_state);

        server.set("YEngine", "Enabled", "maybe");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
    }

    #[test]
    fn physical_prims_follow_startup_and_default_to_enabled() {
        let mut server = server();
        let regions = regions();
        assert!(
            RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .physical_prims
        );
        server.set("Startup", "physical_prim", "false");
        assert!(
            !RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .physical_prims
        );
        server.set("Startup", "physical_prim", "nope");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
    }

    #[test]
    fn use_trash_on_delete_follows_startup_and_defaults_to_enabled() {
        let mut server = server();
        let regions = regions();
        assert!(
            RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .use_trash_on_delete
        );
        server.set("Startup", "UseTrashOnDelete", "false");
        assert!(
            !RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .use_trash_on_delete
        );
        server.set("Startup", "UseTrashOnDelete", "nope");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
    }

    #[test]
    fn linkset_prims_follow_startup_and_read_zero_when_unbounded() {
        let mut server = server();
        let regions = regions();
        assert_eq!(
            RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .linkset_prims,
            0
        );
        server.set("Startup", "LinksetPrims", "256");
        assert_eq!(
            RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .linkset_prims,
            256
        );
        // The C# `> 0` gate reads a negative capacity as no bound at all.
        server.set("Startup", "LinksetPrims", "-5");
        assert_eq!(
            RegionConfig::from_configs(&server, &regions)
                .unwrap()
                .linkset_prims,
            0
        );
        server.set("Startup", "LinksetPrims", "nope");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
    }

    #[test]
    fn linkset_prims_region_override_replaces_startup_when_positive() {
        let plain = server();
        let mut server = server();
        let read = |server: &Config, regions: &Config| {
            RegionConfig::from_configs(server, regions)
                .unwrap()
                .linkset_prims
        };
        // No region key: the startup value stands (`Scene.cs` 1048).
        server.set("Startup", "LinksetPrims", "256");
        assert_eq!(read(&server, &regions()), 256);
        // No startup key and a positive region key: the region value reads.
        let mut regions = regions();
        regions.set("Ferroan Test", "LinksetPrims", "50");
        assert_eq!(read(&plain, &regions), 50);
        // A positive region value replaces the startup one
        // (`Scene.cs` 1049–1051, `RegionInfo.cs` 683).
        assert_eq!(read(&server, &regions), 50);
        // A region value of 0 or below keeps the startup value, as the C#
        // `> 0` gate does.
        regions.set("Ferroan Test", "LinksetPrims", "0");
        assert_eq!(read(&server, &regions), 256);
        regions.set("Ferroan Test", "LinksetPrims", "-5");
        assert_eq!(read(&server, &regions), 256);
        // A region value that is not an integer stops startup, as Nini's
        // `GetInt` throws (`RegionInfo.cs` 683).
        regions.set("Ferroan Test", "LinksetPrims", "nope");
        assert!(matches!(
            RegionConfig::from_configs(&server, &regions),
            Err(RegionConfigError::Value { key, .. }) if key == "LinksetPrims"
        ));
        // A bad startup value stops startup even under a positive region
        // override. The pin parses the region section first (`RegionInfo.cs`
        // 683, at region-config load, before the `Scene` constructor reads
        // `[Startup]` at `Scene.cs` 1048), so with both bad the pin's throw
        // names the region section; this reads the startup default first and
        // names that. Both stop startup either way.
        regions.set("Ferroan Test", "LinksetPrims", "50");
        server.set("Startup", "LinksetPrims", "nope");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
    }

    #[test]
    fn stored_prim_scale_settings_follow_startup_and_region_overrides() {
        use ferroan_scene::{PhysicsScaleLimits, PrimScaleLimits};
        let mut server = server();
        let mut regions = regions();
        let read = |server: &Config, regions: &Config| {
            let config = RegionConfig::from_configs(server, regions).unwrap();
            (config.prim_scale_limits, config.physics_scale_limits)
        };
        let defaults = PhysicsScaleLimits {
            nonphys_min: 0.001,
            nonphys_max: 256.0,
            phys_min: 0.01,
            phys_max: 10.0,
        };
        assert_eq!(read(&server, &regions), (None, defaults));
        server.set("Startup", "ClampPrimSize", "true");
        assert_eq!(
            read(&server, &regions),
            (
                Some(PrimScaleLimits {
                    min: 0.001,
                    max: 256.0
                }),
                defaults
            )
        );
        server.set("Startup", "NonPhysicalPrimMin", "0.25");
        server.set("Startup", "NonPhysicalPrimMax", "64.5");
        regions.set("Ferroan Test", "NonPhysicalPrimMin", "-1");
        regions.set("Ferroan Test", "NonPhysicalPrimMax", "0");
        let sized = PhysicsScaleLimits {
            nonphys_min: 0.25,
            nonphys_max: 64.5,
            phys_min: 0.01,
            phys_max: 10.0,
        };
        assert_eq!(
            read(&server, &regions),
            (
                Some(PrimScaleLimits {
                    min: 0.25,
                    max: 64.5
                }),
                sized
            )
        );
        server.set("Startup", "ClampPrimSize", "false");
        regions.set("Ferroan Test", "ClampPrimSize", "true");
        regions.set("Ferroan Test", "NonPhysicalPrimMin", "0.00001");
        regions.set("Ferroan Test", "NonPhysicalPrimMax", "70000");
        let floored = PhysicsScaleLimits {
            nonphys_min: 0.001,
            nonphys_max: 65536.0,
            phys_min: 0.01,
            phys_max: 10.0,
        };
        assert_eq!(
            read(&server, &regions),
            (
                Some(PrimScaleLimits {
                    min: 0.001,
                    max: 65536.0
                }),
                floored
            )
        );
        regions.set("Ferroan Test", "NonPhysicalPrimMax", "3.5");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
        regions.set("Ferroan Test", "NonPhysicalPrimMax", "32");
        server.set("Startup", "PhysicalPrimMin", "0.2");
        server.set("Startup", "PhysicalPrimMax", "4.5");
        regions.set("Ferroan Test", "PhysicalPrimMin", "0.00001");
        regions.set("Ferroan Test", "PhysicalPrimMax", "9000");
        assert_eq!(
            read(&server, &regions).1,
            PhysicsScaleLimits {
                nonphys_min: 0.001,
                nonphys_max: 32.0,
                phys_min: 0.01,
                phys_max: 2048.0,
            }
        );
        regions.set("Ferroan Test", "PhysicalPrimMax", "8");
        regions.set("Ferroan Test", "PhysicalPrimMin", "0");
        assert_eq!(
            read(&server, &regions).1,
            PhysicsScaleLimits {
                nonphys_min: 0.001,
                nonphys_max: 32.0,
                phys_min: 0.2,
                phys_max: 8.0,
            }
        );
        regions.set("Ferroan Test", "PhysicalPrimMax", "3.5");
        assert!(RegionConfig::from_configs(&server, &regions).is_err());
    }

    #[test]
    fn initial_terrain_is_the_island_unless_exactly_flat() {
        use ferroan_scene::InitialTerrain;
        let plain = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert_eq!(plain.initial_terrain, InitialTerrain::PinheadIsland);
        for (setting, expected) in [
            ("flat", InitialTerrain::Flat),
            ("Flat", InitialTerrain::PinheadIsland),
            ("pinhead-island", InitialTerrain::PinheadIsland),
        ] {
            let mut server = server();
            server.set("Terrain", "InitialTerrain", setting);
            let config = RegionConfig::from_configs(&server, &regions()).unwrap();
            assert_eq!(config.initial_terrain, expected, "{setting}");
        }
    }

    #[test]
    fn grid_coordinates_and_advertised_address_are_separate_from_bind_address() {
        let region = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert_eq!(region.location, [1000, 1001]);
        assert_eq!(region.handle(), (256000u64 << 32) | 256256);
        assert_eq!(region.http_bind, "127.0.0.2:9100".parse().unwrap());
        assert_eq!(region.udp_bind, "127.0.0.1:9100".parse().unwrap());
        assert_eq!(region.server_uri, "http://127.0.0.1:9100/");
        assert_eq!(region.size, [256, 256]);
    }

    /// `RegionConfig::handle()` against the capture: the fixture records the
    /// pin's own `RegionInfo.RegionHandle` beside the world locs the oracle
    /// configured — `Util.UIntsToLong(WorldLocX, WorldLocY)`, `(X << 32) | Y`
    /// (`Util.cs` 398-401, `RegionInfo.cs` 427-430) — and the pin's production
    /// region reaches those world locs through the `RegionLocX`/`RegionLocY`
    /// setters, which multiply the configured map coordinates by 256
    /// (`RegionInfo.cs` 399-411). A config at `Location = world loc / 256`
    /// must therefore advertise exactly the recorded handle: a packer that
    /// swapped the halves, or that dropped or doubled the `* 256`, answers a
    /// handle no recorded case carries, and the handshake and the parcel-info
    /// reply would disagree with the pin while every literal-only test stayed
    /// green — the literal above restates this formula, and only the recording
    /// says the formula is the pin's.
    #[test]
    fn the_advertised_handle_is_the_packing_of_the_recorded_world_locs() {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/parcel-info/observations.json"),
        )
        .expect("the fixture reads");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
        let mut checked = 0;
        for case in fixture["cases"].as_array().expect("the cases") {
            let input = &case["input"];
            let world_x = input["worldLocX"].as_u64().expect("the world X");
            let world_y = input["worldLocY"].as_u64().expect("the world Y");
            let recorded = case["observed"]["regionHandle"]
                .as_str()
                .expect("the recorded handle")
                .parse::<u64>()
                .expect("the recorded handle parses");
            // The pin's world locs sit on 256 m grid points — the setters
            // multiply the map coordinates by `Constants.RegionSize` — so the
            // configured location is the world loc over 256.
            assert_eq!(world_x % 256, 0, "the world X is on a grid point");
            assert_eq!(world_y % 256, 0, "the world Y is on a grid point");
            let mut regions = regions();
            regions.set(
                "Ferroan Test",
                "Location",
                &format!("{},{}", world_x / 256, world_y / 256),
            );
            let config = RegionConfig::from_configs(&server(), &regions).unwrap();
            assert_eq!(
                config.handle(),
                recorded,
                "the case's recorded handle is the config's packing"
            );
            checked += 1;
        }
        // Every case the fixture carries: the floor catches a lost case the
        // way the replay's does.
        assert!(checked >= 38, "only {checked} cases checked");
    }

    #[test]
    fn circuit_settings_follow_csharp_units_defaults_and_zero_rto_override() {
        let mut server = server();
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            config.circuit_timing.default_rto,
            Duration::from_millis(1000)
        );
        assert_eq!(config.circuit_timing.max_rto, Duration::from_millis(3000));
        assert_eq!(config.circuit_timing.ack_timeout, Duration::from_secs(60));
        assert_eq!(
            config.circuit_timing.paused_ack_timeout,
            Duration::from_secs(300)
        );
        for (key, setting) in [
            ("DefaultRTO", "750"),
            ("MaxRTO", "6000"),
            ("AckTimeout", "90"),
            ("PausedAckTimeout", "420"),
        ] {
            server.set("ClientStack.LindenUDP", key, setting);
        }
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            config.circuit_timing.default_rto,
            Duration::from_millis(750)
        );
        assert_eq!(config.circuit_timing.max_rto, Duration::from_millis(6000));
        assert_eq!(config.circuit_timing.ack_timeout, Duration::from_secs(90));
        assert_eq!(
            config.circuit_timing.paused_ack_timeout,
            Duration::from_secs(420)
        );
        server.set("ClientStack.LindenUDP", "DefaultRTO", "0");
        server.set("ClientStack.LindenUDP", "MaxRTO", "0");
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            config.circuit_timing.default_rto,
            Duration::from_millis(1000)
        );
        assert_eq!(config.circuit_timing.max_rto, Duration::from_millis(3000));
    }

    #[test]
    fn throttle_caps_follow_throttle_rates_and_the_udp_server() {
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        // No [ClientStack.LindenUDP]: the scene bucket is built with 0.
        assert_eq!(
            config.circuit_throttle,
            CircuitThrottle {
                client_max_bps: 640_000,
                scene_max_bps: 0,
            }
        );
        let mut server = server();
        server.set("ClientStack.LindenUDP", "DefaultRTO", "0");
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(config.circuit_throttle, CircuitThrottle::default());
        assert_eq!(config.circuit_throttle.scene_max_bps, 6_250_000);
        for (setting, expected) in [
            ("100", 6_250),
            (" 320000 ", 320_000),
            ("9000000", 1_000_000),
            ("-4", 6_250),
            ("1.5", 640_000),
            ("fast", 640_000),
            ("", 640_000),
        ] {
            server.set("ClientStack.LindenUDP", "client_throttle_max_bps", setting);
            let config = RegionConfig::from_configs(&server, &regions()).unwrap();
            assert_eq!(
                config.circuit_throttle.client_max_bps, expected,
                "{setting:?}"
            );
        }
        for (setting, expected) in [("0", 0), ("-1", -1), ("+125000", 125_000)] {
            server.set("ClientStack.LindenUDP", "scene_throttle_max_bps", setting);
            let config = RegionConfig::from_configs(&server, &regions()).unwrap();
            assert_eq!(
                config.circuit_throttle.scene_max_bps, expected,
                "{setting:?}"
            );
        }
        for setting in ["many", "2147483648", ""] {
            server.set("ClientStack.LindenUDP", "scene_throttle_max_bps", setting);
            assert!(
                matches!(
                    RegionConfig::from_configs(&server, &regions()),
                    Err(RegionConfigError::Value {
                        key: "scene_throttle_max_bps",
                        ..
                    })
                ),
                "{setting:?}"
            );
        }
    }

    #[test]
    fn invalid_or_overflowing_circuit_timer_settings_are_refused() {
        for (key, setting) in [
            ("DefaultRTO", "-1"),
            ("MaxRTO", "2147483648"),
            ("AckTimeout", "0"),
            ("PausedAckTimeout", "2147484"),
            ("AckTimeout", "not-a-number"),
        ] {
            let mut server = server();
            server.set("ClientStack.LindenUDP", key, setting);
            assert!(
                matches!(RegionConfig::from_configs(&server, &regions()), Err(RegionConfigError::Value { key: actual, .. }) if actual == key)
            );
        }
    }

    #[test]
    fn arrival_preserves_login_position_and_uses_region_identity() {
        let mut region = RegionConfig::from_configs(&server(), &regions()).unwrap();
        region.channel_version = "Configured server identity".into();
        let arrival = region.arrival([17.0, 29.0, 0.0]);
        assert_eq!(arrival.position, [17.0, 29.0, 0.0]);
        assert_eq!(arrival.look_at, [0.99, 0.042, 0.0]);
        assert_eq!(arrival.region_handle, (256000u64 << 32) | 256256);
        assert_eq!(arrival.channel_version, "Configured server identity");
        assert!(arrival.teleport.is_none());
    }

    #[test]
    fn captured_full_region_bypass_matches_the_staff_gate() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/access/full-region.json"))
                .unwrap();
        assert_eq!(
            fixture["pin"].as_str().unwrap(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        assert_eq!(fixture["agent_limit"].as_u64().unwrap(), 0);
        let owner = Uuid::parse_str(fixture["owner"].as_str().unwrap()).unwrap();
        let manager = Uuid::parse_str(fixture["manager"].as_str().unwrap()).unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 20);
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let mut config = server();
            config.set("Estates", "DefaultEstateOwnerUUID", &owner.to_string());
            for (section, modules, permissions) in [
                (
                    "Startup",
                    "permissionmodules",
                    "serverside_object_permissions",
                ),
                (
                    "Permissions",
                    "permissions_modules_override",
                    "permissions_serverside_override",
                ),
            ] {
                if let Some(value) = case[modules].as_str() {
                    config.set(section, "permissionmodules", value);
                }
                if let Some(value) = case[permissions].as_bool() {
                    config.set(
                        section,
                        "serverside_object_permissions",
                        if value { "true" } else { "false" },
                    );
                }
            }
            for key in [
                "allow_grid_gods",
                "region_owner_is_god",
                "region_manager_is_god",
                "force_grid_gods_only",
            ] {
                config.set(
                    "Permissions",
                    key,
                    if case[key].as_bool().unwrap() {
                        "true"
                    } else {
                        "false"
                    },
                );
            }
            // These four captures run the module in isolation. A region with
            // secure loading enabled would reject their required module list.
            if matches!(
                name,
                "default-module-absent"
                    | "default-module-empty"
                    | "default-module-case-sensitive"
                    | "default-module-in-list"
            ) {
                config.set("Startup", "SecurePermissionsLoading", "false");
            }
            let region = RegionConfig::from_configs(&config, &regions()).unwrap();
            let mut gate = crate::staff::StaffGate::from_config(&region);
            gate.set_managers(vec![manager]);
            let agent = Uuid::parse_str(case["agent"].as_str().unwrap()).unwrap();
            let level = i32::try_from(case["user_level"].as_i64().unwrap()).unwrap();
            if region.staff_permissions != StaffPermissions::Enforce {
                assert!(!gate.needs_account_level(agent), "{name}");
            }
            let success = case["success"].as_bool().unwrap();
            assert_eq!(
                gate.bypasses(agent, Some(level)),
                success,
                "{name} disagreed with CheckLandPositionAccess"
            );
            let reason = case["reason"].as_str().unwrap();
            if success {
                assert_eq!(reason, "", "{name}");
            } else {
                assert_eq!(reason, "The region is full", "{name}");
            }
        }
    }

    #[test]
    fn full_region_permissions_follow_the_selected_module_and_section_order() {
        let mut server = server();
        let mode = |server: &Config| {
            RegionConfig::from_configs(server, &regions())
                .unwrap()
                .staff_permissions
        };
        assert_eq!(mode(&server), StaffPermissions::Enforce);
        server.set("Startup", "serverside_object_permissions", "false");
        assert_eq!(mode(&server), StaffPermissions::Bypass);
        server.set("Permissions", "serverside_object_permissions", "true");
        assert_eq!(mode(&server), StaffPermissions::Enforce);
        server.set("Startup", "permissionmodules", "PrimLimitsModule");
        assert_eq!(mode(&server), StaffPermissions::NoModule);
        server.set(
            "Permissions",
            "permissionmodules",
            "PrimLimitsModule, DefaultPermissionsModule ",
        );
        assert_eq!(mode(&server), StaffPermissions::Enforce);
        server.set("Permissions", "permissionmodules", "PrimLimitsModule");
        server.set("Permissions", "serverside_object_permissions", "unused");
        assert_eq!(mode(&server), StaffPermissions::NoModule);
        // The GodController reads the god keys with or without the module
        // (`GodController.cs` 74–112), so a value that is neither true nor
        // false stops startup under NoModule too, as it does under the
        // module. `serverside_object_permissions` stays unread: the module
        // list decides the mode before it is read.
        server.set("Permissions", "allow_grid_gods", "unused");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
    }

    /// `allowed_script_editors`, the `[Permissions]` over `[Startup]` key
    /// `PermissionsModule.Initialise` (143–239) reads through
    /// `ParseUserSetConfigSetting` (583–610): `[Permissions]` overwrites
    /// `[Startup]` (`Util.cs` 2140–2174), the default is spelled as its own
    /// name, `gods` folds into `Administrators` before the match (592–593), the
    /// compare reads no case (598), and a value the pin cannot parse leaves the
    /// default behind the pin's own error log (600–605). That last is not an
    /// error here either: `ScriptEditors::read` reads no `Result` where
    /// `permission_flag` does, because the pin carries on past its log line and
    /// `config.rs` holds no logger to write one to.
    #[test]
    fn the_script_editor_set_reads_permissions_then_startup() {
        let editors = |server: &Config| {
            RegionConfig::from_configs(server, &regions())
                .unwrap()
                .script_editors
        };
        // No key anywhere: the shipped `[Permissions]` block carries it
        // commented out with `all` as its documented default
        // (`RegionServerDefaults.ini` 599–603).
        let mut configured = server();
        assert_eq!(editors(&configured), ScriptEditors::All);
        // Both spellings of the restricted set, and no regard for case. The
        // number the enum declares `Administrators` as (70–74) is the same
        // setting: an operator who writes the value rather than its name gets
        // the restricted set, which is what `Enum.Parse` at 598 answers for it.
        // A list of names is combined by the same parse, so it answers when any
        // part does, and the whitespace it trims is trimmed here too.
        for value in [
            "administrators",
            "Administrators",
            "ADMInistrators",
            "gods",
            "Gods",
            "GODS",
            "1",
            "01",
            "+1",
            " 1 ",
            " administrators ",
            "All,Administrators",
            "Administrators,All",
            "all,administrators",
            "All , Administrators",
            "Administrators,Administrators",
        ] {
            configured.set("Permissions", "allowed_script_editors", value);
            assert_eq!(
                editors(&configured),
                ScriptEditors::Administrators,
                "{value}"
            );
        }
        // `[Permissions]` overwrites `[Startup]`, and the overwrite is the whole
        // key's value rather than the part of it that is not blank. Nini
        // 0.9.2.16 keeps an empty value as the section's own —
        // `Configs["Permissions"].GetString("allowed_script_editors", "All")`
        // answers `""` for both `key =` in a file and `Set(key, "")` — so the
        // walk at `Util.cs` 2156-2172 carries it into the parse at 598, which
        // throws on it and leaves the default. [`ScriptEditors::read`] carries
        // the value verbatim for the same reason, so a blank in `[Permissions]`
        // answers `All` and does not fall through to `[Startup]`. The fixture's
        // `user_set_parse` section carries both pairs
        // (`("gods", "")` and `("gods", "   ")`, each answered `All` by the pin),
        // and `the_script_editor_grammar_is_the_recorded_one` holds every row.
        configured.set("Permissions", "allowed_script_editors", "all");
        configured.set("Startup", "allowed_script_editors", "gods");
        assert_eq!(editors(&configured), ScriptEditors::All);
        for blank in ["", "   "] {
            configured.set("Permissions", "allowed_script_editors", blank);
            assert_eq!(
                editors(&configured),
                ScriptEditors::All,
                "{blank:?} is a value the walk carries, not a missing key"
            );
        }
        // The fold at 592-593 compares the whole setting to `gods` exactly, so a
        // padded one does not fold and the parse at 598 then trims `gods` and
        // finds no member to name. The trim is the parse's and not the read's,
        // and the three rows are the fixture's own.
        configured.set("Startup", "allowed_script_editors", "");
        for (value, expected) in [
            ("gods", ScriptEditors::Administrators),
            (" gods ", ScriptEditors::All),
            ("GODS\n", ScriptEditors::All),
        ] {
            configured.set("Permissions", "allowed_script_editors", value);
            assert_eq!(editors(&configured), expected, "{value:?}");
        }
        // `[Startup]` alone answers, which needs `[Permissions]` to hold no such
        // key: the walk skips a section that does not hold it rather than
        // carrying an empty over it, and so does the read.
        let mut startup_only = server();
        startup_only.set("Startup", "allowed_script_editors", "gods");
        assert_eq!(editors(&startup_only), ScriptEditors::Administrators);
        // A value the pin cannot parse leaves the default and does not stop the
        // region: `ParseUserSetConfigSetting` logs and carries on (600–605).
        for value in ["perhaps", "admin", "Administratorss", "0", "true"] {
            let mut unparseable = server();
            unparseable.set("Permissions", "allowed_script_editors", value);
            assert_eq!(editors(&unparseable), ScriptEditors::All, "{value}");
        }
    }

    /// The whole grammar held to the rows the pin recorded of itself
    /// (`fixtures/viewer-bakes/cases.json`, `user_set_parse`): every value read
    /// in `[Permissions]` with nothing underneath it, and every section pair
    /// `Util.GetConfigVarFromSections` walks. [`parses_as_administrators`] states
    /// the rule and [`ScriptEditors::read`] states the value the rule is applied
    /// to; this test says whether the two together are the answer the pin gives,
    /// on all eighty rows and not on a sample of them.
    #[test]
    fn the_script_editor_grammar_is_the_recorded_one() {
        let document: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/viewer-bakes/cases.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let recorded = &document["user_set_parse"];
        assert_eq!(recorded["setting"].as_str(), Some("allowed_script_editors"));
        assert_eq!(recorded["enum"].as_str(), Some("UserSet"));
        let editors = |server: &Config| {
            RegionConfig::from_configs(server, &regions())
                .unwrap()
                .script_editors
        };
        let verdict = |row: &serde_json::Value| {
            if row["administrators"].as_bool().unwrap() {
                ScriptEditors::Administrators
            } else {
                ScriptEditors::All
            }
        };
        // The values. [`server`] holds no `[Startup]` section, so the walk has one
        // section to carry, which is the read the oracle made. The two blank rows
        // are worth their place — the parse throwing on them is the reason the
        // default survives — but this loop on its own cannot tell a read that
        // filtered a blank from one that carried it, there being nothing
        // underneath to fall through to. The section pairs below can.
        let values = recorded["values"].as_array().unwrap();
        assert!(values.len() >= 60, "{} values recorded", values.len());
        for row in values {
            let raw = row["permissions"].as_str().unwrap();
            let mut server = server();
            server.set("Permissions", "allowed_script_editors", raw);
            assert_eq!(
                editors(&server),
                verdict(row),
                "{raw:?} in [Permissions], which the pin parsed as {:?} and read as {}",
                row["parsed"].as_str().unwrap(),
                if row["administrators"].as_bool().unwrap() {
                    "Administrators"
                } else {
                    "All"
                }
            );
        }

        // The section pairs. A null side is a section the source does not hold,
        // which is what `Configs[name]` answers `null` for at 2157-2159 and what
        // makes the walk skip it, so the key is left out rather than set. Two of
        // the sixteen — `("gods", "")` and `("gods", "   ")` — are the pair a
        // read that filtered the blank would answer differently on: it would fall
        // through to `[Startup]` and answer `Administrators`, the one direction
        // that costs an operator a save the pin admits. The verbatim read answers
        // the recorded `All` on both, as it does on the other fourteen.
        let sections = recorded["sections"].as_array().unwrap();
        assert!(
            sections.len() >= 16,
            "{} section pairs recorded",
            sections.len()
        );
        let mut blank_over_value = 0;
        for row in sections {
            let mut server = server();
            if let Some(raw) = row["permissions"].as_str() {
                server.set("Permissions", "allowed_script_editors", raw);
            }
            if let Some(raw) = row["startup"].as_str() {
                server.set("Startup", "allowed_script_editors", raw);
            }
            blank_over_value += usize::from(
                row["permissions"]
                    .as_str()
                    .is_some_and(|raw| raw.trim().is_empty())
                    && row["startup"]
                        .as_str()
                        .is_some_and(|raw| !raw.trim().is_empty()),
            );
            assert_eq!(
                editors(&server),
                verdict(row),
                "[Permissions] {:?} over [Startup] {:?}",
                row["permissions"].as_str(),
                row["startup"].as_str()
            );
        }
        // The count keeps a row the fixture loses from turning this into a test
        // of nothing, and says which pair the verbatim value decided.
        assert_eq!(
            blank_over_value, 2,
            "section pairs a blank overwrites a value with"
        );
    }

    /// `[Startup] ScriptEngineChoice`, the key that decides whether a save offers
    /// a compile target at all. `Scene.cs` reads it once, at 1079, through
    /// `startupConfig.GetBoolean` over the field's own default of `true` (433) —
    /// the shipped answer (`RegionServerDefaults.ini` 336) — and `startupConfig`
    /// is `m_config.Configs["Startup"]` (972). So the key is read under `[Startup]`
    /// alone and never through `GetConfigVarFromSections`: no `[Permissions]`
    /// section is consulted and no value falls through one into the other. Nini
    /// 0.9.2.16's `GetBoolean`, measured over the pinned package, answers `true`
    /// or `false` case-insensitively, answers the default when the key is absent,
    /// and throws `ArgumentException` on an empty value and on `1`, `0`, `yes`,
    /// `no` and `perhaps` alike, so a region whose ini carries anything else does
    /// not start. [`boolean_or`] makes the same refusal an error rather than a
    /// default and reads the same one section, which is an agreement here and not
    /// the divergence the paired reads above part on.
    #[test]
    fn the_engine_choice_reads_startup_alone() {
        let choice = |server: &Config| {
            RegionConfig::from_configs(server, &regions())
                .unwrap()
                .script_engine_choice
        };
        // No key anywhere: the field's own default, which is the shipped answer.
        let mut configured = server();
        assert!(choice(&configured));
        // The two spellings, in either case, as `GetBoolean` answers them.
        for (value, expected) in [
            ("true", true),
            ("false", false),
            ("TRUE", true),
            ("False", false),
        ] {
            configured.set("Startup", "ScriptEngineChoice", value);
            assert_eq!(choice(&configured), expected, "{value:?}");
        }
        // A value the pin's `GetBoolean` throws on stops the region here rather
        // than leaving the default behind: an empty value and a number are both
        // errors, not a `false`.
        for value in ["", "   ", "1", "0", "yes", "no", "perhaps"] {
            configured.set("Startup", "ScriptEngineChoice", value);
            assert!(
                RegionConfig::from_configs(&configured, &regions()).is_err(),
                "{value:?} is not a value the pin's read survives"
            );
        }
        // The pin reads `[Startup]` alone (972, 1079), so a `[Permissions]` key of
        // the same name — the section every other permissions read consults — is
        // not consulted here either.
        let mut only_permissions = server();
        only_permissions.set("Permissions", "ScriptEngineChoice", "false");
        assert!(choice(&only_permissions));
        only_permissions.set("Permissions", "ScriptEngineChoice", "not a value");
        assert!(choice(&only_permissions));
    }

    /// Whether a copy widens the item's permissions to its next owner is the
    /// region's `PropagatePermissions()` answer. With no permissions module no
    /// handler answers and the region propagates (`Scene.Permissions.cs`
    /// 236–248); `PermissionsModule` answers false while server-side object
    /// permissions are off (159, 684–690) and otherwise reads the
    /// `propagate_permissions` key, whose code default is true (159).
    #[test]
    fn the_propagate_answer_follows_the_module_and_the_key() {
        let propagate = |server: &Config| {
            RegionConfig::from_configs(server, &regions())
                .unwrap()
                .propagate_permissions
        };
        // A value that is neither true nor false is an error, not a default.
        let mut broken = server();
        broken.set("Permissions", "propagate_permissions", "perhaps");
        assert!(RegionConfig::from_configs(&broken, &regions()).is_err());
        let mut server = server();
        // No key anywhere: the code default is true.
        assert!(propagate(&server));
        // `[Permissions]` overwrites `[Startup]`, and an empty value falls
        // through here as it does for every [`nonempty`] read. The pin does not
        // fall through. Nini 0.9.2.16's `GetBoolean` was measured over the
        // pinned package: it answers `true` or `false` case-insensitively,
        // answers the default when the key is absent, and **throws**
        // `ArgumentException` on an empty value and on `1`, `0`, `yes`, `no` and
        // `perhaps` alike. The walk at `Util.cs` 2156-2172 therefore carries the
        // empty into `cnf.GetBoolean` at `PermissionsModule.cs` 159, where
        // nothing catches it and the region does not start. [`boolean_or`]
        // refuses the same values it refuses, so the two part on the blank
        // alone: an uncaught exception against a fall-through to `[Startup]`.
        // That divergence is this key's alone. `allowed_script_editors` went
        // through the same walk and met the same blank, but the pin reads it with
        // `Enum.Parse` inside a `try` that logs and carries on (598-605), so
        // carrying the blank verbatim costs nothing there and
        // [`ScriptEditors::read`] does carry it; this key is read with
        // `GetBoolean` and nothing catches it. `docs/found/Q857.md` records what
        // the blank leaves on each.
        server.set("Permissions", "propagate_permissions", "false");
        assert!(!propagate(&server));
        server.set("Permissions", "propagate_permissions", "");
        server.set("Startup", "propagate_permissions", "false");
        assert!(!propagate(&server));
        server.set("Startup", "propagate_permissions", "true");
        assert!(propagate(&server));
        // Server-side object permissions off: the module answers false whatever
        // the key says.
        server.set("Permissions", "propagate_permissions", "true");
        server.set("Startup", "serverside_object_permissions", "false");
        assert!(!propagate(&server));
        server.set("Permissions", "serverside_object_permissions", "true");
        assert!(propagate(&server));
        // No permissions module: no handler answers, and the region propagates
        // whatever the key says.
        server.set("Permissions", "propagate_permissions", "false");
        server.set("Permissions", "serverside_object_permissions", "unused");
        server.set("Startup", "permissionmodules", "PrimLimitsModule");
        assert!(propagate(&server));
    }

    #[test]
    fn secure_permissions_loading_names_the_first_missing_module() {
        let mut server = server();
        server.set("Permissions", "SecurePermissionsLoading", "false");
        for (list, missing) in [
            ("Other", "Other"),
            ("", ""),
            ("defaultpermissionsmodule", "defaultpermissionsmodule"),
            ("DefaultPermissionsModule, First, Last", "First"),
        ] {
            server.set("Startup", "permissionmodules", list);
            assert!(
                matches!(
                    RegionConfig::from_configs(&server, &regions()),
                    Err(RegionConfigError::MissingPermissionModule(name)) if name == missing
                ),
                "{list:?}"
            );
        }
        server.set("Startup", "SecurePermissionsLoading", "false");
        server.set("Startup", "permissionmodules", "Other");
        assert_eq!(
            StaffPermissions::read(&server).unwrap(),
            StaffPermissions::NoModule
        );
    }

    #[test]
    fn a_disabled_required_module_is_missing_at_startup() {
        let mut server = server();
        server.set("Modules", "Setup_DefaultPermissionsModule", "disabled");
        assert!(matches!(
            RegionConfig::from_configs(&server, &regions()),
            Err(RegionConfigError::MissingPermissionModule(name)) if name == "DefaultPermissionsModule"
        ));
        server.set("Startup", "SecurePermissionsLoading", "false");
        assert_eq!(
            StaffPermissions::read(&server).unwrap(),
            StaffPermissions::NoModule
        );

        server.set("Startup", "SecurePermissionsLoading", "true");
        server.set("Startup", "permissionmodules", "PrimLimitsModule");
        assert_eq!(
            StaffPermissions::read(&server).unwrap(),
            StaffPermissions::NoModule
        );
        server.set("Modules", "Setup_PrimLimitsModule", "disabled");
        assert!(matches!(
            StaffPermissions::read(&server),
            Err(RegionConfigError::MissingPermissionModule(name)) if name == "PrimLimitsModule"
        ));
    }

    /// The commands module's presence (Q741). `RegionModulesControllerPlugin.cs`
    /// 352-356 reads `[Modules] Setup_<id>` with an empty default and skips the
    /// module only on the one word `disabled`, compared ordinally, so a region
    /// that names no key loads it — the stock region — and the estate debug
    /// request reaches the physics worker. A different spelling is not that
    /// word and loads it too.
    #[test]
    fn the_scene_commands_module_loads_unless_its_key_says_disabled() {
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(
            config.scene_commands_module,
            "a region that names no key loads the module"
        );
        let mut source = server();
        source.set("Modules", "Setup_SceneCommandsModule", "disabled");
        assert!(
            !RegionConfig::from_configs(&source, &regions())
                .unwrap()
                .scene_commands_module
        );
        // Another module's key leaves this one alone.
        let mut source = server();
        source.set("Modules", "Setup_TreePopulatorModule", "disabled");
        assert!(
            RegionConfig::from_configs(&source, &regions())
                .unwrap()
                .scene_commands_module
        );
        for value in ["Disabled", "no", ""] {
            let mut source = server();
            source.set("Modules", "Setup_SceneCommandsModule", value);
            assert!(
                RegionConfig::from_configs(&source, &regions())
                    .unwrap()
                    .scene_commands_module,
                "{value:?} is not the word the pin refuses"
            );
        }
    }

    /// The presence module's gate (Q862), walked through the region's own config
    /// pass. `RegionModulesControllerPlugin.cs` 256-284's `CheckModuleEnabled`
    /// answers `[Modules] Setup_PresenceModule` for every shared module the
    /// plugin discovered, and the review of 27 December 2026 found this gate
    /// carrying only its first branch — the one word `disabled` at 267 — so
    /// `Disabled` and `no`, which are neither that word nor the module's class,
    /// loaded a handler the pin leaves unregistered. They unload it here now, and
    /// a region that names no key still loads it: the stock region, and the
    /// control the (322) and (323) notices depend on.
    #[test]
    fn the_presence_module_gate_carries_the_pins_class_branch() {
        // 263: an absent key, and a key present and empty.
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(
            config.presence_module,
            "a region that names no key loads the module"
        );
        let mut source = server();
        source.set("Modules", "Setup_PresenceModule", "");
        assert!(
            RegionConfig::from_configs(&source, &regions())
                .unwrap()
                .presence_module,
            "an empty value is the pin's empty moduleString and loads the module"
        );
        // Another module's key leaves this one alone.
        let mut source = server();
        source.set("Modules", "Setup_GroupsModule", "disabled");
        assert!(
            RegionConfig::from_configs(&source, &regions())
                .unwrap()
                .presence_module
        );
        // 267, then 278-280 for every value that names no class the module has.
        // The last is the module's own simple name under the namespace OpenSim
        // carried before the reorganisation the pin's tree records, which is the
        // mistake an operator's old ini makes.
        for value in [
            "disabled",
            "Disabled",
            "no",
            "OPENSIM.REGION.COREMODULES.AVATAR.INSTANTMESSAGE.PRESENCEMODULE",
            "PresenceModule",
            "8002/SomeOtherModule",
            "OpenSim.Region.OptionalModules.Presence.PresenceModule",
        ] {
            let mut source = server();
            source.set("Modules", "Setup_PresenceModule", value);
            assert!(
                !RegionConfig::from_configs(&source, &regions())
                    .unwrap()
                    .presence_module,
                "{value:?} is not the word 267 refuses and not the class 279 \
                 accepts, so the pin does not load the module"
            );
        }
        // 271-277 and 279: the module's own full type name, with and without a
        // port in front of it.
        let ported = format!("8002/{PRESENCE_MODULE_CLASS}");
        for value in [PRESENCE_MODULE_CLASS, ported.as_str()] {
            let mut source = server();
            source.set("Modules", "Setup_PresenceModule", value);
            assert!(
                RegionConfig::from_configs(&source, &regions())
                    .unwrap()
                    .presence_module,
                "{value:?} names the class the pin registers at 279"
            );
        }
    }

    /// Q920 finding 1, row P6.46: which user-management module
    /// `[Modules] UserManagementModule` selects, and whether it selects one at all.
    ///
    /// Four answers, each read off the pinned C# rather than guessed. An absent
    /// **section** is its own answer and not the base module's default, because Nini
    /// answers null for a section the file does not hold and
    /// `UserManagementModule.cs` 97 dereferences it with no null test — the
    /// `NullReferenceException` TB427 records — which
    /// `DotNetCorePluginLoader.cs` 169-194 catches per plugin, so neither module
    /// reaches `m_Enabled = true` at 100 and the region starts without a picker. An
    /// absent **key** inside a present section enables the base module and only it,
    /// because 97 passes the module's own `Name` (111-114) as the default while
    /// `HGUserManagementModule.cs` 48 passes `null` against its own `Name` (57-60).
    /// A value naming neither leaves both off, and the comparison is ordinal as
    /// C#'s `==` on strings is, so a value in another case selects nothing.
    ///
    /// The quoted row is the two shipped hypergrid configurations:
    /// `StandaloneHypergrid.ini` 28 and `GridHypergrid.ini` 32 both spell the key
    /// `"HGUserManagementModule"`, and Nini 0.9.2.16 strips a value's surrounding
    /// double quotes — measured over the pinned `nini-core` package — so the value
    /// arrives unquoted on both sides. `ferroan-config` does the same
    /// (`crates/ferroan-config/src/parse.rs` 400-434, the quote consumed at
    /// 409-415), and a reading that kept it would answer `Disabled` for the
    /// configuration the pin ships.
    #[test]
    fn the_user_management_module_key_selects_the_module_or_none() {
        let selected = |modules: &str| {
            let extra = if modules.is_empty() {
                String::new()
            } else {
                format!("[Modules]\n{modules}\n")
            };
            let config = RegionConfig::from_configs(&server_with(&extra), &regions())
                .expect("a configuration the pin reads");
            (config.user_management, config.user_management.enabled())
        };

        // No `[Modules]` section: both modules throw in `Initialise`.
        assert_eq!(
            selected(""),
            (UserManagementModule::NoSection, false),
            "97 dereferences Configs[\"Modules\"] with no null test"
        );
        // A section carrying other keys and not this one, which is the shipped
        // standalone region's `[Modules]` block (`Standalone.ini` 7-33).
        assert_eq!(
            selected(
                "Setup_SceneCommandsModule = SceneCommandsModule\n\
                      Setup_TreePopulatorModule = TreePopulatorModule"
            ),
            (UserManagementModule::Basic, true),
            "97's own-Name default enables the base module when the key is absent"
        );
        // The key naming a module, and the same value as both shipped
        // hypergrid configurations spell it.
        for (value, want) in [
            (
                "BasicUserManagementModule",
                (UserManagementModule::Basic, true),
            ),
            (
                "HGUserManagementModule",
                (UserManagementModule::Hypergrid, true),
            ),
            (
                "\"HGUserManagementModule\"",
                (UserManagementModule::Hypergrid, true),
            ),
        ] {
            assert_eq!(
                selected(&format!("UserManagementModule = {value}")),
                want,
                "{value}"
            );
        }
        // A value naming neither module. The compare is `==` on strings and not a
        // `Contains` or a case-folded one, so the fully qualified name — the
        // mistake an operator's old ini makes, and the shape
        // `RegionModulesControllerPlugin.cs` 271-279 has to strip a port and a
        // namespace from — selects nothing here, as it does there.
        for value in [
            "Disabled",
            "disabled",
            "HGUSERMANAGEMENTMODULE",
            "BasicUserManagement",
            "OpenSim.Region.CoreModules.Framework.UserManagement.UserManagementModule",
        ] {
            assert_eq!(
                selected(&format!("UserManagementModule = {value}")),
                (UserManagementModule::Disabled, false),
                "{value} names neither module's Name"
            );
        }
        // The key present and empty. Nini answers `""` and not the default, so
        // `"" == Name` is false at 98 and at 49 and both modules stay off; a
        // reading that treated an empty value as an absent key would enable the
        // base module here and put a (28) on the wire the pin leaves silent.
        assert_eq!(
            selected("UserManagementModule ="),
            (UserManagementModule::Disabled, false),
            "an empty value is present, and 97's default answers only for an absent key"
        );
    }

    /// `CheckModuleEnabled`'s split at 271-277 walked directly, where a config
    /// pass cannot reach it: C#'s `Split('/', 2)` leaves its second part holding
    /// every later slash, so a value with two slashes compares the whole tail and
    /// not its last part, and 278 accepts an empty class with or without a port.
    /// `late_class` is the row that witnesses the first slash and not the last:
    /// 271 refuses it although the module's own type name is its final part, and
    /// a reading that split at the last slash would load it.
    #[test]
    fn the_module_selector_takes_the_class_after_the_first_slash() {
        let class = PRESENCE_MODULE_CLASS;
        let ported = format!("8002/{class}");
        let empty_port = format!("/{class}");
        let tail = format!("{class}/extra");
        let two_slashes = format!("8002/{class}/extra");
        let late_class = format!("8002/extra/{class}");
        for (value, loaded) in [
            (None, true),
            (Some(""), true),
            (Some("disabled"), false),
            (Some("disabled/8002"), false),
            (Some(class), true),
            (Some(&ported), true),
            (Some(&empty_port), true),
            (Some("/"), true),
            (Some("8002/"), true),
            (Some("a/b"), false),
            (Some(&tail), false),
            (Some(&two_slashes), false),
            (Some(&late_class), false),
            (Some("8002/other"), false),
        ] {
            assert_eq!(
                setup_module_enabled(value, class),
                loaded,
                "{value:?} is answered as CheckModuleEnabled answers it"
            );
        }
    }

    #[test]
    fn permission_flags_follow_startup_then_permissions_and_force_grid_gods() {
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(!config.allow_grid_gods);
        assert!(!config.region_owner_is_god);
        assert!(config.user_account_server_uri.is_empty());
        assert!(config.estate_store.is_none());

        let mut server = server();
        server.set("Startup", "allow_grid_gods", "false");
        server.set("Permissions", "allow_grid_gods", "true");
        server.set("Startup", "region_owner_is_god", "true");
        server.set(
            "DatabaseService",
            "ConnectionString",
            "Data Source=region.db;Version=3",
        );
        server.set(
            "EstateDataStore",
            "ConnectionString",
            "Data Source=estate.db;Version=3",
        );
        server.set(
            "UserAccountService",
            "UserAccountServerURI",
            "http://127.0.0.1:8003",
        );
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(config.allow_grid_gods);
        assert!(config.region_owner_is_god);
        assert_eq!(config.user_account_server_uri, "http://127.0.0.1:8003");
        assert_eq!(
            config.estate_store.as_deref(),
            Some("Data Source=estate.db;Version=3")
        );

        server.set("Permissions", "force_grid_gods_only", "true");
        server.set("Permissions", "region_manager_is_god", "true");
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(config.allow_grid_gods);
        assert!(!config.region_owner_is_god);
        assert!(!config.region_manager_is_god);

        server.set("Permissions", "allow_grid_gods", "maybe");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
    }

    /// `automatic_gods` and `implicit_gods` read like the other god keys. The
    /// GodController reads them itself, with or without the permissions
    /// module (`GodController.cs` 74–112), so a region without the module
    /// reads them the same way and the folded flags follow
    /// `force_grid_gods_only` exactly as with the module.
    #[test]
    fn automatic_and_implicit_gods_follow_the_god_keys() {
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(!config.automatic_gods);
        assert!(!config.implicit_gods);

        // No module: the keys still read, and the fold still applies.
        let mut no_module = server();
        no_module.set("Startup", "permissionmodules", "PrimLimitsModule");
        no_module.set("Startup", "automatic_gods", "true");
        no_module.set("Startup", "region_manager_is_god", "true");
        no_module.set("Permissions", "force_grid_gods_only", "true");
        no_module.set("Permissions", "region_owner_is_god", "true");
        let config = RegionConfig::from_configs(&no_module, &regions()).unwrap();
        assert_eq!(config.staff_permissions, StaffPermissions::NoModule);
        assert!(config.automatic_gods);
        assert!(!config.implicit_gods);
        // `force_grid_gods_only` forces the grid flag on and both estate
        // flags off, as with the module (`GodController.cs` 84–98).
        assert!(config.allow_grid_gods);
        assert!(!config.region_owner_is_god);
        assert!(!config.region_manager_is_god);

        let mut server = server();
        server.set("Startup", "automatic_gods", "true");
        server.set("Permissions", "implicit_gods", "true");
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(config.automatic_gods);
        assert!(config.implicit_gods);

        server.set("Permissions", "automatic_gods", "false");
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert!(!config.automatic_gods);
        assert!(config.implicit_gods);

        server.set("Permissions", "automatic_gods", "maybe");
        assert!(RegionConfig::from_configs(&server, &regions()).is_err());
    }

    /// `allowed_script_editors` moves `m_allowedScriptEditors` off its
    /// `UserSet.All` initializer (`PermissionsModule.cs` 102, 177-178) through
    /// `ParseUserSetConfigSetting` (583-608), and the region's one answer is
    /// whether the value is `Administrators`. The parse is case-insensitive
    /// (598), `gods` is an alias compared after `ToLower` (590-593), and the
    /// key is read over `{"Startup", "Permissions"}` (155, 587-588) where a
    /// later section overwrites an earlier one (`Util.cs` 2140-2143).
    ///
    /// A value the enum does not hold keeps the default and logs (596-604), so
    /// unlike [`permission_flag`]'s answer this key never refuses startup: the
    /// region admits every owner and says so in the log.
    #[test]
    fn the_script_editors_key_reads_the_pins_alias_and_its_two_sections() {
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(
            !config.script_editors_admins_only,
            "the pin's initializer is UserSet.All (102)"
        );

        // The `gods` alias, case-insensitively, in either section; the names 598
        // matches after trimming both sides; the numeric form of the value,
        // which is the form the review names and the one the comparison this
        // replaced let through; and the comma-separated name list the fourth
        // review names, whose every part is a name and whose combination reaches
        // 1 — in either order, in either case, and padded, because 598 trims
        // each part on both sides.
        for value in [
            "gods",
            "GODS",
            "Gods",
            "administrators",
            "Administrators",
            " administrators ",
            " ADMINISTRATORS ",
            "1",
            " 1 ",
            "01",
            "+1",
            "0000001",
            "\u{A0}1",
            "All, Administrators",
            "Administrators, All",
            "all, administrators",
            " All , Administrators ",
            "Administrators, Administrators",
        ] {
            let mut permissions = server();
            permissions.set("Permissions", "allowed_script_editors", value);
            assert!(
                RegionConfig::from_configs(&permissions, &regions())
                    .unwrap()
                    .script_editors_admins_only,
                "{value:?} is UserSet.Administrators to the parse at 598"
            );

            let mut startup = server();
            startup.set("Startup", "allowed_script_editors", value);
            assert!(
                RegionConfig::from_configs(&startup, &regions())
                    .unwrap()
                    .script_editors_admins_only,
                "[Startup] carries the key too (587-588)"
            );
        }

        // `All` is the enum's other value (70-74) and the one the module starts
        // from. The rest reach no value at all: a parse that throws keeps the
        // default (596-604), ` gods ` and ` gods<TAB> ` are not the alias
        // because 590-593 compares the text as read, `1<NBSP>` fails the
        // numeric arm's ASCII-only trailing whitespace and is not a name either,
        // and the four comma-separated forms below throw because the list arm
        // matches every part as a **name**: `All, All` combines to 0, `All,
        // Maybe` names something the two-value enum does not hold, `1, 1` puts a
        // number where a name belongs, and `All,` leaves an empty part.
        for value in [
            "all",
            "All",
            "ALL",
            "everyone",
            "maybe",
            " gods ",
            "\tgods\t",
            "",
            "0",
            "2",
            "-1",
            "1.0",
            "1e0",
            "0x1",
            "1_0",
            "2147483648",
            "1\u{A0}",
            "All, All",
            "All, Maybe",
            "1, 1",
            "All,",
        ] {
            let mut server = server();
            server.set("Permissions", "allowed_script_editors", value);
            assert!(
                !RegionConfig::from_configs(&server, &regions())
                    .unwrap()
                    .script_editors_admins_only,
                "{value:?} is not UserSet.Administrators"
            );
        }

        // The later section overwrites, in both directions.
        let mut both = server();
        both.set("Startup", "allowed_script_editors", "gods");
        both.set("Permissions", "allowed_script_editors", "all");
        assert!(
            !RegionConfig::from_configs(&both, &regions())
                .unwrap()
                .script_editors_admins_only
        );
        both.set("Permissions", "allowed_script_editors", "gods");
        both.set("Startup", "allowed_script_editors", "all");
        assert!(
            RegionConfig::from_configs(&both, &regions())
                .unwrap()
                .script_editors_admins_only
        );

        // An unreadable value keeps the default and startup goes on (596-604),
        // which is where this key parts company with `permission_flag`: the
        // sibling boolean `automatic_gods` refuses the same word.
        let mut refused = server();
        refused.set("Permissions", "allowed_script_editors", "maybe");
        refused.set("Permissions", "automatic_gods", "maybe");
        assert!(
            RegionConfig::from_configs(&refused, &regions()).is_err(),
            "the sibling boolean key still refuses, so the answer below is not vacuous"
        );
        refused.set("Permissions", "automatic_gods", "false");
        assert!(
            !RegionConfig::from_configs(&refused, &regions())
                .unwrap()
                .script_editors_admins_only
        );
    }

    /// `allowed_script_creators` read the way its sibling is read: the two
    /// sections (175-176 over 587-588), the `gods` alias (590-593), the numeric
    /// form of the value and the comma-separated name list, and the default an
    /// absent or unreadable key leaves (96, 596-604).
    ///
    /// The grammar is the sibling's and is measured once, in
    /// `the_script_editors_key_reads_the_pins_alias_and_its_two_sections`. What
    /// is new here is the **key**, and the one way this test could pass without
    /// reading anything is a config that ignores it; the `automatic_gods` block
    /// near the end is the answer to that, as it is in the sibling's.
    #[test]
    fn the_script_creators_key_reads_the_pins_alias_and_its_two_sections() {
        let config = RegionConfig::from_configs(&server(), &regions()).unwrap();
        assert!(
            !config.script_creators_admins_only,
            "the pin's initializer is UserSet.All (96)"
        );

        for value in [
            "gods",
            "GODS",
            "administrators",
            "Administrators",
            " administrators ",
            "1",
            "01",
            "+1",
            "All, Administrators",
            "all, administrators",
        ] {
            let mut permissions = server();
            permissions.set("Permissions", "allowed_script_creators", value);
            assert!(
                RegionConfig::from_configs(&permissions, &regions())
                    .unwrap()
                    .script_creators_admins_only,
                "{value:?} is UserSet.Administrators to the parse at 598"
            );

            let mut startup = server();
            startup.set("Startup", "allowed_script_creators", value);
            assert!(
                RegionConfig::from_configs(&startup, &regions())
                    .unwrap()
                    .script_creators_admins_only,
                "[Startup] carries the key too (587-588)"
            );
        }

        for value in [
            "all",
            "All",
            "everyone",
            "maybe",
            " gods ",
            "",
            "0",
            "2",
            "-1",
            "1.0",
            "0x1",
            "All, All",
            "All, Maybe",
            "1, 1",
            "All,",
        ] {
            let mut server = server();
            server.set("Permissions", "allowed_script_creators", value);
            assert!(
                !RegionConfig::from_configs(&server, &regions())
                    .unwrap()
                    .script_creators_admins_only,
                "{value:?} is not UserSet.Administrators"
            );
        }

        // The later section overwrites, in both directions.
        let mut both = server();
        both.set("Startup", "allowed_script_creators", "gods");
        both.set("Permissions", "allowed_script_creators", "all");
        assert!(
            !RegionConfig::from_configs(&both, &regions())
                .unwrap()
                .script_creators_admins_only
        );
        both.set("Permissions", "allowed_script_creators", "gods");
        both.set("Startup", "allowed_script_creators", "all");
        assert!(
            RegionConfig::from_configs(&both, &regions())
                .unwrap()
                .script_creators_admins_only
        );

        // An unreadable value keeps the default and startup goes on (596-604),
        // and the sibling boolean key refuses the same word, so the `false`
        // above is a parse and not a region that never read the section.
        let mut refused = server();
        refused.set("Permissions", "allowed_script_creators", "maybe");
        refused.set("Permissions", "automatic_gods", "maybe");
        assert!(
            RegionConfig::from_configs(&refused, &regions()).is_err(),
            "the sibling boolean key still refuses, so the answer below is not vacuous"
        );
        refused.set("Permissions", "automatic_gods", "false");
        assert!(
            !RegionConfig::from_configs(&refused, &regions())
                .unwrap()
                .script_creators_admins_only
        );

        // One function, two keys: an admins-only text on the creators key leaves
        // the editors key at its default. That split is what makes the scene's
        // refusal at 2465 a question about this key and not about 1426's.
        let mut split = server();
        split.set("Permissions", "allowed_script_creators", "gods");
        let split = RegionConfig::from_configs(&split, &regions()).unwrap();
        assert!(split.script_creators_admins_only);
        assert!(
            !split.script_editors_admins_only,
            "2465 reads the creators key and 1426 the editors key"
        );
    }

    /// The recorded parse read back through this file's conversion: every text
    /// of `fixtures/permissions/script-editors.json` the pin's own
    /// `CanEditScript` (1421-1433) was asked about.
    ///
    /// The tables above are this file's reading of 583-608; the recording is the
    /// pin's answer, taken from the module this project compiles in over a real
    /// scene and a real config source. Comparing the two is what turns the
    /// conversion from a transcription into a port, and it is the only check here
    /// that reddens on a text neither table names — a `1` behind a non-breaking
    /// space, say, or a padded `Administrators`, which the comparison this
    /// replaced refused and which 598's name arm admits.
    ///
    /// Three things keep the table from passing vacuously: the key absent must
    /// admit the owner, the recording must refuse both the numeric form the
    /// review names and the alias, and the estate-owner rows must record the
    /// split this conversion is read against -- an ordinary owner the key
    /// refuses beside an estate owner 1426's second clause spares.
    ///
    /// Two of those three rows are the ones that put an admins-only text to
    /// `CanEditScript` and answer false for the ordinary owner, which is the
    /// review's point: `administrators-estate-owner-admin` and
    /// `numeric-one-estate-owner-admin`, the second of them carrying `1` itself.
    /// The third, `all-estate-owner-admin`, carries `All`, which leaves 1426-1427
    /// open for everybody, so its owner stays admitted and that row witnesses the
    /// spare clause alone. The loop below asserts that split by name, so the
    /// sentence is witnessed and not only read.
    #[test]
    fn script_editors_setting_matches_the_recorded_parse() {
        #[derive(serde::Deserialize)]
        struct Recording {
            revision: String,
            cases: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        struct Case {
            input: Input,
            settings: Settings,
            expected: Expected,
        }
        #[derive(serde::Deserialize)]
        struct Input {
            name: String,
        }
        #[derive(serde::Deserialize)]
        struct Settings {
            allowed_script_editors: Option<String>,
            region_owner_is_god: bool,
        }
        #[derive(serde::Deserialize)]
        struct Expected {
            /// What the pin's `CanEditScript` answered for the object's ordinary
            /// owner, who is never the estate owner and so is never the asker
            /// 1426 spares.
            owner: bool,
            /// The same for a user the object names nowhere, whom the masks at
            /// 2137-2139 refuse whatever the key says.
            stranger: bool,
            /// 1426's second clause asked of a second UUID the three estate-owner
            /// rows make the estate owner, and recorded only there. The owner is
            /// asked the same question and answered the same call, so a recording
            /// that put both fields to one asker would say nothing about this
            /// clause: both would carry the administrator's answer.
            administrator: Option<bool>,
        }

        let recording: Recording = serde_json::from_str(include_str!(
            "../../../fixtures/permissions/script-editors.json"
        ))
        .expect("the permissions recording is committed");
        assert_eq!(
            recording.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording stands at the pin REFERENCES.md names"
        );
        assert!(
            recording.cases.len() >= 2,
            "a table of one case witnesses nothing"
        );

        let mut refused = Vec::new();
        let mut estate_rows = Vec::new();
        let mut estate_refused = Vec::new();
        for case in &recording.cases {
            let mut server = server();
            if let Some(value) = &case.settings.allowed_script_editors {
                server.set("Permissions", "allowed_script_editors", value);
            }
            let parsed = RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .script_editors_admins_only;
            assert!(
                !case.expected.stranger,
                "{}: the stranger is admitted, so no refusal in this table witnesses the key",
                case.input.name
            );
            if case.settings.region_owner_is_god {
                // 1426's second clause, and the reason the asker is a second
                // UUID rather than the owner asked twice: the estate owner is an
                // administrator at 622-623, so the clause spares them on a row
                // whose key may or may not refuse the ordinary owner.
                estate_rows.push(case.input.name.as_str());
                assert_eq!(
                    case.expected.administrator,
                    Some(true),
                    "{}: 1426's second clause admits the estate owner whatever the \
                     key reads as for the ordinary owner, whose answer this row \
                     records separately",
                    case.input.name
                );
                if !case.expected.owner {
                    estate_refused.push(case.input.name.as_str());
                }
            }
            assert_eq!(
                parsed,
                !case.expected.owner,
                "{:?} ({}): the pin answered {} for the owner and this reads the key as {}",
                case.settings.allowed_script_editors,
                case.input.name,
                if case.expected.owner {
                    "admitted"
                } else {
                    "refused"
                },
                if parsed { "Administrators" } else { "All" }
            );
            if parsed {
                refused.push(case.input.name.as_str());
            }
        }
        assert!(
            refused.contains(&"numeric-one")
                && refused.contains(&"gods")
                && refused.contains(&"comma-all-administrators"),
            "the recording refuses neither the numeric form the review names, the \
             alias, nor the comma-separated list the fourth review names, so it \
             witnesses nothing of any of them: refused {refused:?}"
        );
        // The split the comment above reads, by name rather than by count: the
        // two admins-only texts refuse the ordinary owner, the estate owner is
        // spared on all three, and the third row's `All` refuses nobody. A
        // recording that refused the owner on `all-estate-owner-admin` too would
        // pass the loop's own comparison and leave the `All` arm unwitnessed.
        assert!(
            estate_rows.len() == 3
                && estate_refused.len() == 2
                && estate_refused.contains(&"administrators-estate-owner-admin")
                && estate_refused.contains(&"numeric-one-estate-owner-admin"),
            "the estate-owner rows do not record the split this conversion is read \
             against: exactly the two admins-only texts refuse the ordinary owner \
             while 1426's second clause spares the estate owner, and `All` refuses \
             nobody: rows {estate_rows:?}, refused {estate_refused:?}"
        );
    }

    /// The recorded creators key read back through this file's conversion: every
    /// row of `fixtures/permissions/script-creators.json`, each of which puts one
    /// text of `[Permissions] allowed_script_creators` to the pin's own
    /// `CanCreateObjectInventory` (`PermissionsModule.cs` 2445–2470 at Pin10) over
    /// an owner of a modifiable, unlocked prim. `tools/permissions-oracle`
    /// compiles the pinned module in and reaches the door through the facade at
    /// `Scene.Permissions.cs` 1086–1098, so the answers are the module's.
    ///
    /// The comparison is against `lsl_owner`, and it is an equivalence and not a
    /// restatement: that prim is its owner's, unlocked and carrying Modify, so
    /// 2459–2461 admits on every row — through the owner's word for an ordinary
    /// owner and through the administrator arm at 943–950 for the four estate
    /// rows — which leaves 2463–2467 as the only arm that can refuse. The object
    /// door's answer therefore inverts with the key on all fifteen enforcing rows,
    /// and a conversion that read the wrong section, missed the `gods` alias at
    /// 592–593, or narrowed the parse to the two words Q846's first row matched
    /// is red on at least one.
    ///
    /// The sixteenth row is the bypass. `serverside_object_permissions` false makes
    /// `m_bypassPermissions` true (158) and 2448 returns before 2450 and before
    /// 2463, so the recording says nothing about the key there; what it does say is
    /// that all six questions answer alike, and that this file's reading of the
    /// row's text is the reading of the same text on the enforcing row that carries
    /// it — the two keys are independent in the region as they are in the pin.
    ///
    /// The last assertion is the one Q897's FIX turns on, and it measures the
    /// disagreement the bug file records rather than restating it:
    /// `CanCreateUserInventory` (2478–2488) adds `&& !IsAdministrator(userID)` at
    /// 2484 where 2465 has no such term, so the three admins-only estate rows
    /// record an object door that refuses beside a user door that admits, while
    /// the eleven rows whose asker is nobody 619–633 makes nothing answer alike at
    /// both doors. `all-estate-owner-admin` is the fourth estate row and carries
    /// `All`, which leaves both doors open for everybody.
    #[test]
    fn the_script_creators_key_matches_the_recorded_module() {
        #[derive(serde::Deserialize)]
        struct Recording {
            revision: String,
            cases: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        struct Case {
            input: Input,
            settings: Settings,
            expected: Expected,
        }
        #[derive(serde::Deserialize)]
        struct Input {
            name: String,
        }
        #[derive(serde::Deserialize)]
        struct Settings {
            /// A null writes no key at all, which is the `defaultValue.ToString()`
            /// path at 587–588 and the module's own initializer at 96.
            allowed_script_creators: Option<String>,
            serverside_object_permissions: bool,
            region_owner_is_god: bool,
        }
        #[derive(serde::Deserialize)]
        struct Expected {
            /// 2680's question, asked of the prim's owner.
            lsl_owner: bool,
            lsl_stranger: bool,
            lsl_unknown_object: bool,
            lsl_no_modify_owner: bool,
            notecard_owner: bool,
            /// The sibling door at 2478–2488, asked of the same owner.
            user_inventory_owner: bool,
        }

        let recording: Recording = serde_json::from_str(include_str!(
            "../../../fixtures/permissions/script-creators.json"
        ))
        .expect("the permissions recording is committed");
        assert_eq!(
            recording.revision, "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording stands at the pin REFERENCES.md names"
        );
        assert!(
            recording.cases.len() >= 2,
            "a table of one case witnesses nothing"
        );

        let read = |case: &Case| {
            let mut server = server();
            if let Some(value) = &case.settings.allowed_script_creators {
                server.set("Permissions", "allowed_script_creators", value);
            }
            RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .script_creators_admins_only
        };

        let mut refused = Vec::new();
        let mut admitted = Vec::new();
        let mut disagree = Vec::new();
        let mut bypassed = Vec::new();
        for case in &recording.cases {
            let name = case.input.name.as_str();
            let parsed = read(case);
            if !case.settings.serverside_object_permissions {
                // 2448's arm answers every question with the bypass value, so the
                // row witnesses the order and not the key.
                assert!(
                    case.expected.lsl_owner
                        && case.expected.lsl_stranger
                        && case.expected.lsl_unknown_object
                        && case.expected.lsl_no_modify_owner
                        && case.expected.notecard_owner
                        && case.expected.user_inventory_owner,
                    "{name}: 2448 returns the bypass value before 2450 and before \
                     2463, so no question below it may differ"
                );
                let twin = recording
                    .cases
                    .iter()
                    .find(|other| {
                        other.settings.serverside_object_permissions
                            && other.settings.allowed_script_creators
                                == case.settings.allowed_script_creators
                    })
                    .unwrap_or_else(|| panic!("no enforcing row carries the bypass row's text"));
                assert_eq!(
                    parsed,
                    read(twin),
                    "{}: `serverside_object_permissions` sets the region's mode and \
                     not this key, so the text reads the same on the enforcing row \
                     ({}) that carries it",
                    name,
                    twin.input.name
                );
                bypassed.push(name);
                continue;
            }
            assert_eq!(
                parsed,
                !case.expected.lsl_owner,
                "{:?} ({}): the pin's object door answered {} for the owner of a \
                 modifiable prim and this reads the key as {}",
                case.settings.allowed_script_creators,
                name,
                if case.expected.lsl_owner {
                    "admitted"
                } else {
                    "refused"
                },
                if parsed { "Administrators" } else { "All" }
            );
            if case.settings.region_owner_is_god {
                // 622–623 makes the estate owner an administrator. 2484 exempts an
                // administrator at the user's door and 2465 exempts nobody at the
                // object's, so the user's door admits on every estate row and the
                // two part company on exactly the admins-only ones.
                assert!(
                    case.expected.user_inventory_owner,
                    "{name}: 2484's `!IsAdministrator` spares the estate owner at the \
                     user's door whatever the key reads as"
                );
                if !case.expected.lsl_owner {
                    disagree.push(name);
                }
            } else {
                assert_eq!(
                    case.expected.user_inventory_owner, case.expected.lsl_owner,
                    "{name}: the asker is nobody 619–633 makes an administrator, so \
                     2484's exemption does not reach them and the two doors open on \
                     the same key over the same item type and answer alike"
                );
            }
            if parsed {
                refused.push(name);
            } else {
                admitted.push(name);
            }
        }
        assert!(
            refused.contains(&"gods")
                && refused.contains(&"administrators")
                && refused.contains(&"numeric-one")
                && refused.contains(&"comma-all-administrators"),
            "the recording refuses neither the alias, the name, the numeric form the \
             review names nor the comma-separated list, so it witnesses nothing of \
             any of them: refused {refused:?}"
        );
        assert!(
            admitted.contains(&"all") && admitted.contains(&"key-absent"),
            "the pin's initializer (96) and `UserSet.All` both have to admit, or a \
             gate that refused every text would pass the comparison above: admitted \
             {admitted:?}"
        );
        assert!(
            refused.len() + admitted.len() + bypassed.len() == recording.cases.len(),
            "every row has to land in one of the three groups: refused {refused:?}, \
             admitted {admitted:?}, bypassed {bypassed:?}"
        );
        for name in [
            "gods-estate-owner-admin",
            "administrators-estate-owner-admin",
            "numeric-one-estate-owner-admin",
        ] {
            assert!(
                refused.contains(&name),
                "{name}: an admins-only text refuses the object's door at 2465 for an \
                 administrator exactly as it does an ordinary owner, which is the \
                 defect the bug file records"
            );
        }
        disagree.sort_unstable();
        assert!(
            disagree
                == [
                    "administrators-estate-owner-admin",
                    "gods-estate-owner-admin",
                    "numeric-one-estate-owner-admin",
                ],
            "the two doors part company on exactly the three admins-only estate rows \
             and nowhere else: {disagree:?}"
        );
        assert!(
            admitted.contains(&"all-estate-owner-admin"),
            "`all-estate-owner-admin` carries `All`, which leaves 2465 and 2484 alike \
             open for everybody, so the row witnesses the spare clause alone"
        );
        assert!(
            bypassed == ["bypass-gods"],
            "one row sets `serverside_object_permissions` false, so the bypass arm at \
             2448 is witnessed once and not assumed: {bypassed:?}"
        );
    }

    #[test]
    fn object_store_follows_the_simulation_section() {
        let mut server = server();
        assert!(
            RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .object_store
                .is_none()
        );
        server.set(
            "DatabaseService",
            "ConnectionString",
            "URI=file:OpenSim.db;UseUTF16Encoding=True",
        );
        server.set(
            "DatabaseService",
            "StorageProvider",
            "OpenSim.Data.SQLite.dll",
        );
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            config
                .object_store
                .as_ref()
                .map(|store| store.connection.as_str()),
            Some("URI=file:OpenSim.db;UseUTF16Encoding=True")
        );
        assert_eq!(
            config.object_store.as_ref().map(|store| store.kind),
            Some(ferroan_scene::ObjectStoreKind::Sqlite)
        );
        server.set(
            "SimulationDataStore",
            "ConnectionString",
            "Data Source=prims.db;Version=3",
        );
        let config = RegionConfig::from_configs(&server, &regions()).unwrap();
        assert_eq!(
            config
                .object_store
                .as_ref()
                .map(|store| store.connection.as_str()),
            Some("Data Source=prims.db;Version=3")
        );
        server.set(
            "SimulationDataStore",
            "StorageProvider",
            "OpenSim.Data.Null.dll",
        );
        assert!(
            RegionConfig::from_configs(&server, &regions())
                .unwrap()
                .object_store
                .is_none()
        );
        server.set(
            "SimulationDataStore",
            "StorageProvider",
            "OpenSim.Data.MySQL.dll",
        );
        server.set(
            "SimulationDataStore",
            "ConnectionString",
            "Server=127.0.0.1;Database=ferroan;User ID=ferroan;Password=ferroan;SslMode=None",
        );
        let mysql = RegionConfig::from_configs(&server, &regions())
            .unwrap()
            .object_store
            .unwrap();
        assert_eq!(
            mysql.connection,
            "Server=127.0.0.1;Database=ferroan;User ID=ferroan;Password=ferroan;SslMode=None"
        );
        assert_eq!(mysql.kind, ferroan_scene::ObjectStoreKind::Mysql);
        server.set(
            "SimulationDataStore",
            "ConnectionString",
            "Data Source=127.0.0.1;Database=ferroan;User ID=ferroan;Password=ferroan",
        );
        let shipped = RegionConfig::from_configs(&server, &regions())
            .unwrap()
            .object_store
            .unwrap();
        assert_eq!(shipped.kind, ferroan_scene::ObjectStoreKind::Mysql);
        assert!(shipped.connection.contains("Data Source="));
        server.set(
            "SimulationDataStore",
            "StorageProvider",
            "OpenSim.Data.PGSQL.dll",
        );
        server.set(
            "SimulationDataStore",
            "ConnectionString",
            "Host=127.0.0.1;Port=15433;Database=ferroan;Username=ferroan;Password=ferroan;SSL Mode=Disable",
        );
        let postgres = RegionConfig::from_configs(&server, &regions())
            .unwrap()
            .object_store
            .unwrap();
        assert_eq!(
            postgres.connection,
            "Host=127.0.0.1;Port=15433;Database=ferroan;Username=ferroan;Password=ferroan;SSL Mode=Disable"
        );
        assert_eq!(postgres.kind, ferroan_scene::ObjectStoreKind::Postgres);
    }

    #[test]
    fn handshake_uses_region_identity_type_and_configured_estate_owner() {
        let mut server = server();
        server.set(
            "Estates",
            "DefaultEstateOwnerUUID",
            "00000000-0000-0000-0000-000000000003",
        );
        let mut regions = regions();
        regions.set("Ferroan Test", "RegionType", "Configured Region Type");
        let config = RegionConfig::from_configs(&server, &regions).unwrap();
        let packet = config.handshake.build(true, false);
        assert_eq!(packet.region_info.sim_name, b"Ferroan Test\0");
        assert_eq!(
            packet.region_info3.product_name,
            b"Configured Region Type\0"
        );
        assert_eq!(packet.region_info2.region_id, config.id);
        assert_eq!(packet.region_info.sim_owner, config.estate_owner);
        assert!(!packet.region_info.cache_id.is_nil());
        assert_eq!(
            packet.region_info.cache_id,
            config.clone().handshake.cache_id
        );
    }

    #[test]
    fn invalid_region_inputs_return_errors_before_any_network_binding() {
        for (key, setting) in [
            ("RegionUUID", "not-a-uuid"),
            ("Location", "8388608,0"),
            ("Location", "-1,1000"),
            ("Location", "1000,1000,1000"),
            ("InternalPort", "65536"),
            ("InternalPort", "0"),
            ("InternalAddress", "host.example.invalid"),
            ("ExternalHostName", "host.example.invalid/path"),
            ("SizeX", "512"),
            // A value that does not parse stops startup, as every other
            // configuration UUID does. This key is in the region section, so a
            // *parsed* non-zero value is refused there too; the two refusals are
            // different lines and
            // `the_region_section_is_read_and_a_named_static_tile_is_refused`
            // covers the second one.
            ("MaptileStaticUUID", "not-a-uuid"),
        ] {
            let mut regions = regions();
            regions
                .merge(&Config::parse(&format!("[Ferroan Test]\n{key}={setting}\n")).unwrap())
                .expect("merge");
            assert!(
                RegionConfig::from_configs(&server(), &regions).is_err(),
                "{key}"
            );
        }
        let mut multiple = regions();
        multiple
            .merge(
                &Config::parse(
                    "[Second Region]\nRegionUUID=00000000-0000-0000-0000-000000000002\n",
                )
                .unwrap(),
            )
            .expect("merge");
        assert!(matches!(
            RegionConfig::from_configs(&server(), &multiple),
            Err(RegionConfigError::RegionCount)
        ));
    }

    #[test]
    fn service_uri_credentials_are_refused_without_echoing_them() {
        let mut config = server();
        config
            .merge(
                &Config::parse(
                    "[GridService]\nGridServerURI=http://test:private-test-value@localhost:8003\n",
                )
                .unwrap(),
            )
            .expect("merge");
        let error = RegionConfig::from_configs(&config, &regions())
            .err()
            .unwrap();
        assert!(!error.to_string().contains("private-test-value"));
    }

    #[test]
    fn region_server_includes_and_substitution_use_ferroan_config() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.scratch")
            .join(format!("region-config-{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join("Regions")).unwrap();
        fs::write(dir.join("RegionServer.ini"), "[Const]\nServicePort=8003\n[GridService]\nGridServerURI=http://127.0.0.1:${Const|ServicePort}\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:${Const|ServicePort}\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:${Const|ServicePort}\n[Startup]\nInclude-Network=network.ini\n").unwrap();
        fs::write(
            dir.join("network.ini"),
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        fs::write(dir.join("Regions/custom-name.ini"), "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n").unwrap();
        let load = RegionLoad {
            config_dir: dir.clone(),
            argv: Config::parse(
                "[Startup]\ninimaster=none\ninifile=RegionServer.ini\ninidirectory=missing\n",
            )
            .unwrap(),
            environment: BTreeMap::new(),
        };
        let config = RegionConfig::load(&load).unwrap();
        assert_eq!(config.grid_server_uri, "http://127.0.0.1:8003");
        assert_eq!(config.http_bind, "127.0.0.2:9100".parse().unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    /// The `regions_dir` field [`RegionConfig::load`] resolves from
    /// `Startup.regionload_regionsdir`: the config directory's `Regions` by
    /// default, or a trimmed override — `OpenSim.cs` 720 reads the key at
    /// startup and `RemoteAdminPlugin.cs` 790 recomputes it per create call,
    /// both `.Trim()`-ed. The create row writes the region file into this
    /// directory (`create_region.rs` 423, 429), so the three faces below fail a
    /// load that ignored the override or dropped the trim: each names the one
    /// directory the file would land in.
    #[test]
    fn the_regions_dir_follows_the_startup_override_and_trims_it() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.scratch")
            .join(format!("region-config-dir-{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join("Regions")).unwrap();
        fs::create_dir_all(dir.join("CustomRegions")).unwrap();
        fs::write(dir.join("RegionServer.ini"), "[Const]\nServicePort=8003\n[GridService]\nGridServerURI=http://127.0.0.1:${Const|ServicePort}\n[PresenceService]\nPresenceServerURI=http://127.0.0.1:${Const|ServicePort}\n[GridUserService]\nGridUserServerURI=http://127.0.0.1:${Const|ServicePort}\n[Startup]\nInclude-Network=network.ini\n").unwrap();
        fs::write(
            dir.join("network.ini"),
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n[Map]\nGenerateMaptiles=false\n",
        )
        .unwrap();
        // One region per directory, the content the include test above uses; each
        // face loads exactly one of the two directories.
        let region_ini = "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\nLocation=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\nExternalHostName=127.0.0.1\n";
        fs::write(dir.join("Regions/custom-name.ini"), region_ini).unwrap();
        fs::write(dir.join("CustomRegions/custom-name.ini"), region_ini).unwrap();

        let load_with = |extra: &str| RegionLoad {
            config_dir: dir.clone(),
            argv: Config::parse(&format!(
                "[Startup]\ninimaster=none\ninifile=RegionServer.ini\ninidirectory=missing\n{extra}"
            ))
            .unwrap(),
            environment: BTreeMap::new(),
        };

        // No override: the config directory's `Regions`, as `OpenSim.cs` 720's
        // default reads.
        let config = RegionConfig::load(&load_with("")).unwrap();
        assert_eq!(config.regions_dir, dir.join("Regions"));

        // The override names another directory, and it is the one the create row
        // would write into.
        let config =
            RegionConfig::load(&load_with("regionload_regionsdir=CustomRegions\n")).unwrap();
        assert_eq!(config.regions_dir, dir.join("CustomRegions"));

        // The override is trimmed, as `RemoteAdminPlugin.cs` 790 and `OpenSim.cs`
        // 720 both `.Trim()`. Nini's parser keeps the whitespace a quoted value
        // carries, so this is the face that fails a load that dropped the trim:
        // the directory name would carry the spaces.
        let config =
            RegionConfig::load(&load_with("regionload_regionsdir=\"  CustomRegions  \"\n"))
                .unwrap();
        assert_eq!(config.regions_dir, dir.join("CustomRegions"));

        fs::remove_dir_all(dir).unwrap();
    }

    const ZERO_TILE: &str = "00000000-0000-0000-0000-000000000000";
    const FIRST_TILE: &str = "00000000-0000-0000-0000-000000000001";
    const SECOND_TILE: &str = "00000000-0000-0000-0000-000000000002";

    fn regions_with_static_tile(tile: &str) -> Config {
        let mut regions = regions();
        regions.set("Ferroan Test", "MaptileStaticUUID", tile);
        regions
    }

    /// `Scene.cs` 1092 and 1105–1118: `GenerateMaptiles` that is not false stops
    /// startup, and the false branch's `MaptileStaticUUID` is refused while
    /// nothing serves the asset.
    ///
    /// The pin's precedence between the `[Map]`/`[Startup]` key and the region
    /// section's own is **not** observable here, and the test does not claim it
    /// is: both keys are read, either being non-nil is the refusal, and
    /// `RegionConfigError::Value` carries a `&'static str` reason that cannot
    /// name which UUID was resolved. Which of two non-nil values the pin would
    /// have installed is therefore indistinguishable, and `docs/found/Q672.md`
    /// records the precedence for P5.58 (Q674), the row that installs it.
    #[test]
    fn startup_overrides_map_section_for_generation_and_refuses_a_static_tile() {
        // The local `server` shadows the helper of that name, so the config with
        // no map key at all is taken first.
        let only_map = server();
        let mut server = server();
        server.set("Map", "GenerateMaptiles", "true");
        server.set("Startup", "GenerateMaptiles", "false");
        server.set("Map", "MaptileStaticUUID", FIRST_TILE);
        server.set("Startup", "MaptileStaticUUID", ZERO_TILE);
        // Startup's key is present, so it is the section read, and its zero names
        // no asset. The region section names none either, so the region starts:
        // this is the half a refusal widened to every region would fail. The
        // region that starts carries the pin's closed gate, which is the
        // condition `stage_register` reads before it raises the registration
        // upload: the refusal above admits `false` and nothing else, so no
        // configuration that reaches a running region posts a tile there.
        let started = RegionConfig::from_configs(&server, &regions())
            .expect("a region that names no static tile starts");
        assert!(!started.generate_maptiles);

        server.set("Map", "GenerateMaptiles", "false");
        server.set("Startup", "GenerateMaptiles", "true");
        assert!(matches!(
            RegionConfig::from_configs(&server, &regions()),
            Err(RegionConfigError::Value {
                key: "GenerateMaptiles",
                ..
            })
        ));

        // Startup's non-zero key is the one the pin would install, and the
        // refusal names the region's own section.
        server.set("Startup", "GenerateMaptiles", "false");
        server.set("Map", "MaptileStaticUUID", ZERO_TILE);
        server.set("Startup", "MaptileStaticUUID", FIRST_TILE);
        assert!(matches!(
            RegionConfig::from_configs(&server, &regions()),
            Err(RegionConfigError::Value {
                section,
                key: "MaptileStaticUUID",
                ..
            }) if section == "Ferroan Test"
        ));

        // With no Startup key at all the read falls to Map, and Map's non-zero
        // key is refused the same way. `server` above still carries one, and
        // Startup would win.
        let mut without_startup = only_map;
        without_startup.set("Map", "MaptileStaticUUID", SECOND_TILE);
        assert!(matches!(
            RegionConfig::from_configs(&without_startup, &regions()),
            Err(RegionConfigError::Value {
                key: "MaptileStaticUUID",
                ..
            })
        ));
    }

    /// `Scene.cs` 1113–1116: a `[Map]`/`[Startup]` key that is absent or zero
    /// falls back to `RegionInfo.MaptileStaticUUID`, the region's own section,
    /// and a region section that names none leaves the zero UUID. Ferroan starts
    /// on the two combinations that name no asset and refuses the two that name
    /// one, from either section.
    #[test]
    fn the_region_section_is_read_and_a_named_static_tile_is_refused() {
        // The local `server` in the other test shadows the helper of that name,
        // and a closure over one config cannot outlive a write to it, so each
        // config here is its own binding.
        let no_key = server();
        let mut with_zero = server();
        with_zero.set("Map", "MaptileStaticUUID", ZERO_TILE);
        let mut with_first = server();
        with_first.set("Map", "MaptileStaticUUID", FIRST_TILE);
        let refused = |config: &Config, regions: &Config| {
            matches!(
                RegionConfig::from_configs(config, regions),
                Err(RegionConfigError::Value {
                    key: "MaptileStaticUUID",
                    ..
                })
            )
        };
        let accepted = |config: &Config, regions: &Config| {
            RegionConfig::from_configs(config, regions)
                .expect("a region that names no static tile starts");
        };
        // A zero `[Map]` key and no region key name no asset.
        accepted(&with_zero, &regions());
        // …but the region section's own key is read, and a non-zero one is
        // refused even though `[Map]` is zero. Without that read this line and
        // the last would both be accepted and the test would not notice.
        assert!(refused(&with_zero, &regions_with_static_tile(SECOND_TILE)));
        // A non-zero `[Map]` key is refused over the region section's.
        assert!(refused(&with_first, &regions_with_static_tile(SECOND_TILE)));
        // With no key at all in either section the default holds, and the region
        // section alone still decides.
        accepted(&no_key, &regions_with_static_tile(ZERO_TILE));
        assert!(refused(&no_key, &regions_with_static_tile(FIRST_TILE)));
    }

    #[test]
    fn unsupported_auth_is_refused_for_network_and_each_used_service_without_secrets() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/pin3/login-robustness.json"))
                .unwrap();
        for section in [
            "Network",
            "GridService",
            "PresenceService",
            "GridUserService",
            "InventoryService",
            "AssetService",
        ] {
            for entry in fixture["auth_types"]["network"].as_array().unwrap() {
                let auth = entry["auth"].as_str().unwrap();
                let mut config = server();
                config.set(section, "AuthType", auth);
                config.set(section, "HttpAuthPassword", "private-test-value");
                let result = RegionConfig::from_configs(&config, &regions());
                if entry["adds_authorization"].as_bool() == Some(true) {
                    let error = result.err().unwrap();
                    assert!(
                        matches!(
                            error,
                            RegionConfigError::Value {
                                key: "AuthType",
                                ..
                            }
                        ),
                        "{section} {auth}"
                    );
                    assert!(!error.to_string().contains("private-test-value"));
                } else {
                    assert!(result.is_ok(), "{section} {auth}");
                }
            }
            let mut config = server();
            config.set(section, "AuthType", "NotAServiceAuthValue");
            let error = RegionConfig::from_configs(&config, &regions())
                .err()
                .unwrap();
            assert!(matches!(
                error,
                RegionConfigError::Value {
                    key: "AuthType",
                    ..
                }
            ));
        }
    }

    #[test]
    fn required_presence_and_grid_user_uris_are_validated_without_credentials() {
        for (section, key) in [
            ("PresenceService", "PresenceServerURI"),
            ("GridUserService", "GridUserServerURI"),
        ] {
            for setting in [
                "",
                "not-a-uri",
                "http://test:private-test-value@localhost:8003",
            ] {
                let mut config = server();
                config.set(section, key, setting);
                let error = RegionConfig::from_configs(&config, &regions())
                    .err()
                    .unwrap();
                assert!(
                    matches!(error, RegionConfigError::Value { key: actual, .. } if actual == key)
                );
                assert!(!error.to_string().contains("private-test-value"));
            }
        }
        let mut config = server();
        config.set(
            "GridUserService",
            "GridUserServerURI",
            "http://127.0.0.1:8003/",
        );
        assert!(RegionConfig::from_configs(&config, &regions()).is_ok());
        config.set(
            "GridUserService",
            "GridUserServerURI",
            "http://127.0.0.1:8003/prefix",
        );
        assert!(matches!(
            RegionConfig::from_configs(&config, &regions()),
            Err(RegionConfigError::Value {
                key: "GridUserServerURI",
                ..
            })
        ));
    }

    #[test]
    fn all_ini_files_count_regions_separately_and_xml_is_refused() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.scratch")
            .join(format!("region-files-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        assert!(matches!(
            load_regions(&dir),
            Err(RegionConfigError::RegionCount)
        ));
        fs::write(dir.join("empty.ini"), "; no region here\n").unwrap();
        fs::write(dir.join("custom.ini"), "[Same Name]\nLocation=1000,1000\n").unwrap();
        assert_eq!(
            load_regions(&dir).unwrap().get("Same Name", "Location"),
            Some("1000,1000")
        );
        fs::write(dir.join("second.ini"), "[Same Name]\nLocation=1001,1000\n").unwrap();
        assert!(matches!(
            load_regions(&dir),
            Err(RegionConfigError::RegionCount)
        ));
        fs::remove_file(dir.join("second.ini")).unwrap();
        fs::write(dir.join("old-region.xml"), "<Region/>\n").unwrap();
        assert!(matches!(
            load_regions(&dir),
            Err(RegionConfigError::XmlRegions)
        ));
        fs::remove_dir_all(dir).unwrap();
    }

    /// The `[LandManagement]` keys the god mark reads (Q706): both ids zero and
    /// the name `"Admin Parcel"` with no section at all, which is what the
    /// shipped region ships — `fixtures/config/region-shipped/resolved.txt`
    /// 286-288 carries neither key — then each key when present, a name key
    /// present and empty storing the empty name Nini's `GetString` stores (141),
    /// and a mangled id stopping startup rather than reaching the mark, where
    /// the pin's `new UUID(text)` (140, 142) would not.
    #[test]
    fn land_management_reads_the_three_god_parcel_keys() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());
        let land = read(&server).unwrap().land_management.clone();
        assert_eq!(land.god_parcel_owner, Uuid::nil());
        assert_eq!(land.god_parcel_group, Uuid::nil());
        assert_eq!(land.god_parcel_name, "Admin Parcel");

        server.set(
            "LandManagement",
            "DefaultAdministratorOwnerUUID",
            "00000000-0000-0000-0000-0000000000c0",
        );
        server.set(
            "LandManagement",
            "DefaultAdministratorGroupUUID",
            "00000000-0000-0000-0000-0000000000f0",
        );
        server.set(
            "LandManagement",
            "DefaultAdministratorParcelName",
            "Governor Land",
        );
        let land = read(&server).unwrap().land_management.clone();
        assert_eq!(land.god_parcel_owner, Uuid::from_u128(0xc0));
        assert_eq!(land.god_parcel_group, Uuid::from_u128(0xf0));
        assert_eq!(land.god_parcel_name, "Governor Land");

        // The keys live in `[LandManagement]` and nowhere else: a read that
        // also picked them up from an unrelated section would pass every case
        // above and fail here.
        server.set(
            "Startup",
            "DefaultAdministratorOwnerUUID",
            "00000000-0000-0000-0000-0000000000c1",
        );
        assert_eq!(
            read(&server).unwrap().land_management.god_parcel_owner,
            Uuid::from_u128(0xc0),
            "the section is the pin's own (135)"
        );

        server.set(
            "LandManagement",
            "DefaultAdministratorOwnerUUID",
            "not-a-uuid",
        );
        assert!(read(&server).is_err());
        server.set(
            "LandManagement",
            "DefaultAdministratorOwnerUUID",
            "00000000-0000-0000-0000-0000000000c0",
        );

        server.set("LandManagement", "DefaultAdministratorParcelName", "");
        assert!(
            read(&server)
                .unwrap()
                .land_management
                .god_parcel_name
                .is_empty(),
            "an empty key stores the empty name, not the default (141)"
        );
    }

    /// The three `[LandManagement]` ban keys (143-148) as the pin's
    /// `Initialise` resolves them (Q704): the defaults are the module's field
    /// initialisers, the 147-148 fold forces the show flag off when
    /// `DisableParcelBans` is on, and the height is kept as read — no range
    /// snap, because the ini write at 146 bypasses the dead property setter
    /// (111-120).
    #[test]
    fn ban_lines_read_the_three_land_management_keys() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());

        // Absent keys: the field initials (92-93, 111). The shipped section
        // carries `ShowParcelBansLines = true` and neither of the other two
        // (`fixtures/config/region-shipped/resolved.txt`), so a stock region
        // resolves the same way.
        let bans = read(&server).unwrap().ban_lines.clone();
        assert_eq!(bans, ferroan_scene::BanLines::default());

        // The fold in both directions: `DisableParcelBans` on forces the show
        // flag off (147-148) even where the show key is on, and forceful bans
        // left on leaves the show key standing.
        server.set("LandManagement", "DisableParcelBans", "true");
        server.set("LandManagement", "ShowParcelBansLines", "true");
        let bans = read(&server).unwrap().ban_lines.clone();
        assert!(!bans.forceful, "143-144: disable turns forceful bans off");
        assert!(!bans.show_lines, "147-148: the fold forces the show off");

        server.set("LandManagement", "DisableParcelBans", "false");
        let bans = read(&server).unwrap().ban_lines.clone();
        assert!(bans.forceful);
        assert!(bans.show_lines, "the fold does not fire, the key stands");

        server.set("LandManagement", "ShowParcelBansLines", "false");
        let bans = read(&server).unwrap().ban_lines.clone();
        assert!(bans.forceful);
        assert!(!bans.show_lines, "145: the show key off");

        // The height is kept as read: the values outside the dead setter's
        // (20, 5000] range are kept, and so are the values inside it.
        for value in ["5", "20", "9999", "250.5"] {
            server.set("LandManagement", "BanLineSafeHeight", value);
            let bans = read(&server).unwrap().ban_lines.clone();
            assert_eq!(
                bans.safe_height,
                value.parse::<f32>().unwrap(),
                "146 writes the field directly: the kept value is the configured one"
            );
        }

        // The keys live in `[LandManagement]` and nowhere else: a read that
        // also picked them up from an unrelated section would pass every case
        // above and fail here.
        server.set("LandManagement", "BanLineSafeHeight", "40");
        server.set("Startup", "BanLineSafeHeight", "70");
        assert_eq!(
            read(&server).unwrap().ban_lines.safe_height,
            40.0,
            "the section is the pin's own (135)"
        );
    }

    /// The refusal side of the same read: the pin's `GetBoolean` and
    /// `GetFloat` throw out of `Initialise` on a value that is not
    /// `true`/`false` or not a number, and Ferroan stops startup for all of
    /// them. The float shapes are the measured Nini ones the `[Sounds]`
    /// reader records — the same `GetFloat` call — which
    /// `sounds_max_distance_matches_the_measured_nini_answers` replays for
    /// that key.
    #[test]
    fn ban_lines_refuse_what_the_pins_nini_refuses() {
        let mut server = server();
        let read = |server: &Config| RegionConfig::from_configs(server, &regions());

        server.set("LandManagement", "DisableParcelBans", "yes");
        assert!(read(&server).is_err(), "143's GetBoolean throws");
        server.set("LandManagement", "DisableParcelBans", "false");

        server.set("LandManagement", "ShowParcelBansLines", "1");
        assert!(read(&server).is_err(), "145's GetBoolean throws");
        server.set("LandManagement", "ShowParcelBansLines", "true");

        for bad in ["not-a-number", "", "inf", "+inf", "-inf", "1.5,5", ",5"] {
            server.set("LandManagement", "BanLineSafeHeight", bad);
            assert!(read(&server).is_err(), "146's GetFloat throws on {bad:?}");
        }

        // The measured spellings the pin answers: leading ASCII and trailing
        // Unicode white trim, the thousands-grouping comma groups, the
        // exponent reads, and a non-finite value is kept as read — the reader
        // has no finite filter, as the pin's has none.
        for (text, expected) in [
            (" 42.5 ", 42.5),
            ("1,000", 1000.0),
            ("1e2", 100.0),
            ("Infinity", f32::INFINITY),
        ] {
            server.set("LandManagement", "BanLineSafeHeight", text);
            assert_eq!(
                read(&server).unwrap().ban_lines.safe_height,
                expected,
                "the pin's Nini answers {text:?} as {expected}"
            );
        }
    }

    /// Every answer `fixtures/remote-admin/ini.json` records from the pin's own
    /// Nini, driven through the reader the region actually uses. The fixture's
    /// probes are of `GetBoolean`, `GetInt` and `GetString`; each is mapped onto
    /// the key the plugin reads it for, so a change to `remote_admin_settings`
    /// cannot leave the fixture's claims standing next to it. The shipped
    /// section carries the create row's four keys as well (Q689), so the
    /// written-form contract the create flow reads — as written, absent apart
    /// from empty, quoted values unquoted, the names exact — is checked
    /// against the recording too.
    #[test]
    fn the_remote_admin_reader_gives_every_answer_the_pins_nini_gives() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/remote-admin/ini.json"
        );
        let text = fs::read_to_string(path).expect("the fixture");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
        let probes = |name: &str| {
            fixture[name]
                .as_array()
                .unwrap_or_else(|| panic!("{name} is an array"))
                .clone()
        };
        let read = |key: &str, value: &str| {
            let mut server = server();
            // 91–92 gates the section, so the pin reaches the port at 101, the
            // address list at 103 and the method table at 170 only inside an
            // enabled one. A probe of a key other than `enabled` has to enable
            // the section, or the comparison is against a reader that gives up
            // earlier than the pin does and never reaches the key.
            if key != "enabled" {
                server.set("RemoteAdmin", "enabled", "true");
            }
            server.set("RemoteAdmin", key, value);
            RegionConfig::from_configs(&server, &regions()).map(|config| config.remote_admin)
        };

        // `enabled`, as `GetBoolean` reads it (92). Nini accepts only true and
        // false in any case and throws on anything else.
        for probe in probes("boolean_probes") {
            let written = probe["text"].as_str().expect("text");
            let outcome = read("enabled", written);
            if probe["ok"].as_bool().expect("ok") {
                assert_eq!(
                    outcome.expect("Nini accepted it").enabled,
                    probe["value"].as_str().expect("value") == "True",
                    "{written:?}"
                );
            } else {
                assert!(
                    outcome.is_err(),
                    "{written:?} is refused, as Nini refuses it, and the plugin's throw escapes its catch"
                );
            }
        }

        // `port`, as `GetInt` reads it (101). Nini accepts a number outside a
        // port and the plugin casts it to `uint` at 121; Ferroan refuses one.
        for probe in probes("int_probes") {
            let written = probe["text"].as_str().expect("text");
            let outcome = read("port", written);
            if !probe["ok"].as_bool().expect("ok") {
                assert!(outcome.is_err(), "{written:?}");
                continue;
            }
            let number: i64 = probe["value"]
                .as_str()
                .expect("value")
                .parse()
                .expect("an int");
            match u16::try_from(number) {
                Ok(expected) => assert_eq!(
                    outcome.expect("inside a port").port,
                    expected,
                    "{written:?}"
                ),
                Err(_) => assert!(
                    outcome.is_err(),
                    "{written:?} is not a port, and the cast at 121 would carry it to a listener"
                ),
            }
        }

        // 91–92 gates the section, and the gate is what a disabled one buys: the
        // pin's "No config or disabled" branch reads nothing, so a port outside
        // `u16` cannot stop a region whose listener is off. The same value in an
        // enabled section still refuses, which is what says the gate changed the
        // disabled case and not the validation.
        let mut disabled = server();
        disabled.set("RemoteAdmin", "enabled", "false");
        disabled.set("RemoteAdmin", "port", "99999999");
        let outcome = RegionConfig::from_configs(&disabled, &regions())
            .map(|config| config.remote_admin)
            .expect("a disabled section is not validated");
        assert!(!outcome.enabled, "the section is off");
        assert_eq!(outcome.port, 0, "the unread port is the shipped one");
        let mut enabled = server();
        enabled.set("RemoteAdmin", "enabled", "true");
        enabled.set("RemoteAdmin", "port", "99999999");
        assert!(
            RegionConfig::from_configs(&enabled, &regions()).is_err(),
            "an enabled section still refuses a port outside u16, as the cast at 121 would"
        );

        // The string keys, as `GetString` reads them (100, 103, 119, 170).
        // `bind_ip_address` is the one the pin trims at 119, and `ferroan-config`
        // trims the end of every value, so both sides meet at the same text.
        for probe in probes("string_probes") {
            let written = probe["text"].as_str().expect("text");
            let settings = read("bind_ip_address", written).expect("a string is always read");
            assert_eq!(
                settings.bind_ip_address,
                probe["value"].as_str().expect("value").trim(),
                "{written:?}"
            );
        }

        // The shipped section's six keys, as the fixture records Nini answering
        // them from `RegionServerDefaults.ini`. 91–92 gates the section, and the
        // shipped file's `enabled = False` takes the "No config or disabled"
        // branch, which reads none of them, so the comparison reads the file's
        // values with the section on, as the probe loops above do. The off file
        // itself is `the_shipped_section_is_off_and_keeps_its_word` in the
        // integration tests, and the disabled gate is the port block above.
        let mut shipped_server = server();
        let shipped = fixture["shipped"].as_object().expect("an object");
        for (key, answer) in shipped {
            if key == "section_present" || key == "keys" {
                continue;
            }
            let value = answer["value"]
                .as_str()
                .unwrap_or_else(|| panic!("{key} has a value"));
            shipped_server.set("RemoteAdmin", key, value);
        }
        shipped_server.set("RemoteAdmin", "enabled", "True");
        let loaded = RegionConfig::from_configs(&shipped_server, &regions())
            .expect("the shipped section loads")
            .remote_admin;
        let answer = |key: &str| shipped[key]["value"].as_str().expect("a value");
        assert!(loaded.enabled, "the cross-read reads the section enabled");
        assert_eq!(loaded.port, answer("port").parse::<u16>().expect("a port"));
        assert_eq!(loaded.access_password, answer("access_password"));
        assert_eq!(loaded.bind_ip_address, answer("bind_ip_address").trim());
        assert_eq!(loaded.enabled_methods, answer("enabled_methods"));
        assert!(
            loaded.access_ip_addresses.is_empty(),
            "the shipped file comments the list out, so Nini answers an empty string and no entry survives"
        );
        // The create row's four keys (Q689), as written: the reader hands the
        // create flow the text and the flow's own conversion answers — the
        // recording's cases pin that half. The loop above wrote the recorded
        // answers back as the keys' values, so the pass-through comparisons
        // are against the pin's Nini for the shipped file, and the faces
        // below are the ones the write-back cannot show: the file's quoted
        // template, the limit the file leaves commented out, a written
        // negative limit, an empty value, an exact name and a disabled
        // section.
        assert_eq!(
            loaded.create_region_enable_voice.as_deref(),
            Some(answer("create_region_enable_voice"))
        );
        assert_eq!(
            loaded.create_region_public.as_deref(),
            Some(answer("create_region_public"))
        );
        assert_eq!(
            loaded.region_file_template.as_deref(),
            Some(answer("region_file_template"))
        );
        assert_eq!(loaded.region_limit.as_deref(), Some(answer("region_limit")));
        // The shipped file writes the template quoted and Nini answers it
        // unquoted — the recorded value is the proof — so the reader must
        // hand the flow the same unquoted text. The face goes through the
        // parser, where the quotes come off: `set` stores what it is given.
        let quoted = Config::parse(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n\
             [RemoteAdmin]\nenabled=true\n\
             region_file_template = \"{0}x{1}-{2}.ini\"\n",
        )
        .expect("the quoted template parses");
        assert_eq!(
            RegionConfig::from_configs(&quoted, &regions())
                .expect("the quoted template loads")
                .remote_admin
                .region_file_template
                .as_deref(),
            Some(answer("region_file_template"))
        );
        // The limit the file leaves commented out is absent, and absent is
        // the code default's half of the read at 705: the flow takes 0, which
        // is the answer the fixture records for the key. The three active
        // keys read as the file writes them.
        let mut absent = server();
        absent.set("RemoteAdmin", "enabled", "true");
        absent.set("RemoteAdmin", "create_region_enable_voice", "false");
        absent.set("RemoteAdmin", "create_region_public", "false");
        absent.set("RemoteAdmin", "region_file_template", "{0}x{1}-{2}.ini");
        let absent_settings = RegionConfig::from_configs(&absent, &regions())
            .expect("the shipped shape loads")
            .remote_admin;
        assert_eq!(absent_settings.region_limit, None);
        assert_eq!(
            absent_settings.create_region_enable_voice.as_deref(),
            Some("false")
        );
        assert_eq!(
            absent_settings.create_region_public.as_deref(),
            Some("false")
        );
        assert_eq!(
            absent_settings.region_file_template.as_deref(),
            Some("{0}x{1}-{2}.ini")
        );
        // A written negative limit reaches the flow as written — the
        // recording's "a negative limit refuses every create" case is the
        // pin's answer for it — and a key present but empty is not the
        // absent key: the flow's conversion refuses the empty text, where
        // the fixture's probes record Nini refusing an empty integer and
        // answering an empty string.
        let mut faces = server();
        faces.set("RemoteAdmin", "enabled", "true");
        faces.set("RemoteAdmin", "region_limit", "-1");
        faces.set("RemoteAdmin", "region_file_template", "");
        let faces_settings = RegionConfig::from_configs(&faces, &regions())
            .expect("the written faces load")
            .remote_admin;
        assert_eq!(faces_settings.region_limit.as_deref(), Some("-1"));
        assert_eq!(faces_settings.region_file_template.as_deref(), Some(""));
        // The names match exactly, as Nini matches them: a differently
        // spelled key is not the read at 705.
        let mut misspelled = server();
        misspelled.set("RemoteAdmin", "enabled", "true");
        misspelled.set("RemoteAdmin", "REGION_LIMIT", "-1");
        assert_eq!(
            RegionConfig::from_configs(&misspelled, &regions())
                .expect("a misspelled key loads")
                .remote_admin
                .region_limit,
            None
        );
        // A disabled section leaves all four None — the pin's gate at 91–92
        // keeps the method unregistered, so no create call reads them there.
        let mut off = server();
        off.set("RemoteAdmin", "enabled", "false");
        off.set("RemoteAdmin", "region_limit", "-1");
        off.set("RemoteAdmin", "region_file_template", "{0}x{1}-{2}.ini");
        let off_settings = RegionConfig::from_configs(&off, &regions())
            .expect("a disabled section loads")
            .remote_admin;
        assert_eq!(off_settings.region_limit, None);
        assert_eq!(off_settings.create_region_enable_voice, None);
        assert_eq!(off_settings.create_region_public, None);
        assert_eq!(off_settings.region_file_template, None);
        assert_eq!(shipped["section_present"].as_bool(), Some(true));
        assert_eq!(shipped["keys"].as_array().expect("an array").len(), 7);
    }

    /// The address list `Initialise` builds at 102–115 from the `GetString`
    /// value: the empty guard, the split on the pin's own comma, the trim per
    /// part and the non-empty parts kept in split order, compared entry by
    /// entry against what the oracle recorded. The pin adds what it keeps to a
    /// `HashSet`, so a repeated address collapses to one membership;
    /// Ferroan's list keeps the repeat and the membership is the same, which
    /// is all the check at 246 reads.
    #[test]
    fn the_address_list_reader_builds_what_initialise_builds() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/remote-admin/ini.json"
        );
        let text = fs::read_to_string(path).expect("the fixture");
        let fixture: serde_json::Value = serde_json::from_str(&text).expect("the fixture parses");
        let probes = fixture["address_list_probes"]
            .as_array()
            .unwrap_or_else(|| panic!("address_list_probes is an array"))
            .clone();
        assert!(!probes.is_empty(), "the fixture records the construction");
        for probe in probes {
            let written = probe["text"].as_str().expect("text");
            let recorded: Vec<&str> = probe["entries"]
                .as_array()
                .unwrap_or_else(|| panic!("entries is an array"))
                .iter()
                .map(|entry| entry.as_str().expect("an entry"))
                .collect();
            let mut server = server();
            // 91–92 gates the section, so the construction at 103–115 runs
            // only inside an enabled one.
            server.set("RemoteAdmin", "enabled", "true");
            server.set("RemoteAdmin", "access_ip_addresses", written);
            let loaded = RegionConfig::from_configs(&server, &regions())
                .expect("the section loads")
                .remote_admin;
            let built: Vec<&str> = loaded
                .access_ip_addresses
                .iter()
                .map(String::as_str)
                .collect();
            assert_eq!(built, recorded, "{written:?}");
        }
    }

    /// The reader-to-listener seam end to end: the config entry ` 127.0.0.1 `
    /// with its spaces is trimmed by the reader, and a listener built from
    /// what the reader loaded admits the loopback caller the entry names.
    ///
    /// `ini.json`'s spaced-entry auth case records the check against a raw
    /// field — the membership comparison reads the entry as written, so a
    /// field nobody trimmed refuses its own caller. The production path never
    /// presents that state: the pin's construction trims every split part
    /// (102–115) and this reader trims too, so the case and this test pin the
    /// two halves together — the raw field refuses, and the reader never
    /// produces one. The serve setup mirrors the integration harness; the
    /// production wiring it mirrors is now mounted by a test of its own —
    /// `shared_http_service` in `main.rs`, which `serve` calls and the binary's
    /// `the_shared_mount_dispatches_the_root` drives over a real socket (Q688's
    /// first-pass review).
    #[tokio::test]
    async fn a_spaced_entry_reaches_the_listener_trimmed() {
        let mut server = server();
        server.set("RemoteAdmin", "enabled", "true");
        server.set("RemoteAdmin", "access_password", "s3cret-pass");
        server.set("RemoteAdmin", "access_ip_addresses", " 127.0.0.1 ");
        let loaded = RegionConfig::from_configs(&server, &regions())
            .expect("the section loads")
            .remote_admin;
        assert_eq!(
            loaded.access_ip_addresses,
            vec!["127.0.0.1".to_owned()],
            "the reader trims the split part"
        );
        let admin = crate::remote_admin::RemoteAdmin::new(&loaded).expect("the listener builds");
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind an ephemeral port");
        let address = socket.local_addr().expect("the bound address");
        tokio::spawn(async move {
            axum::serve(
                socket,
                crate::remote_admin::RemoteAdmin::router(std::sync::Arc::new(admin))
                    .into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .expect("the listener serves");
        });
        let response = reqwest::Client::new()
            .post(format!("http://{address}/"))
            .header(reqwest::header::CONTENT_TYPE, "text/xml")
            .body(
                "<methodCall><methodName>admin_broadcast</methodName><params><param><value><struct>\
                <member><name>password</name><value><string>s3cret-pass</string></value></member>\
                <member><name>message</name><value><string>hello</string></value></member>\
                </struct></value></param></params></methodCall>",
            )
            .send()
            .await
            .expect("the request sends");
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let text = response.text().await.expect("the reply text");
        assert!(
            !text.contains("not authorized"),
            "the trimmed entry admits the caller: {text}"
        );
        // Since Q691 `admin_broadcast` carries the pin's body, so the passing
        // checks and the body answer the pin's passing reply: `accepted` and
        // `success` true (445–446), the walk of a listener with no region
        // adding nothing. The `not implemented` message the stub answered
        // before this row is gone with the stub.
        assert!(
            text.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "the checks passed and the body set the flag: {text}"
        );
        assert!(
            text.contains("<name>success</name><value><boolean>1</boolean>"),
            "the body ran to its answer: {text}"
        );
    }

    /// Q370b: the DNS gate's answer for the fixture. `127.0.0.1` is the only
    /// name that resolves — every case that reaches the gate configures it —
    /// and every other name, including the fixture's
    /// `no.such.host.invalid.test`, answers `None`, the pin's `return null`.
    /// Nothing here asks the host's resolver.
    struct FixtureDns;

    impl ferroan_services::grid::DnsResolver for FixtureDns {
        fn lookup<'a>(
            &'a self,
            host: &'a str,
        ) -> ferroan_services::grid::DnsFuture<'a, Option<std::net::IpAddr>> {
            Box::pin(async move {
                if host.eq_ignore_ascii_case("127.0.0.1") {
                    Ok(Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)))
                } else {
                    Ok(None)
                }
            })
        }
    }

    /// Q844a: the pin's `catch` around `Util.GetHostFromDNS` (`Util.cs`
    /// 1796-1799), which the resolver trait's `Err(())` stands for. [`FixtureDns`]
    /// answers every name it does not know with `Ok(None)`, the pin's `return
    /// null`, and so cannot reach this arm at all.
    struct FailingDns;

    impl ferroan_services::grid::DnsResolver for FailingDns {
        fn lookup<'a>(
            &'a self,
            _host: &'a str,
        ) -> ferroan_services::grid::DnsFuture<'a, Option<std::net::IpAddr>> {
            Box::pin(async move { Err(()) })
        }
    }

    /// Q844a: a resolver that answers the host only after
    /// `ferroan_services::grid::DNS_TIMEOUT` has come and gone, so a gate that
    /// bound the lookup itself could not reach the answer. Paused time, because a
    /// test that spent thirty real seconds proving the gate waits is the kind
    /// that gets skipped rather than run, and the arm is the same code either way.
    struct SlowDns;

    impl ferroan_services::grid::DnsResolver for SlowDns {
        fn lookup<'a>(
            &'a self,
            _host: &'a str,
        ) -> ferroan_services::grid::DnsFuture<'a, Option<std::net::IpAddr>> {
            Box::pin(async move {
                tokio::time::sleep(ferroan_services::grid::DNS_TIMEOUT * 3).await;
                Ok(Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)))
            })
        }
    }

    /// One recorded number, as the `f64` the pin's field held.
    fn recorded_number(state: &serde_json::Value, field: &str, id: &str) -> f64 {
        state[field]
            .as_f64()
            .unwrap_or_else(|| panic!("{id}: the recorded {field} is a number"))
    }

    /// One recorded number against the one this read produced.
    ///
    /// Not bit for bit, because serde_json 1.0.154's decimal parser is not always
    /// correctly rounded: [Q569d](../../../../docs/found/Q569d.md) records two
    /// fixtures where it reads a literal one f64 ulp below the value `str::parse`
    /// reads, and `0.0011574074074074073` — the pin's `100 / 86400.0`
    /// (`EmailModule.cs` 86) — is a third. The allowance is 64 ulps, which is
    /// sixty-four times the parser's error and still far tighter than the
    /// difference this comparison is here to catch: every rate the fixture
    /// records is an integer over 3600 or over 86400, and two different such
    /// quotients differ by at least one part in 5e10, so a wrong numerator or a
    /// wrong denominator is refused by any allowance under that.
    fn same_number(got: f64, want: f64, field: &str, id: &str) {
        let worst = got.abs().max(want.abs());
        assert!(
            got == want || (got - want).abs() <= 64.0 * f64::EPSILON * worst,
            "{id}: {field} is {got:?}, the pin recorded {want:?}"
        );
    }

    /// Q844a: the `[Network]` read [`url_settings`] and [`settle_url_host`] make,
    /// against the literals `fixtures/script-oracle/url.txt` records for the pin's
    /// own `UrlModule.Initialise` (`UrlModule.cs` 119-169 at Pin10
    /// `7dbaf74dd6`). The oracle builds its ini inside
    /// `tools/script-oracle/Sets/Url.cs` and writes no case file, so the five
    /// sections below are the fixture's five sections rewritten as ini and every
    /// figure asserted is one the fixture prints: `module disabled host - total 0`
    /// at 15 and 29, `module enabled host localhost http <http-port> https
    /// <https-port> total 1000` at 43, `total 1` at 61 and `module enabled host
    /// localhost http <http-port> total 1000` at 77. The two denial reasons at 24
    /// and 38 are the first two of the three texts [`url_settings`] writes, and
    /// 89's `said event URL_REQUEST_DENIED <code2> []` is the empty reason an
    /// enabled module with no HTTPS server answers.
    ///
    /// The host is `127.0.0.1` and not the fixture's `localhost` because
    /// [`FixtureDns`] answers the one and not the other. What is under test is the
    /// gate's verdict and not the resolution: `localhost` resolving is what the
    /// pin's run witnessed at 43, and `127.0.0.1` is the literal-address arm of
    /// `Util.GetHostFromDNS` (`Util.cs` 1783-1789) that [`settle_url_host`]'s
    /// resolver already mirrors.
    #[tokio::test]
    async fn url_settings_match_the_script_oracle_url_fixture() {
        let parse = |text: &str| {
            Config::parse(text).unwrap_or_else(|error| panic!("the ini parses: {error}"))
        };

        // `network-missing` (14-27): no `[Network]` section, so 124's else runs
        // and 140-142 return before any read. `shard` keeps 94's initializer and
        // `total_urls` keeps 107's uninitialized 0.
        let mut settings = url_settings(&parse("[GridService]\nGridServerURI=x\n"), 9000)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            !settings.config.enabled,
            "network-missing: the module is off"
        );
        assert_eq!(
            settings.config.error,
            "[Network] configuration missing, HTTP listener for LSL disabled"
        );
        assert_eq!(
            settings.config.host, "",
            "network-missing: the fixture's `host -`"
        );
        assert_eq!(settings.config.total_urls, 0, "network-missing: total 0");
        assert_eq!(settings.config.shard, "OpenSim", "network-missing: 94");
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            !settings.config.enabled,
            "network-missing: the gate never ran, so nothing enables it"
        );

        // `host-unset` (28-41): the section is there and the key is not, so 129
        // stores null and 145-149 refuse. 126-127 have already run, so `shard` and
        // `http_port` carry what they were read as.
        let mut settings = url_settings(&parse("[Network]\nshard=OpenSim\n"), 9000)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(!settings.config.enabled, "host-unset: the module is off");
        assert_eq!(
            settings.config.error,
            "ExternalHostNameForLSL not defined in configuration, HTTP listener for LSL disabled"
        );
        assert_eq!(
            settings.config.host, "",
            "host-unset: the fixture's `host -`"
        );
        assert_eq!(settings.config.total_urls, 0, "host-unset: total 0");
        assert_eq!(settings.config.http_port, 9000, "host-unset: 133 ran");
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(!settings.config.enabled, "host-unset: still off");

        // `enabled` (42-59), `at-cap` (60-75) and `secure-off` (76-91): the gate
        // passes, 160-161 turn the module on and clear the text, and 163-168 read
        // the total. `https_port` is 0 in all three and not the fixture's
        // `<https-port>` in the first two: Ferroan refuses a TLS listener at
        // startup and `url_settings` does not read `https_listener`, so the
        // module answers a secure URL request with a denial carrying the empty
        // error text — which is exactly what `secure-off`'s 89 records, and what
        // every Ferroan region answers.
        for (id, total, https_listener) in [
            ("enabled", "1000", true),
            ("at-cap", "1", true),
            ("secure-off", "1000", false),
        ] {
            let ini = format!(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\nhttps_listener={https_listener}\n\
                 [LL-Functions]\nmax_external_urls_per_simulator={total}\n"
            );
            let mut settings =
                url_settings(&parse(&ini), 9000).unwrap_or_else(|error| panic!("{id}: {error}"));
            settle_url_host(&mut settings, &FixtureDns)
                .await
                .unwrap_or_else(|error| panic!("{id}: {error}"));
            assert!(settings.config.enabled, "{id}: the module is on");
            assert_eq!(settings.config.error, "", "{id}: 161 clears the text");
            assert_eq!(
                settings.config.host, "127.0.0.1",
                "{id}: 129 stores the text whether or not it resolves"
            );
            assert_eq!(settings.config.http_port, 9000, "{id}: 133");
            assert_eq!(
                settings.config.https_port, 0,
                "{id}: `https_listener` is not read"
            );
            assert_eq!(
                settings.config.total_urls,
                total
                    .parse::<i32>()
                    .expect("the fixture's total is a number"),
                "{id}: the fixture's total"
            );
        }

        // 168: the gate passed and `[LL-Functions]` is absent, so the default. No
        // fixture section prints it — all five set the key or refuse at the gate —
        // and 102's constant is the figure.
        let mut settings = url_settings(
            &parse("[Network]\nExternalHostNameForLSL=127.0.0.1\n"),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(settings.config.enabled, "168: the gate passed");
        assert_eq!(settings.config.total_urls, 15_000, "168's DefaultTotalUrls");

        // 152-158: the host does not resolve. The third text, the module off and
        // the total left at 0, because 163-168 never run. No fixture section
        // covers it — the oracle's `localhost` always resolved — so the text is
        // the pin's own and the two figures are 87's and 107's initials.
        let mut settings = url_settings(
            &parse("[Network]\nExternalHostNameForLSL=no-such-host.invalid\n"),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(!settings.config.enabled, "152-158: the module is off");
        assert_eq!(
            settings.config.error,
            "Could not resolve ExternalHostNameForLSL, HTTP listener for LSL disabled"
        );
        assert_eq!(settings.config.total_urls, 0, "163-168 never ran");

        // 166: a total that is not a signed 32-bit integer throws out of `GetInt`
        // with no `catch` around it, and the loader calls `Initialise` outside the
        // `catch` that wraps only `CreateInstance`
        // (`RegionModulesControllerPlugin.cs` 173-184), so the region does not
        // start. The gate has passed by then, which is why this refuses after
        // `settle_url_host` and not in `url_settings`.
        let mut settings = url_settings(
            &parse(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n\
                 [LL-Functions]\nmax_external_urls_per_simulator=not a number\n",
            ),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let error = settle_url_host(&mut settings, &FixtureDns)
            .await
            .expect_err("a total that is not a number stops the region");
        assert!(
            matches!(error, RegionConfigError::Value { key, .. } if key == "max_external_urls_per_simulator"),
            "{error:?}"
        );

        // 166 keeps any signed 32-bit integer and the pin clamps nothing: a total
        // above `DefaultTotalUrls` is stored and every grant is then denied against
        // it. Ferroan refuses such a total where the module is built instead, and
        // this is the case that witnesses the claim rather than asserting it — that
        // the configured figure reaches `UrlModule::new` unclamped, and that the
        // module's own refusal is what fires on it. Without it the doc's sentence
        // would be prose about a check no test reaches.
        let mut settings = url_settings(
            &parse(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n\
                 [LL-Functions]\nmax_external_urls_per_simulator=2147483647\n",
            ),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            settings.config.total_urls,
            i32::MAX,
            "the read keeps the configured figure and clamps nothing"
        );
        assert!(
            matches!(
                crate::lsl_http::UrlModule::new(settings.config),
                Err(crate::lsl_http::Bound::Urls)
            ),
            "the module's own refusal is what catches a total above its cap"
        );
    }

    /// Q844a: the arm of [`settle_url_host`]'s resolution [`FixtureDns`] cannot
    /// reach — the resolver's `Err(())`, which stands for the pin's `catch` around
    /// `Util.GetHostFromDNS` (`Util.cs` 1796-1799) and for the deadline the
    /// resolver owns reporting its own expiry. It leaves `IsResolvedHost` clear
    /// exactly as a name that does not resolve does, so it takes 152-158's refusal
    /// and the third text; what this witnesses is that it is read as a failure and
    /// not as a pass, which is the half of the match a name that resolves and a
    /// name that does not leave untested.
    #[tokio::test]
    async fn settle_url_host_reads_a_resolver_failure_as_a_refusal() {
        let parse = |text: &str| {
            Config::parse(text).unwrap_or_else(|error| panic!("the ini parses: {error}"))
        };
        let mut settings = url_settings(
            &parse(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n\
                 [LL-Functions]\nmax_external_urls_per_simulator=1000\n",
            ),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        settle_url_host(&mut settings, &FailingDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(!settings.config.enabled, "152-158 leaves the module off");
        assert_eq!(
            settings.config.error,
            "Could not resolve ExternalHostNameForLSL, HTTP listener for LSL disabled",
            "the third text"
        );
        assert_eq!(
            settings.config.total_urls, 0,
            "163-168 never ran, so the total keeps 107's 0"
        );
        assert_eq!(
            settings.config.host, "127.0.0.1",
            "129 stored the text before the gate ran"
        );
    }

    /// Q844a's review: 145 refuses null, empty **and whitespace-only**, and a
    /// quoted value keeps the whitespace it carries, so the deciding spelling is
    /// `ExternalHostNameForLSL="  "`.
    ///
    /// The gate asked `is_empty`, which two spaces are not, and handed the text to
    /// the DNS gate instead. The module came off either way, but with the third
    /// text where the pin writes the second, and `RequestURL` (`UrlModule.cs` 229
    /// at Pin10 `7dbaf74dd6`) hands the script the text it was refused with as the
    /// denial's reason — so the operator's two spaces were a client-visible
    /// difference in why the URL was denied. [`is_empty_or_whitespace`] is 145's
    /// own predicate, and this drives every spelling that tells it from `is_empty`.
    ///
    /// Neither resolver may change the answer, and that is what tells the two
    /// refusals apart: a gate that refused at 145 never reaches 152, so
    /// `FixtureDns` — the pin's null for every name but `127.0.0.1` — and
    /// `FailingDns` — its `catch` at `Util.cs` 1796-1799 — must each leave the
    /// second text and the total at 107's 0, because 163-168 never ran. A
    /// whitespace-only host that reached either resolver would come back with the
    /// third text, which is the divergence this reddens on.
    #[tokio::test]
    async fn the_url_gate_refuses_a_whitespace_only_host_where_145_refuses_it() {
        let total = "[LL-Functions]\nmax_external_urls_per_simulator=1000\n";
        // The text 145-149 writes, in the pin's own words and not the const's: a
        // test that read the const would follow it wherever it went.
        const NO_HOST: &str =
            "ExternalHostNameForLSL not defined in configuration, HTTP listener for LSL disabled";
        for (id, spelling, stored) in [
            ("absent", None, ""),
            ("empty", Some(""), ""),
            ("quoted-empty", Some("\"\""), ""),
            ("quoted-spaces", Some("\"  \""), "  "),
            ("quoted-tab", Some("\"\t\""), "\t"),
            (
                "quoted-unicode",
                Some("\"\u{00a0}\u{2003}\""),
                "\u{00a0}\u{2003}",
            ),
        ] {
            let ini = match spelling {
                Some(text) => format!("[Network]\nExternalHostNameForLSL={text}\n{total}"),
                None => format!("[Network]\nshard=OpenSim\n{total}"),
            };
            let parse = |text: &str| {
                Config::parse(text).unwrap_or_else(|error| panic!("{id}: the ini parses: {error}"))
            };
            let resolvers: [(&dyn ferroan_services::grid::DnsResolver, &str); 2] =
                [(&FixtureDns, "fixture"), (&FailingDns, "failing")];
            for (resolver, name) in resolvers {
                let mut settings = url_settings(&parse(&ini), 9000)
                    .unwrap_or_else(|error| panic!("{id}/{name}: {error}"));
                assert!(
                    settings.pending.is_none(),
                    "{id}/{name}: 145 refused, so 152 was never reached and nothing is pending"
                );
                assert_eq!(
                    settings.config.host, stored,
                    "{id}/{name}: 129 stored the text whether or not it is usable"
                );
                settle_url_host(&mut settings, resolver)
                    .await
                    .unwrap_or_else(|error| panic!("{id}/{name}: {error}"));
                assert!(!settings.config.enabled, "{id}/{name}: the module is off");
                assert_eq!(
                    settings.config.error, NO_HOST,
                    "{id}/{name}: 147's text, not 155's"
                );
                assert_eq!(
                    settings.config.total_urls, 0,
                    "{id}/{name}: 163-168 never ran, so the total keeps 107's 0"
                );
            }
        }

        // The control: a host that is not blank reaches 152 and the module is on,
        // so the six refusals above are 145's and not a gate that refuses everything.
        let mut settings = url_settings(
            &Config::parse(&format!(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n{total}"
            ))
            .unwrap_or_else(|error| panic!("the ini parses: {error}")),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(settings.config.enabled, "160-161 turn the module on");
        assert_eq!(settings.config.error, "", "161 clears the text");
        assert_eq!(settings.config.total_urls, 1000, "166 read the total");
    }

    /// Q844a: a resolver that answers later than
    /// `ferroan_services::grid::DNS_TIMEOUT` still resolves the gate.
    ///
    /// The bound belongs to the resolver and not to the gate. `SystemDns`
    /// enforces `DNS_TIMEOUT` and reports its expiry under
    /// `hypergrid.dns-seconds`, and the gate reads that report as the `Err(())`
    /// it already read as the pin's `catch`; a second timeout here enforced the
    /// same deadline twice from the same instant, and the outer one — registered
    /// first, so the one that won — folded the expiry into an ordinary `Ok(None)`.
    /// A host that resolved then disabled the module and left every limit counter
    /// unchanged. This is that case from the other side: thirty seconds of paused
    /// time and an answer, where the gate's own ten seconds used to cut in first.
    ///
    /// The owner's half — that the expiry is reported once and not swallowed — is
    /// `SystemDns`'s to witness and is witnessed in
    /// `crates/ferroan-services/src/grid/region_uri.rs`.
    #[tokio::test(start_paused = true)]
    async fn the_url_gate_leaves_its_deadline_to_the_resolver() {
        let mut settings = url_settings(
            &Config::parse(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n\
                 [LL-Functions]\nmax_external_urls_per_simulator=1000\n",
            )
            .unwrap_or_else(|error| panic!("the ini parses: {error}")),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        settle_url_host(&mut settings, &SlowDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(
            settings.config.enabled,
            "the resolver answered, three bounds' worth past the deadline it owns, \
             so 160-161 turn the module on"
        );
        assert_eq!(settings.config.error, "", "161 clears the text");
        assert_eq!(settings.config.total_urls, 1000, "163-168 ran");
    }

    /// Q844a: the total 163-168 reads, over the shape `url.txt` cannot print and
    /// over every spelling `fixtures/friends/dotnet-parse.json` records the pinned
    /// runtime answering for `Int32`.
    ///
    /// The oracle builds its ini with Nini's `Set` over an `int`
    /// (`tools/script-oracle/Sets/Url.cs` 259), so all five sections it recorded
    /// carry bare digits and none of them reaches the conversion this read makes.
    /// A quoted value does: `ferroan-config`'s parser skips the run after the `=`
    /// and then takes a leading quote and keeps everything up to its partner
    /// verbatim, trimming nothing inside it (`parse.rs` 400-434), so
    /// `max_external_urls_per_simulator=" 1000 "` stores ` 1000 `. Nini's `GetInt`
    /// answers 1000 for that text and Rust's `parse` refuses it, which is how a
    /// valid limit came to stop the region at [`RegionConfig::resolve_url`].
    ///
    /// The sweep's expectations are the fixture's own recorded answers, which
    /// `cargo xtask friends parse-generate` wrote by asking the pin's assemblies
    /// under both cultures, and not literals copied out of a document.
    #[tokio::test]
    async fn the_url_total_reads_the_quoted_and_the_recorded_spellings_as_the_pin_does() {
        // The quoted value, end to end through the parser.
        let mut settings = url_settings(
            &Config::parse(
                "[Network]\nExternalHostNameForLSL=127.0.0.1\n\
                 [LL-Functions]\nmax_external_urls_per_simulator=\" 1000 \"\n",
            )
            .unwrap_or_else(|error| panic!("the ini parses: {error}")),
            9000,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            settings.pending_read.as_deref(),
            Some(" 1000 "),
            "the parser keeps the white space a quoted value carries, which is \
             the half of the case a bare `1000` cannot reach"
        );
        settle_url_host(&mut settings, &FixtureDns)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(settings.config.enabled, "the gate passed");
        assert_eq!(
            settings.config.total_urls, 1000,
            "166 read 1000 out of the stored text"
        );

        let recorded: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/friends/dotnet-parse.json"))
                .expect("the friends fixture parses");
        assert_eq!(
            recorded["revision"].as_str(),
            Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
            "the fixture was recorded at the row's pin"
        );
        let cases = recorded["integer_cases"]
            .as_array()
            .expect("the recorded integer cases are a list");
        assert!(
            !cases.is_empty(),
            "the fixture records the spellings this read has to survive"
        );
        for label in ["space-padded", "trailing-nul"] {
            assert!(
                cases
                    .iter()
                    .any(|case| case["label"].as_str() == Some(label)),
                "the sweep lost {label}, the spelling that tells the pinned rule \
                 from Rust's `parse`"
            );
        }
        for case in cases {
            let id = case["label"]
                .as_str()
                .unwrap_or_else(|| panic!("every recorded case carries a label"));
            let spelling = case["spelling"]
                .as_str()
                .unwrap_or_else(|| panic!("{id}: the spelling is text"));
            let answer = &case["answers"]["invariant"];
            let ok = answer["ok"]
                .as_bool()
                .unwrap_or_else(|| panic!("{id}: the recorded answer carries `ok`"));
            // `pending_read` is public, so a spelling the ini cannot carry — a
            // newline, a NUL, a U+0085 — reaches the read as the gate would have
            // stored it rather than as a parse would have mangled it.
            let mut settings = UrlSettings {
                config: UrlConfig {
                    enabled: false,
                    error: String::new(),
                    host: String::new(),
                    http_port: 9000,
                    https_port: 0,
                    total_urls: 0,
                    shard: "OpenSim".to_owned(),
                    user_agent: String::new(),
                },
                host: Some("127.0.0.1".to_owned()),
                pending: Some("127.0.0.1".to_owned()),
                pending_read: Some(spelling.to_owned()),
            };
            let settled = settle_url_host(&mut settings, &FixtureDns).await;
            if ok {
                settled.unwrap_or_else(|error| panic!("{id}: {error}"));
                assert!(settings.config.enabled, "{id}: the gate passed");
                let want = answer["value"]
                    .as_i64()
                    .unwrap_or_else(|| panic!("{id}: the recorded answer carries a value"));
                assert_eq!(
                    i64::from(settings.config.total_urls),
                    want,
                    "{id}: `GetInt` answered {want} for {spelling:?}"
                );
            } else {
                assert!(
                    matches!(
                        settled,
                        Err(RegionConfigError::Value {
                            section: _,
                            key: "max_external_urls_per_simulator",
                            ..
                        })
                    ),
                    "{id}: `GetInt` threw for {spelling:?} with no `catch` around \
                     `Initialise`, so the region does not start; got {settled:?}"
                );
            }
        }
    }

    /// Q370b: every `[SMTP]` case `tools/email-config-oracle` ran the pin's own
    /// `EmailModule.Initialise` over (`EmailModule.cs` 113-214 at Pin10
    /// `7dbaf74dd6`), against the two halves of the same read —
    /// [`email_settings`] for 115-161 and [`settle_email_host`] for 163-213.
    #[tokio::test]
    async fn email_settings_match_the_email_config_oracle() {
        let recorded: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/email-config/observations.json"
        ))
        .expect("the email-config fixture parses");
        assert_eq!(
            recorded["revision"].as_str(),
            Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"),
            "the fixture was recorded at the row's pin"
        );
        assert_eq!(
            recorded["culture"].as_str(),
            Some("en-US"),
            "the fixture records the culture the oracle forced"
        );
        let cases = recorded["cases"].as_array().expect("the cases are a list");
        let mut enabled_cases = 0usize;
        for case in cases {
            let id = case["id"]
                .as_str()
                .unwrap_or_else(|| panic!("every case carries an id"));
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/email-config/cases")
                .join(format!("{id}.ini"));
            let ini = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
            let server = Config::parse(&ini).unwrap_or_else(|error| panic!("{id}: {error}"));
            let mut settings = email_settings(&server);
            settle_email_host(&mut settings, &server, &FixtureDns).await;
            let state = &case["state"];

            // The module the fixture reflects is the row's, and the oracle
            // records no case where `Initialise` threw: every difference below
            // is a return the pin took, not one the harness raised.
            assert_eq!(
                state["moduleName"].as_str(),
                Some("DefaultEmailModule"),
                "{id}: the fixture records the row's module"
            );
            assert!(
                state["thrown"].is_null(),
                "{id}: the pin threw, which this comparison does not cover"
            );

            let enabled = state["enabled"].as_bool().expect("enabled is a bool");
            assert_eq!(
                settings.config.enabled, enabled,
                "{id}: the module is on or off"
            );
            if enabled {
                enabled_cases += 1;
            }

            assert_eq!(
                settings.config.host_name,
                state["hostName"].as_str().expect("hostName"),
                "{id}: host_domain_header_from"
            );
            assert_eq!(
                settings.config.inter_object_host,
                state["interObjectHost"].as_str().expect("interObjectHost"),
                "{id}: internal_object_host"
            );
            assert_eq!(
                settings.check_spec_name,
                state["checkSpecName"].as_bool().expect("checkSpecName"),
                "{id}: m_checkSpecName, computed from the host above"
            );
            assert_eq!(
                settings.config.external_objects,
                state["externalObjects"].as_bool().expect("externalObjects"),
                "{id}: enableEmailToExternalObjects"
            );
            assert_eq!(
                settings.config.smtp,
                state["smtp"].as_bool().expect("smtp"),
                "{id}: enableEmailToSMTP"
            );
            assert_eq!(
                settings.parse_options,
                state["parseOptions"].as_str().expect("parseOptions") == "strict",
                "{id}: the parse options were installed (140-143)"
            );
            assert_eq!(
                settings.smtp_server_hostname.as_deref(),
                state["serverHostname"].as_str(),
                "{id}: SMTP_SERVER_HOSTNAME, null where the key is absent"
            );

            same_number(
                f64::from(settings.transport.port),
                recorded_number(state, "serverPort", id),
                "SMTP_SERVER_PORT",
                id,
            );
            assert_eq!(
                matches!(settings.transport.tls, Tls::StartTls),
                state["serverTls"].as_bool().expect("serverTls"),
                "{id}: SMTP_SERVER_TLS"
            );

            // The pin's `SMTP_MAIL_FROM` is the parsed mailbox or null, and a
            // sender MimeKit's strict parser refuses leaves it null and returns
            // (168-171); [`crate::email::mailbox_strict`] is that parse.
            let parsed = settings
                .config
                .smtp_from
                .as_deref()
                .and_then(crate::email::mailbox_strict);
            assert_eq!(
                parsed.as_ref().map(|mailbox| mailbox.text.as_str()),
                state["from"].as_str(),
                "{id}: MailboxAddress.ToString()"
            );
            assert_eq!(
                parsed.as_ref().map(|mailbox| mailbox.address.as_str()),
                state["fromAddress"].as_str(),
                "{id}: MailboxAddress.Address"
            );
            // `SMTP_SERVER_LOGIN` is null in the pin's field when the key is
            // absent and the stored text when it is not; MailKit reads it only
            // through `IsNullOrEmpty` (497), so an absent key and an empty one
            // are one answer to the transport and the two agree on every case
            // the fixture records.
            assert_eq!(
                Some(settings.transport.login.as_str()).filter(|text| !text.is_empty()),
                state["login"].as_str(),
                "{id}: SMTP_SERVER_LOGIN"
            );
            assert_eq!(
                settings.password_set,
                state["passwordSet"].as_bool().expect("passwordSet"),
                "{id}: whether SMTP_SERVER_PASSWORD was set at all"
            );

            for field in [
                "maxEmailSize",
                "maxQueue",
                "queueTimeout",
                "ownerPerHour",
                "primPerHour",
                "smtpMailsPerDay",
                "smtpAddrPerHour",
            ] {
                same_number(
                    got_number(&settings.config, field),
                    recorded_number(state, field, id),
                    field,
                    id,
                );
            }
            // The four rates are the caps over their denominators, and
            // `smtpAddrRate` is the *prim* cap over 3600 (153) — the pin's own
            // file records that.
            same_number(
                f64::from(settings.config.owner_per_hour) / 3600.0,
                recorded_number(state, "ownerRate", id),
                "m_MailsFromOwnerRate",
                id,
            );
            same_number(
                f64::from(settings.config.prim_per_hour) / 3600.0,
                recorded_number(state, "primRate", id),
                "m_MailsToPrimAddressRate",
                id,
            );
            same_number(
                f64::from(settings.config.smtp_per_day) / 86400.0,
                recorded_number(state, "smtpRate", id),
                "m_SMTP_MailsRate",
                id,
            );
            same_number(
                f64::from(settings.config.smtp_addr_rate_per_hour) / 3600.0,
                recorded_number(state, "smtpAddrRate", id),
                "m_MailsToSMTPAddressRate",
                id,
            );

            let mask = state["sslPolicyMask"].as_i64();
            assert_eq!(
                settings.ssl_policy_mask.map(i64::from),
                mask,
                "{id}: m_SMTP_SslPolicyErrorsMask, null where the block never ran"
            );

            // 205-213 runs only on the path that enables the module, so a case
            // the fixture records as disabled carries the field initials behind
            // it: the count 0 and both expiries 0. Ferroan builds no module for
            // a disabled case at all — the pin's `AddRegion` returns before
            // `RegisterModuleInterface` (216-219), which is the missing-module
            // answer `llEmail` already gives — so those three are witnessed by
            // `enabled` above and, for the cases that are on, by the module
            // below.
            if enabled {
                let module = crate::email::EmailModule::new(settings.config.clone())
                    .unwrap_or_else(|| panic!("{id}: the module builds"));
                assert!(module.enabled(), "{id}: the module is enabled");
                assert_eq!(
                    module.max_email_size(),
                    settings.config.max_email_size,
                    "{id}: the clamped size is the module's"
                );
                same_number(
                    f64::from_bits(module.smtp_bits()),
                    recorded_number(state, "smtpCountAtStart", id),
                    "m_SMTPCount",
                    id,
                );
                same_number(
                    settings.config.queue_timeout,
                    recorded_number(state, "queueExpiryAfter", id),
                    "m_nextQueuesExpire - m_SMTPLastTime",
                    id,
                );
                same_number(
                    3600.0,
                    recorded_number(state, "throttleExpiryAfter", id),
                    "m_nextOwnerThrottlesExpire - m_SMTPLastTime",
                    id,
                );
            } else {
                for field in [
                    "smtpCountAtStart",
                    "queueExpiryAfter",
                    "throttleExpiryAfter",
                ] {
                    same_number(0.0, recorded_number(state, field, id), field, id);
                }
            }

            let got_logs: Vec<String> = settings.logs.iter().map(|log| log.line()).collect();
            let want_logs: Vec<&str> = state["logs"]
                .as_array()
                .unwrap_or_else(|| panic!("{id}: the recorded logs are a list"))
                .iter()
                .map(|log| {
                    log.as_str()
                        .unwrap_or_else(|| panic!("{id}: a log line is text"))
                })
                .collect();
            assert_eq!(got_logs, want_logs, "{id}: the lines Initialise wrote");
        }
        assert!(
            enabled_cases > 0 && enabled_cases < cases.len(),
            "the fixture carries cases the module is on for and cases it is off for, \
             and both were compared"
        );
    }

    /// The seven caps and sizes a case records, read out of the settings the
    /// same way for every one so a field added to `EmailConfig` without a case
    /// for it fails here rather than going unwitnessed.
    fn got_number(config: &crate::email::EmailConfig, field: &str) -> f64 {
        match field {
            "maxEmailSize" => f64::from(config.max_email_size),
            "maxQueue" => f64::from(config.max_queue),
            "queueTimeout" => config.queue_timeout,
            "ownerPerHour" => f64::from(config.owner_per_hour),
            "primPerHour" => f64::from(config.prim_per_hour),
            "smtpMailsPerDay" => f64::from(config.smtp_per_day),
            "smtpAddrPerHour" => f64::from(config.smtp_addr_per_hour),
            other => panic!("the fixture records no {other} cap"),
        }
    }

    /// One `[Messaging]` section's worth of configuration, read the way the
    /// region reads it. An empty `messaging` leaves the section out entirely.
    fn region_from(messaging: &str) -> RegionConfig {
        let mut text = String::from(
            "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
             [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
             [Map]\nGenerateMaptiles=false\n",
        );
        if !messaging.is_empty() {
            text.push_str("[Messaging]\n");
            text.push_str(messaging);
            text.push('\n');
        }
        RegionConfig::from_configs(&Config::parse(&text).unwrap(), &regions())
            .expect("a configuration the pin reads")
    }

    /// The `[Messaging]` half of [`region_from`].
    fn messaging_from(messaging: &str) -> Messaging {
        region_from(messaging).messaging
    }

    /// `MessageTransferModule.Initialise` (70-88 at Pin10 `7dbaf74dd6`). The
    /// module's `m_Enabled` starts **false** (50), so the section absent is the
    /// one case that reaches 85 without a key: `if (cnf != null)` at 75 is
    /// skipped and the log line and the flag both run. A section present takes
    /// `GetString`'s default for `MessageTransferModule` (77), which is the same
    /// name, and so reads `MessageKey` at 82; a section naming another handler
    /// returns at 79 before either, and the key stays at its field initial of
    /// `string.Empty` (51) even when the file carries one.
    #[test]
    fn the_messaging_section_gates_the_module_and_only_then_reads_the_key() {
        let read = messaging_from;
        // The shipped region: no `[Messaging]` section at all, so the module is
        // on and holds no key, which is what makes 253-264's guard not run.
        // `lure_subscriber` is the one field the absent section turns off: the
        // second and third cases below carry it on.
        assert_eq!(
            read(""),
            Messaging {
                enabled: true,
                message_key: String::new(),
                text_subscriber: true,
                inventory_subscriber: true,
                lure_subscriber: false,
            }
        );
        // The section present and empty: 77's default passes and 82 reads an
        // absent key as `string.Empty`, so this is the same shape as no section
        // at all and not the shape a disabled module has — on every field but
        // `lure_subscriber`, which `LureModule.Initialise` 48-58 reaches only
        // from inside a section and whose flag starts false (46). An empty
        // `[Messaging]` section therefore moves lures and no section does not,
        // and that difference is the pin's and not a fold made here.
        let empty_section = read("\n");
        assert_eq!(
            empty_section,
            Messaging {
                enabled: true,
                message_key: String::new(),
                text_subscriber: true,
                inventory_subscriber: true,
                lure_subscriber: true,
            }
        );
        let no_section = read("");
        assert!(!no_section.lure_subscriber && empty_section.lure_subscriber);
        assert_eq!(
            (
                no_section.enabled,
                no_section.text_subscriber,
                no_section.inventory_subscriber,
                no_section.message_key == empty_section.message_key,
            ),
            (
                empty_section.enabled,
                empty_section.text_subscriber,
                empty_section.inventory_subscriber,
                true,
            )
        );
        // The key absent and the name at its default: enabled, and no key.
        assert_eq!(
            read("MessageTransferModule=MessageTransferModule\n"),
            Messaging {
                enabled: true,
                message_key: String::new(),
                text_subscriber: true,
                inventory_subscriber: true,
                lure_subscriber: true,
            }
        );
        // Both keys: the shape a grid that checks its regions sends.
        assert_eq!(
            read("MessageTransferModule=MessageTransferModule\nMessageKey=secret\n"),
            Messaging {
                enabled: true,
                message_key: "secret".to_owned(),
                text_subscriber: true,
                inventory_subscriber: true,
                lure_subscriber: true,
            }
        );
        // A section naming another handler: 79 returns before 82, so the module
        // is off and a key the file carries is not read. The two subscribers Q907
        // adds fold with `enabled`, so both go off through it and not through
        // keys this section does not carry.
        assert_eq!(
            read("MessageTransferModule=OtherTransferModule\nMessageKey=secret\n"),
            Messaging {
                enabled: false,
                message_key: String::new(),
                text_subscriber: false,
                inventory_subscriber: false,
                lure_subscriber: false,
            }
        );
    }

    /// Q944's first-pass review, finding 4: `[Messaging] MessageTransferModule`
    /// is the one key that selects the hypergrid transfer module, and nothing in
    /// the crate read it, so a region configured for a grid outside the one it
    /// serves took a route the pin would not have registered and no test could
    /// see the difference.
    ///
    /// The two readers take the one key and answer independently
    /// ([`hypergrid_transfer`]), and the pin's two `Initialise`s agree about every
    /// shape the key can take. `MessageTransferModule.Initialise` 70-88 leaves the
    /// plain module enabled when the section is absent — its `cnf != null` at 75
    /// is skipped — and disables it on any value that is not its own name.
    /// `HGMessageTransferModule.Initialise` 65-77 guards on `cnf != null && value
    /// != Name` and so disables that one on any value that is not
    /// `HGMessageTransferModule` (`Name` 115-118), which leaves it enabled under
    /// the same absent section. The last column is the pin's own answer to "does
    /// the scene hold an `IMessageTransferModule`" (`AddRegion`,
    /// `MessageTransferModule.cs` 90-101 and `HGMessageTransferModule.cs` 79-88),
    /// and it is the disjunction of the two readers — which is the question
    /// `startup.rs` gates the outbound route on, so a key naming neither module
    /// builds no route and sends nothing.
    #[test]
    fn the_transfer_module_key_selects_the_plain_module_or_the_hypergrid_one() {
        // (the section's text, `Messaging::enabled`, `hypergrid_transfer`, the pin
        // registers a transfer module).
        let shapes = [
            // The shipped region: no section at all, so both modules are enabled
            // at the pin and the plain one is the one Ferroan reads.
            ("", true, false, true),
            // The section present and empty: 77's default passes for the plain
            // module and is not `HGMessageTransferModule`'s `Name`, so this is the
            // same shape as no section for one reader and not for the other.
            ("\n", true, false, true),
            (
                "MessageTransferModule=MessageTransferModule\n",
                true,
                false,
                true,
            ),
            // The hypergrid shape: the plain module returns at 79 and the HG one
            // finds its own name, so a region on another grid sends through the
            // route with `hypergrid` set and stores nothing for a local recipient.
            (
                "MessageTransferModule=HGMessageTransferModule\n",
                false,
                true,
                true,
            ),
            // A handler of the grid's own: neither module is enabled, the scene
            // holds no transfer module, and the region must send nothing.
            (
                "MessageTransferModule=OtherTransferModule\n",
                false,
                false,
                false,
            ),
            // The key written empty. `GetString` returns `""` and not its default,
            // so both guards fail and this reads like the shape above and not like
            // the section being absent.
            ("MessageTransferModule=\n", false, false, false),
            // The name misspelt by case: `Config::get` is case-sensitive and so is
            // the pin's `!=`, and neither module is enabled.
            (
                "MessageTransferModule=hgmsgtransfermodule\n",
                false,
                false,
                false,
            ),
        ];
        for (messaging, enabled, hypergrid, registers) in shapes {
            let region = region_from(messaging);
            assert_eq!(
                region.messaging.enabled, enabled,
                "{messaging:?}: [Messaging] MessageTransferModule names {enabled:?} for the plain module"
            );
            assert_eq!(
                region.hypergrid_transfer, hypergrid,
                "{messaging:?}: [Messaging] MessageTransferModule names {hypergrid:?} for the hypergrid module"
            );
            assert_eq!(
                enabled || hypergrid,
                registers,
                "{messaging:?}: the pin's scene holds a transfer module exactly when one of the two readers is on"
            );
        }
    }

    /// `InstantMessageModule.Initialise` (54-64 at Pin10 `7dbaf74dd6`) reads its
    /// **own** key of the same section, and the two choices are independent in
    /// both directions. Its `m_enabled` starts false (46), so the section absent
    /// is the case that reaches 63 without a key; a section present takes
    /// `GetString`'s default (58-59), which is the same name.
    ///
    /// The folded `text_subscriber` is what the handler runs on, because
    /// `RegionLoaded` 81-96 drops the subscription when the scene holds no
    /// `IMessageTransferModule` — which only an enabled transfer module
    /// registered — so the fourth case below is off through the fold and not
    /// through its own key.
    #[test]
    fn the_text_subscriber_gate_is_read_on_its_own_key_and_folded_with_the_transfer_one() {
        // Neither key: both modules on, the subscriber subscribed.
        assert!(messaging_from("\n").text_subscriber);
        // The text module's own key naming another handler: 60 returns, so the
        // transfer module still registers its name and answers the caller while
        // the subscriber that would send a packet is not subscribed.
        assert_eq!(
            messaging_from("InstantMessageModule=OtherInstantMessageModule\n"),
            Messaging {
                enabled: true,
                message_key: String::new(),
                text_subscriber: false,
                inventory_subscriber: true,
                lure_subscriber: true,
            }
        );
        // The key at its default beside a transfer key: the same shape as above
        // and not the one a disabled transfer module has.
        assert!(
            messaging_from("MessageTransferModule=MessageTransferModule\nInstantMessageModule=InstantMessageModule\n")
                .text_subscriber
        );
        // The transfer module off: its `AddRegion` 90-101 registers no module
        // interface, so `InstantMessageModule.RegionLoaded` 82-95 finds none,
        // logs "No message transfer module, IM will not work!" and unsubscribes
        // even though its own key passed.
        assert!(!messaging_from("MessageTransferModule=OtherTransferModule\nInstantMessageModule=InstantMessageModule\n").text_subscriber);
        // Both off.
        assert!(
            !messaging_from("MessageTransferModule=Other\nInstantMessageModule=Other\n")
                .text_subscriber
        );
        // A key the text module reads does not reach the transfer module's key:
        // `MessageKey` is read only inside the branch that leaves the transfer
        // module enabled (82), and the text module reads neither.
        assert_eq!(
            messaging_from("InstantMessageModule=InstantMessageModule\nMessageKey=secret\n")
                .message_key,
            "secret"
        );
        assert_eq!(
            messaging_from("MessageTransferModule=Other\nMessageKey=secret\n").message_key,
            String::new()
        );
    }

    /// The two gates Q907 adds, read on their own keys and folded the same way.
    ///
    /// `InventoryTransferModule.Initialise` (52-66 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) is the mirror of the text
    /// module's: its flag starts **true** (48), so the section absent and the
    /// section present with no key both leave the arm subscribed and only a key
    /// naming another handler turns it off at 62. `LureModule.Initialise` (48-58)
    /// is the mirror of `MessageTransferModule`'s: its flag starts **false** (46),
    /// so only a section that is present and names `LureModule` — or leaves the
    /// key to `GetString`'s default, which is that name — turns it on.
    ///
    /// Each is folded with [`Messaging::enabled`] by its own `RegionLoaded`
    /// (81-96 and 74-95), which asks the scene for an `IMessageTransferModule`
    /// and unsubscribes when the answer is null, so the last case below is off
    /// through the fold and not through either arm's own key.
    #[test]
    fn the_inventory_and_lure_gates_are_read_on_their_own_keys() {
        // No section: the inventory arm is on by its field initial and the lure
        // arm is off, which is the shipped region's shape.
        let shipped = messaging_from("");
        assert!(shipped.inventory_subscriber && !shipped.lure_subscriber);
        // A section present with neither key: the inventory arm still on, and the
        // lure arm on too, because `Initialise` 48-52 runs only inside a section.
        let empty = messaging_from("\n");
        assert!(empty.inventory_subscriber && empty.lure_subscriber);
        // The inventory module's own key naming another handler: 62 returns, so
        // `AddRegion` 68-79 adds no scene and makes no subscription, while the
        // transfer module keeps its name and the text and lure arms stay on.
        assert_eq!(
            messaging_from("InventoryTransferModule=OtherInventoryModule\n"),
            Messaging {
                enabled: true,
                message_key: String::new(),
                text_subscriber: true,
                inventory_subscriber: false,
                lure_subscriber: true,
            }
        );
        // The inventory key written at its own default beside the text module's
        // key naming another handler: `InventoryTransferModule.Initialise`
        // 58-60 passes at the default name and the arm stays on, while the text
        // arm is the one that goes off. This is the direction offers on with text
        // off; the other, offers off with text on, is the whole-`Messaging` case
        // above.
        let offers_on_text_off = messaging_from(
            "InventoryTransferModule=InventoryTransferModule\nInstantMessageModule=Other\n",
        );
        assert!(offers_on_text_off.inventory_subscriber && !offers_on_text_off.text_subscriber);
        // The lure module's own key naming another handler: 52's comparison fails
        // and the flag stays false, so no invitation arrives while offers and text
        // both do.
        assert_eq!(
            messaging_from("LureModule=OtherLureModule\n"),
            Messaging {
                enabled: true,
                message_key: String::new(),
                text_subscriber: true,
                inventory_subscriber: true,
                lure_subscriber: false,
            }
        );
        // The transfer module off folds all three subscribers off, each through
        // its own `RegionLoaded`, and the lure module through `lure_module_enabled`
        // reading the same key.
        let no_transfer = messaging_from("MessageTransferModule=OtherTransferModule\n");
        assert!(!no_transfer.inventory_subscriber && !no_transfer.lure_subscriber);
        assert!(!no_transfer.text_subscriber);
    }
}
