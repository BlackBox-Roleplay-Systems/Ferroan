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
//   Source/OpenSim.ApplicationPlugins.RemoteController/RemoteAdminPlugin.cs
//   Source/OpenSim.Framework.Servers.HttpServer/BaseHttpServer.cs
//   Source/OpenSim.Framework.Servers/MainServer.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The remote-admin XML-RPC listener, its auth (P5.74, Q688) and the method
//! bodies the inventory below names.
//!
//! Everything here follows `RemoteAdminPlugin.cs` at Pin10 `7dbaf74dd6`: the
//! configuration read (91–121 and 170), the name table (124–167 and 177), the
//! registration branches (176–194), the request dispatch
//! (`BaseHttpServer.HandleXmlRpcRequests` 1133–1287) and the auth
//! (`InvokeXmlRpcMethod` 215–242, `FailIfRemoteAdminNotAllowed` 244–259,
//! `CheckStringParameters` 2431–2446). The recordings are
//! `fixtures/remote-admin/`, written by `tools/remote-admin-oracle` from the
//! pinned C#: `auth.json` runs the plugin's own `InvokeXmlRpcMethod`,
//! `http.json` runs the pinned `BaseHttpServer` and posts to it, `methods.json`
//! is the two-way cross-read of the name table, `ini.json` is the pin's own
//! Nini answering for the shipped file, `messages.json` (Q691) seats
//! presences on three real pinned scenes and runs the same
//! `InvokeXmlRpcMethod` over the five P5.75b bodies, and `reset-land.json`
//! runs the pin's own `XmlRpcResetLand` body over its three-parcel world,
//! recording the reply, the log lines, every kept `LandData` field and the
//! two parsers' probe spellings (P5.76b, Q696), and `user-exists.json` runs
//! the pin's own `XmlRpcUserExistsMethod` over a stubbed account and grid user
//! service, recording the reply, the log lines and the `Login` cell each case's
//! row carries (P5.76a1, Q694a).
//!
//! # What this module carries
//!
//! The listener's own auth and the bodies named below.
//! `admin_create_region` is P5.75's (Q689), ported in
//! [`crate::create_region`], and the listener runs it when a
//! [`crate::create_region::CreateContext`] is attached; `admin_alert_user`,
//! `admin_broadcast`, `admin_dialog`, `admin_get_opensim_version` and
//! `admin_get_agent_count` are P5.75b's (Q691, `RemoteAdminPlugin.cs`
//! 401–481 and 2365–2400); `admin_get_agents` and `admin_teleport_agent` are
//! P5.76's (Q693, 2145–2263); `admin_reset_land` is P5.76b's (Q696), which
//! [`RemoteAdmin::reset_land`] ports; `admin_delete_region`,
//! `admin_close_region`, `admin_modify_region` and `admin_region_query` are
//! P5.75a's (Q690), each body citing its own `RemoteAdminPlugin.cs` range;
//! `admin_exists_user` is P5.76a1's (Q694a), which [`RemoteAdmin::user_exists`]
//! ports over the two region clients this surface already had;
//! `admin_shutdown` and `admin_restart` are P5.75c's (Q692), which schedule one
//! pending end through [`crate::region_lifecycle`] and take no request lock; and
//! `admin_load_heightmap`, `admin_save_heightmap`, `admin_load_xml` and
//! `admin_save_xml` are P5.77a's (Q734), which [`RemoteAdmin::load_heightmap`],
//! [`RemoteAdmin::save_heightmap`], [`RemoteAdmin::load_xml`] and
//! [`RemoteAdmin::save_xml`] port over [`crate::terrain_formats`],
//! [`crate::admin_fetch`] and the frame's four admin doors. Every other name in
//! [`METHOD_NAMES`] belongs to a later row: P5.76a2 to a5 manage the rest of
//! the users, P5.77 loads and saves an OAR, and P5.77b reads the access list
//! and runs a console command. A registered name whose body has not landed
//! answers what the pin answers when a method throws —
//! `InvokeXmlRpcMethod`'s catch at 232–239, so `success` false and a
//! message. The message is Ferroan's own and is recorded in
//! [docs/found/Q688.md](../../../docs/found/Q688.md); the shape is the
//! pin's. [docs/found/Q691.md](../../../docs/found/Q691.md) records the
//! version text Ferroan answers and the readings the five bodies made.
//!
//! # The bind policy
//!
//! Section 5 item 4 of [the Phase 5 region
//! plan](../../../docs/plans/PHASE5-REGION-FEATURES.md) was accepted on
//! 10 December 2026 and recorded as [D179](../../../docs/DECISIONS.md): stay off
//! unless `enabled` is true, and refuse to bind while the password is empty or
//! still the shipped word. The last clause is a
//! departure from the pin, which binds and then accepts any non-empty password
//! when none is configured (TB226, recorded in `auth.json` under "no password is
//! configured"). The shipped `RegionServerDefaults.ini` sets
//! `access_password = unknown` (1893), so [`SHIPPED_PASSWORD`] is the word that
//! trips it, and the shipped file's `enabled = false` (1883) already leaves the
//! listener off.
//!
//! # Member order
//!
//! A reply's struct members go out in ordinal key order. A `Hashtable` of
//! strings enumerates in a per-process order because .NET randomises string
//! hashes, so the pin's own member order is not reproducible between runs;
//! `tools/login-oracle` sorts for the same reason and `auth.json` records the
//! sorted order.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
#[cfg(test)]
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::Router;
use axum::body::Body;
use axum::body::HttpBody;
use axum::extract::State;
use axum::extract::connect_info::ConnectInfo;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use base64::Engine;
use flate2::bufread::GzDecoder;
use std::future::poll_fn;
use std::io::{BufRead, Read};
use std::pin::Pin;
use std::time::{Duration, Instant};

use ferroan_diag::{
    self, Kind, REMOTE_ADMIN_ACCOUNT_CACHE_ENTRIES, REMOTE_ADMIN_ALERT_COUNT,
    REMOTE_ADMIN_REFUSED_BODY_DRAIN, REMOTE_ADMIN_REQUEST_BODY, REMOTE_ADMIN_SCENE_XML_BYTES,
    drop_bound,
};
use ferroan_http::xmlrpc::XmlValue;
use ferroan_llsd::xml::{self, Element};
use ferroan_scene::{
    HeightmapInstall, HeightmapInstallRefusal, PresenceRow, SceneXmlFormat, SceneXmlLoadRefusal,
    ServerTeleport, TerrainError, TerrainFrame, terrain_formats,
};
use uuid::Uuid;

use crate::admin_fetch;
use crate::config::RemoteAdminSettings;
use crate::region_info_write::parse_double_en_us;
use crate::xmlrpc::{construct_uuid_option, try_parse_uuid};

/// `XmlRpcAlertUserMethod` (401–432), registered as `admin_alert_user` (124).
const ADMIN_ALERT_USER: &str = "admin_alert_user";
/// `XmlRpcAlertMethod` (434–456), registered as `admin_broadcast` (125).
const ADMIN_BROADCAST: &str = "admin_broadcast";
/// `XmlRpcDialogMethod` (458–481), registered as `admin_dialog` (132).
const ADMIN_DIALOG: &str = "admin_dialog";
/// `XmlRpcLoadHeightmapMethod` (483–519), registered as
/// `admin_load_heightmap` (134). P5.77a (Q734).
const ADMIN_LOAD_HEIGHTMAP: &str = "admin_load_heightmap";
/// `XmlRpcSaveHeightmapMethod` (521–556), registered as
/// `admin_save_heightmap` (135). P5.77a (Q734).
const ADMIN_SAVE_HEIGHTMAP: &str = "admin_save_heightmap";
/// `XmlRpcResetLand` (2265–2309), registered as `admin_reset_land` (137).
const ADMIN_RESET_LAND: &str = "admin_reset_land";
/// `XmlRpcGetOpenSimVersion` (2365–2375), registered as
/// `admin_get_opensim_version` (166).
const ADMIN_GET_OPENSIM_VERSION: &str = "admin_get_opensim_version";
/// `XmlRpcGetAgentCount` (2377–2400), registered as
/// `admin_get_agent_count` (167).
const ADMIN_GET_AGENT_COUNT: &str = "admin_get_agent_count";
/// `XmlRpcGetAgentsMethod` (2145–2208), registered as `admin_get_agents` (140).
const ADMIN_GET_AGENTS: &str = "admin_get_agents";
/// `XmlRpcTeleportAgentMethod` (2210–2263), registered as
/// `admin_teleport_agent` (141).
const ADMIN_TELEPORT_AGENT: &str = "admin_teleport_agent";
/// `XmlRpcDeleteRegionMethod` (967–990), registered as
/// `admin_delete_region` (127).
const ADMIN_DELETE_REGION: &str = "admin_delete_region";
/// `XmlRpcCloseRegionMethod` (1020–1044), registered as
/// `admin_close_region` (128).
const ADMIN_CLOSE_REGION: &str = "admin_close_region";
/// `XmlRpcModifyRegionMethod` (1078–1125), registered as
/// `admin_modify_region` (129).
const ADMIN_MODIFY_REGION: &str = "admin_modify_region";
/// `XmlRpcRegionQueryMethod` (1934–1961), registered as
/// `admin_region_query` (130).
const ADMIN_REGION_QUERY: &str = "admin_region_query";
/// `XmlRpcCreateUserMethod` (1165–1230), registered as `admin_create_user`
/// (144). P5.76a3 (Q694c), the second of the five user bodies; both this and
/// [`ADMIN_CREATE_USER_EMAIL`] reach the one method, ported in
/// [`crate::create_user`].
const ADMIN_CREATE_USER: &str = "admin_create_user";
/// `XmlRpcCreateUserMethod` (1165–1230), registered as
/// `admin_create_user_email` (145); the email variant of [`ADMIN_CREATE_USER`].
const ADMIN_CREATE_USER_EMAIL: &str = "admin_create_user_email";
/// `XmlRpcUserExistsMethod` (1264–1301), registered as `admin_exists_user`
/// (146). P5.76a1 (Q694a), the first of the five user bodies.
const ADMIN_EXISTS_USER: &str = "admin_exists_user";
/// `XmlRpcUpdateUserAccountMethod` (1345–1459), registered as
/// `admin_update_user` (147). P5.76a4 (Q694d), ported in [`crate::update_user`].
const ADMIN_UPDATE_USER: &str = "admin_update_user";
/// `XmlRpcShutdownMethod` (558–625), registered as `admin_shutdown` (131).
/// P5.75c (Q692).
const ADMIN_SHUTDOWN: &str = "admin_shutdown";
/// `XmlRpcRestartMethod` (261–399), registered as `admin_restart` (133).
/// P5.75c (Q692).
const ADMIN_RESTART: &str = "admin_restart";
/// `XmlRpcLoadXMLMethod` (1829–1881), registered as `admin_load_xml` (151).
/// P5.77a (Q734).
const ADMIN_LOAD_XML: &str = "admin_load_xml";
/// `XmlRpcSaveXMLMethod` (1883–1932), registered as `admin_save_xml` (152).
/// P5.77a (Q734).
const ADMIN_SAVE_XML: &str = "admin_save_xml";
/// `XmlRpcAccessListClear` (1977–1997), registered as `admin_acl_clear` (157).
/// P5.77b (Q698).
const ADMIN_ACL_CLEAR: &str = "admin_acl_clear";
/// `XmlRpcAccessListAdd` (1999–2046), registered as `admin_acl_add` (158).
/// P5.77b (Q698).
const ADMIN_ACL_ADD: &str = "admin_acl_add";
/// `XmlRpcAccessListRemove` (2048–2096), registered as `admin_acl_remove` (159).
/// P5.77b (Q698).
const ADMIN_ACL_REMOVE: &str = "admin_acl_remove";
/// `XmlRpcAccessListList` (2098–2127), registered as `admin_acl_list` (160).
/// P5.77b (Q698).
const ADMIN_ACL_LIST: &str = "admin_acl_list";
/// `XmlRpcEstateReload` (2129–2143), registered as `admin_estate_reload` (161).
/// P5.77b (Q698).
const ADMIN_ESTATE_RELOAD: &str = "admin_estate_reload";
/// `XmlRpcRefreshSearch` (2310–2334), registered as `admin_refresh_search`
/// (164). P5.77b (Q698) registers it with the answer this build gives; the
/// search module itself is Phase 6.
const ADMIN_REFRESH_SEARCH: &str = "admin_refresh_search";
/// `XmlRpcRefreshMap` (2336–2363), registered as `admin_refresh_map` (165).
/// P5.77b (Q698).
const ADMIN_REFRESH_MAP: &str = "admin_refresh_map";

/// `Constants.TeleportFlags.ViaLocation` (`Constants.cs` 122, `1 << 4`), the
/// flag `XmlRpcTeleportAgentMethod` passes at 2258.
const TELEPORT_FLAG_VIA_LOCATION: u32 = 1 << 4;

/// The null-reference text the pin's runtime throws (224 and 2222), which
/// `auth.json` already records for a `<nil/>` first parameter. A `.ToString()`
/// on a null value throws the same text, so the name pair at 2222–2223 reaches
/// it through [`dotnet_to_string`].
const NULL_REFERENCE: &str = "Object reference not set to an instance of an object.";

/// Ferroan's own whole-document bound on an admin XML load:
/// `remote-admin.scene-xml-bytes`
/// ([docs/limits/remote-admin.scene-xml-bytes.md](../../../docs/limits/remote-admin.scene-xml-bytes.md)).
/// The pin parses the whole document with no bound (`SceneXmlLoader.cs`
/// `LoadPrimsFromXml` 44–80 and `LoadPrimsFromXml2` 235–240), so the bound is
/// charged here before the frame parses a node, on the file and the URL
/// source alike. The value is the repository's other whole-scene XML charge,
/// `oar.object-xml-bytes`, imported from `ferroan-scene` so the two cannot
/// drift; `docs/found/Q734.md` records the bound as Ferroan's own.
const MAX_SCENE_XML_BYTES: usize = ferroan_scene::MAX_OAR_OBJECT_XML_BYTES;

/// `IndexOutOfRangeException`'s text on the runtime the oracle builds the pin
/// with, which `XmlRpcAccessListAdd` 2021 and `XmlRpcAccessListRemove` 2071
/// throw for a user name `Split()` leaves one word: `parts[1]` on an array of
/// one. The text is the runtime's and not the pin's, so it moves with the pin's
/// target framework and `acl.json` carries it rather than this constant being
/// the only place it is written down.
const INDEX_OUT_OF_RANGE: &str = "Index was outside the bounds of the array.";
/// The region the P5.75b and P5.76 method bodies read (Q691, Q693).
///
/// The pin reaches its scene through `m_application.SceneManager`
/// (`GetSceneFromRegionParams` 2475–2505, and the root-presence lookup
/// `SceneManager.cs` 469–481 and the scene walk 454–467 behind the alert,
/// broadcast and dialog bodies). A Ferroan region process hosts one scene, so
/// the identity resolves the region-parameter lookup and the frame behind it
/// holds the presences the three walks, the single-agent lookup, the agent list
/// and the teleport's two root lookups reach.
#[derive(Clone)]
pub struct AdminRegion {
    /// `Scene.RegionInfo.RegionID` — `[RegionInfo] id`, which
    /// `GetSceneFromRegionParams` compares against the parsed `region_id`
    /// (2482–2483).
    pub id: Uuid,
    /// `Scene.Name` — the configured region name, which the same helper
    /// compares against a `region_name` (2492), and which
    /// `XmlRpcGetAgentsMethod` reports at 2164 and
    /// `Scene.RequestTeleportLocation` 5403 compares the destination against.
    pub name: String,
    /// The frame that holds the presences, or `None` before the scene loaded.
    /// `None` is the pin's "no scene matches" case for every lookup: the pin's
    /// manager holds loaded scenes only, so a region whose frame is not there
    /// answers the not-found text, and the presence walks reach nobody.
    pub frame: Option<Arc<TerrainFrame>>,
    /// The region's runtime stop, which Q805 built and Q690 stores, as
    /// `docs/found/Q805.md` leaves the ownership. A listener a test built
    /// without one answers [`STOP_NOT_ATTACHED`] from the two destructive
    /// bodies; `serve` attaches the region's stop before the listener serves.
    pub stop: Arc<StopSlot>,
}

/// Ferroan's own message for a region with no runtime stop attached, carried
/// through the pin's catch at 232–239. Every production listener has one
/// attached before it serves, and the pin has no state this answers.
const STOP_NOT_ATTACHED: &str = "the region has no runtime stop attached";

/// `XmlRpcShutdownMethod` 568: `int timeout = 2000;`, the wait a shutdown takes
/// when the request does not name one. It is **not** 578's divisor, which is 1000:
/// the two sit four lines apart in one body, and reading the wait as that divisor
/// announced half the seconds a delayed shutdown told every avatar about.
const SHUTDOWN_WAIT_MS: i32 = 2_000;

/// 583: the message the pin announces when the request does not ask for the
/// delayed branch, and the one a delayed request without a `milliseconds` member
/// announces too, because 571–573's chain fails as a whole.
const SHUTDOWN_NOW: &str = "Region is going down now.";

/// `XmlRpcRestartMethod` 294: `int timeout = 30;`, the wait a restart takes when
/// the request names neither `alerts` nor `milliseconds`.
const RESTART_WAIT_SECONDS: i32 = 30;

/// [`remote-admin.alert-count`](../../../docs/limits/remote-admin.alert-count.md):
/// the entries one request's `alerts` member may hold. The pin puts no bound here
/// — 299 splits and 310 sums whatever the body bound admitted — so this is
/// Ferroan's own, and it bites before any entry is converted.
const ALERT_COUNT_LIMIT: u64 = 64;

/// Ferroan's own message for a list [`ALERT_COUNT_LIMIT`] long, carried through
/// the catch at 232–239 the way [`STOP_NOT_ATTACHED`] is. The pin has no face
/// this answers: it sums the list and schedules.
const ALERT_COUNT_EXCEEDED: &str = "the request names too many alert entries";

/// Ferroan's own message for a delay the request named as a negative number,
/// carried through the catch at 232–239 the way [`STOP_NOT_ATTACHED`] is.
///
/// The pin answers both faces with an unhandled exception from the runtime
/// rather than with a bound of its own: `XmlRpcShutdownMethod` 614 hands a
/// negative `timeout` to `new System.Timers.Timer(timeout)`, and
/// `RestartModule.ScheduleRestart` 144's `while (seconds > 0)` builds an empty
/// list for a negative countdown so that 166's `m_Alerts[0]` indexes past its
/// end. Neither message is Ferroan's to repeat — it is the runtime's, it names a
/// parameter of a type Ferroan does not hold, and the second belongs to a module
/// this port does not have — so the body refuses with a text of its own and the
/// two agree on the shape that matters: `success` false, `accepted` true, and no
/// action scheduled.
///
/// The refusal carries no limit id, and [`STOP_NOT_ATTACHED`] is the precedent:
/// a sign is not a size. [`ferroan_diag::refuse`] takes an unsigned `observed`,
/// so the value that crossed would have to be reported as its magnitude beside a
/// `configured` of zero, which reads as a bound the request did not cross. The
/// delay's ceiling is a size and does carry one,
/// [`region.end-delay`](../../../docs/limits/region.end-delay.md), and its row
/// records this half and the reason.
const DELAY_NEGATIVE: &str = "the requested delay is negative";

/// Ferroan's own message for a delayed shutdown that named a zero wait, carried
/// through the catch at 232–239 the way [`STOP_NOT_ATTACHED`] is.
///
/// 614's constructor refuses zero the way it refuses a negative: on the pinned
/// runtime `new System.Timers.Timer(0)` throws `ArgumentException` with
/// `Invalid value '0' for parameter 'interval'.`, and the method has no `try` of
/// its own, so the notices at 586–611 have gone out and 622's `success` true is
/// never reached. The refusal is the shutdown body's alone: the restart's
/// `ScheduleRestart` 127–132 takes a zero countdown as a restart at once, so a
/// restart's zero wait schedules and fires. As with [`DELAY_NEGATIVE`] the pin's
/// own message is the runtime's and names a parameter of a type Ferroan does not
/// hold, and the refusal carries no limit id: zero is not a size either.
const DELAY_ZERO: &str = "the requested delay is zero";

/// The two `[Startup]` keys the restart reads, as [`RegionConfig`] resolved
/// them (Q692).
///
/// The pin reads both from `m_configSource.Configs["Startup"]` at the moment of
/// the request — `XmlRpcRestartMethod` 274 and 341 — and `RestartModule` reads
/// the same two again at its own `Initialise` (64–65). Ferroan resolves them
/// once with the rest of the configuration and attaches them here, because a
/// listener is built from the configuration alone and the row's range is the
/// plugin's, not the module's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RestartStartup {
    /// `[Startup] InworldRestartShutsDown`: whether an in-world restart ends the
    /// process instead of starting the region again. `RemoteAdminPlugin.cs` 274
    /// reads it to restart every scene rather than the one named, and
    /// `Scene.RestartNow` (`Scene.cs` 1503–1505) reads the same key to run the
    /// console's `shutdown` command instead of closing and rebuilding, so with
    /// it set the row's "restart of all" is the process ending.
    pub restart_shuts_down: bool,
    /// `[Startup] SkipDelayOnEmptyRegion`: whether a restart with no avatar in
    /// the region waits out its countdown. `XmlRpcRestartMethod` 341–373 reads
    /// it and sets the delay to zero when it counts none.
    pub skip_delay_on_empty_region: bool,
}

/// A slot holding the region's [`crate::region_stop::RegionStop`], and whether
/// the region is still in the manager.
///
/// The handle is behind a lock because the two destructive bodies reach it
/// through `&self` and an `Arc`, and because `serve` builds the region's stop
/// only after its workers exist — later than the listener that carries the slot.
///
/// `closed` is the manager's dictionary. `SceneManager.CloseScene`
/// (`Source/OpenSim.Region.Framework/Scenes/SceneManager.cs` 482–488) removes
/// the scene from `m_localScenes` at 485 and only then calls `scene.Close()` at
/// 487, and it does both without testing anything, so a region whose stop has
/// been asked for — however that stop answers — is no longer in the manager and
/// [`RemoteAdmin::region_for`] answers the pin's not-found text for it. The pin's
/// `m_requestLock` (974, 1027) is what keeps two destructive bodies from
/// crossing in the first place; `docs/found/Q805.md` records that its own guard
/// covers a `Scene.Close` crossing and its dictionary covers the one after.
#[derive(Default)]
pub struct StopSlot {
    inner: std::sync::Mutex<StopSlotInner>,
}

#[derive(Default)]
struct StopSlotInner {
    stop: Option<Arc<crate::region_stop::RegionStop>>,
    closed: bool,
}

impl StopSlot {
    /// An empty slot, the state a listener is built with.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach the region's stop. `serve` calls this once, after its workers
    /// exist and before the listener serves.
    pub fn install(&self, stop: Arc<crate::region_stop::RegionStop>) {
        self.lock().stop = Some(stop);
    }

    /// Whether the region is still in the manager.
    pub fn live(&self) -> bool {
        !self.lock().closed
    }

    /// Run the region's stop, or `None` when no stop is attached.
    ///
    /// Either answer closes the slot. `SceneManager.CloseScene`
    /// (`SceneManager.cs` 482–488) removes the scene from `m_localScenes` at 485
    /// **before** it calls `scene.Close()` at 487 and without testing anything, so
    /// a stop that crosses one already running is answered
    /// [`crate::region_stop::StopAnswer::AlreadyClosing`] and still leaves the
    /// region out of the manager — which is what makes the caller after it miss at
    /// [`RemoteAdmin::region_for`] rather than answer a second success. Only the
    /// absence of a stop leaves the region in, and that is
    /// [`STOP_NOT_ATTACHED`], a state no production listener is in.
    pub async fn stop(&self) -> Option<crate::region_stop::StopAnswer> {
        let stop = self.lock().stop.clone()?;
        let answer = stop.stop().await;
        self.lock().closed = true;
        Some(answer)
    }

    /// The lock, recovered from a poison rather than answered with a panic.
    ///
    /// The only writers hold the lock for a field assignment and an `await`
    /// point sits outside it, so no panic can leave it poisoned; the recovery
    /// keeps the crate's no-`unwrap` rule without pretending the state is
    /// unknowable.
    fn lock(&self) -> std::sync::MutexGuard<'_, StopSlotInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The services the remote-admin user bodies post to: the two `admin_exists_user`
/// reads (P5.76a1, Q694a), which the pin reaches as
/// `CurrentOrFirstScene.RegionInfo.ScopeID` (1280), `.UserAccountService` (1282)
/// and `.GridUserService` (1291), and the authentication service P5.76a2 (Q694b)
/// adds for `admin_create_user`'s password step (2587) and
/// `admin_authenticate_user`'s token (1567). A Ferroan region reaches all of
/// them through its own configuration.
///
/// The first two URIs are ones the region already reads for other callers —
/// `[UserAccountService] UserAccountServerURI` and
/// `[GridUserService] GridUserServerURI` — and the scope is `[RegionInfo]
/// ScopeID`, so P5.76a1 added neither a client nor a configuration section.
/// P5.76a2 adds the third key, `[AuthenticationService]
/// AuthenticationServerURI`, and the client behind it.
#[derive(Clone)]
pub struct AdminServices {
    /// `[UserAccountService] UserAccountServerURI`, which
    /// `UserAccountServicesConnector` posts `METHOD=getaccount` to
    /// (`UserAccountServicesConnector.cs` 89–102). An empty URI is no service:
    /// [`crate::grid::account_principal_by_name`] answers it as a miss, the
    /// reading the create body's owner lookup already makes
    /// (`create_region.rs` 488–498) and the one the pin's own connector answers
    /// when its call fails, because its catch hands the caller a null account
    /// (`UserAccountServicesConnector.cs` 364–400). docs/found/Q694a.md records
    /// how that differs from a scene whose service is null.
    pub accounts_uri: String,
    /// `Scene.RegionInfo.ScopeID` — `[RegionInfo] ScopeID`, whose shipped
    /// default is the zero id (`RegionInfo.cs` 66 and 703). The account
    /// service's by-name lookup falls back to the zero scope *server* side
    /// (`UserAccountService.cs` 170–202), so the caller posts once, as the
    /// connector posts it.
    pub scope_id: Uuid,
    /// `[GridUserService] GridUserServerURI`, behind
    /// [`crate::grid::GridUserClient`], which posts `METHOD=getgriduserinfo`.
    pub grid_user: crate::grid::GridUserClient,
    /// `[AuthenticationService] AuthenticationServerURI`, behind
    /// [`crate::authentication::AuthClient`], which posts `METHOD=authenticate`
    /// to `{uri}/auth/plain` (P5.76a2, Q694b). `None` when the key is empty,
    /// which is the pin's `Scene.AuthenticationService` being null because no
    /// module registered (`Scene.cs` 713–720): `XmlRpcAuthenticateUserMethod`
    /// then throws its own `no authentication module loaded` (1560–1565) and
    /// `CreateUser` skips its password step without even a warning (2585).
    ///
    /// The client behind it is [`crate::authentication::AuthClient`] and the
    /// trait is [`crate::authentication::AuthenticationService`], which exists so
    /// a test can see the two arguments `SetPassword` is called with (Q694d).
    pub auth: Option<Arc<dyn crate::authentication::AuthenticationService>>,
    /// `[GridService] GridServerURI`, behind [`crate::grid::GridClient`], which
    /// posts `METHOD=get_region_by_position` for the home (1201–1202) and
    /// `METHOD=get_default_regions` when the home is zero (2599). The pin reads
    /// `Scene.GridService`, which `CreateUser` guards for null at 2597; a
    /// Ferroan region always builds one from the configured URI, so that guard is
    /// unreachable here and the call is always made (docs/found/Q694c.md).
    pub grid: crate::grid::GridClient,
    /// `[InventoryService] InventoryServerURI`, behind
    /// [`crate::inventory::InventoryClient`], which posts `CreateUserInventory`
    /// (2612). `None` when the key is empty, which is the scene `CreateUser`'s
    /// read at 2568 fails on: `Scene.InventoryService` throws when no module
    /// registered one (`Scene.cs` 636–652) rather than answering null, so the
    /// guard at 2610 never runs and the create fails before the account lookup
    /// at 2570 stores anything. [`crate::create_user`] carries that throw.
    pub inventory: Option<crate::inventory::InventoryClient>,
    /// `Scene.RegionInfo.RegionID` — `[RegionInfo] RegionID`, the region this
    /// request was made to. `CreateUser` falls to it at 2603–2604 when the home
    /// is zero and the grid's default regions are empty, so Teleport Home has a
    /// region rather than none (2593–2595).
    pub region_id: Uuid,
    /// The region this process runs, as the pin's `RegionInfo.RegionHandle`
    /// (`Util.UIntsToLong(RegionLocX, RegionLocY)`, `IGridService.cs`
    /// 496–498) and as [`crate::config::RegionConfig::handle`] computes it: the
    /// two base coordinates each shifted left by eight and packed, one per 32-bit
    /// half.
    ///
    /// `RegionGridServicesConnector.AddRegion` caches a `GridRegion` built from
    /// the running scene's own `RegionInfo` at `RegionGridServiceConnector.cs`
    /// 152–153, keyed by `RegionHandle & 0xffffff00ffffff00`
    /// (`RegionInfoCache.cs` 121 and 136), and `GetRegionByPosition` consults
    /// that cache at 263–265 **before** it asks the local service at 267 or the
    /// remote one at 276–278. A home move to the region the request was made to
    /// therefore never reaches a grid service at all, and the id written is the
    /// running region's own. [`crate::update_user`] reads this field for exactly
    /// that comparison (Q694d); the position half of the key is
    /// `HANDLECOORDMASK = 0xffffff00` per coordinate (`RegionInfoCache.cs` 43
    /// and 422–424), so a sub-region offset inside a 256 m region masks away and
    /// still hits.
    ///
    /// The field carries the handle and not the two coordinates because the pin's
    /// cache is keyed by the packed handle, and because
    /// [`crate::config::RegionConfig::handle`] is already that packing: masking
    /// it again is a no-op the comparison below performs anyway, so the two sides
    /// of the test agree on one representation rather than on two that happen to
    /// agree.
    pub region_handle: u64,
    /// `[MapImageService]`, behind [`crate::map_upload::MapImageService`], which
    /// is the pin's `MapImageServiceModule`: `XmlRpcRefreshMap` (2336–2363)
    /// asks the scene for its `IMapImageUploadModule` and uploads through it,
    /// and a scene holding none answers `success` false. `enabled` is that
    /// module's `m_enabled` (124), and a listener built without services is a
    /// scene holding none.
    pub map_image: crate::map_upload::MapImageService,
    /// The account-name cache the configured connector carries across requests
    /// (Q694d): `RemoteUserAccountServiceConnector`'s `m_Cache`, which its
    /// `Initialise` builds when the connector starts
    /// (`RemoteUserAccountServiceConnector.cs` 79) and its by-name override
    /// consults before every post (149–151). [`Self::account_named`] is the whole
    /// of the override.
    ///
    /// An `Arc` and not the cache itself because [`AdminServices`] is `Clone` and
    /// [`RemoteAdmin`] with it: the pin holds one connector for the scene, so two
    /// clones of these services must share the one cache and not start a second
    /// behind the listener's router.
    pub accounts_cache: Arc<AccountNameCache>,
}

/// Entries [`AccountNameCache`] keeps (`remote-admin.account-cache-entries`).
/// The pin caps nothing: its cache is an `ExpiringCacheOS` over a dictionary
/// (`UserAccountCache.cs` 44–45), so it holds however many distinct names the
/// region's remote admin looked up. Four thousand and ninety-six is the count
/// `presence.cache-entries` and `griduser.cache-entries` keep.
pub const ACCOUNT_CACHE_ENTRIES: usize = 4096;

/// `UserAccountCache.CACHE_EXPIRATION_SECONDS` (38 at Pin10 `7dbaf74dd6`): the
/// hour an entry for an account on this grid lives.
pub const ACCOUNT_CACHE_LOCAL: Duration = Duration::from_secs(3600);

/// `UserAccountCache.CACHE_ALIEN_EXPIRATION_SECONDS` (37): the two days an entry
/// for an account off this grid lives.
pub const ACCOUNT_CACHE_ALIEN: Duration = Duration::from_secs(172_800);

/// One entry's principal and the instant it expires.
struct AccountEntry {
    principal: Uuid,
    expires_at: Instant,
}

/// The name-keyed account cache the configured connector carries across requests
/// (Q694d), reproducing `UserAccountCache`'s name half at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`.
///
/// `Grid.ini` 19 ships `RemoteUserAccountServicesConnector`, whose by-name
/// override (`RemoteUserAccountServiceConnector.cs` 145–158) reads
/// `m_Cache.Get(firstName + " " + lastName)` at 149 and returns on a hit at
/// 150–151 **without calling the base**, so a scoped lookup and a zero-scope
/// lookup for one name make one post between them however far apart in time the
/// two requests are. The cache writes under the account's own name —
/// `UserAccountCache.Cache` stores at `account.Name.ToLowerInvariant()` (86 and
/// 91), and `UserAccount.Name` is `FirstName + " " + LastName`
/// (`IUserAccountService.cs` 102–105) — and reads it lowercased too (116). The
/// scope is not part of the key and neither is the principal id.
///
/// Two of the pin's three lifetimes belong to this half and both are carried: an
/// hour for an account whose `LocalToGrid` is true and two days for one that is
/// not (37–39, 86–91). The third, `CACHE_NULL_EXPIRATION_SECONDS` (39), belongs to
/// the UUID half and is **not** carried: a null reaches the name cache never, 154–155
/// guarding the write on the account, and no body in this row looks an account up
/// by id. A miss therefore posts every time, as at the pin.
///
/// The pin's sweep is a `Timer` the connector owns, firing every 300 000 ms
/// (44–45). Ferroan starts no task per call and holds no worker of its own here,
/// so expiry runs where the entries are read and written: every [`get`] and every
/// [`put`] retains the entries that have not reached their own lifetime and drops
/// the rest. What a caller observes is the same — an expired name reads as a miss
/// and posts — and what differs is only how long a dead entry's bytes stay
/// allocated, which [`ACCOUNT_CACHE_ENTRIES`] caps.
#[derive(Default)]
pub struct AccountNameCache {
    entries: Mutex<HashMap<String, AccountEntry>>,
}

impl AccountNameCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// `UserAccountCache.Get(string name, out inCache)` (112–124): the principal
    /// under the name, mapped with `ToLowerInvariant` (116), or none when expired.
    pub fn get(&self, name: &str) -> Option<Uuid> {
        let mut entries = self.lock();
        let now = Instant::now();
        entries.retain(|_, entry| now < entry.expires_at);
        entries
            .get(ferroan_config::grid_info::to_lower_invariant(name).as_ref())
            .map(|entry| entry.principal)
    }

    /// `UserAccountCache.Cache(UUID, UserAccount)` (76–95) for its name half: the
    /// principal under the account's own name, `ttl` long, keyed with the same
    /// `ToLowerInvariant` (86, 91) [`get`] reads with. Past [`ACCOUNT_CACHE_ENTRIES`]
    /// the soonest-to-expire entry goes and this limit is reported; the evicted
    /// name's next read posts again, the miss the pin answers once its own expired.
    pub fn put(&self, name: &str, principal: Uuid, ttl: Duration) {
        let key = ferroan_config::grid_info::to_lower_invariant(name).into_owned();
        let mut entries = self.lock();
        let now = Instant::now();
        entries.retain(|_, entry| now < entry.expires_at);
        if !entries.contains_key(&key)
            && entries.len() >= ACCOUNT_CACHE_ENTRIES
            && let Some(victim) = soonest_to_expire(&entries)
        {
            entries.remove(&victim);
            let configured = u64::try_from(ACCOUNT_CACHE_ENTRIES).unwrap_or(u64::MAX);
            drop_bound(
                REMOTE_ADMIN_ACCOUNT_CACHE_ENTRIES,
                Kind::Hard,
                configured,
                configured.saturating_add(1),
                "remote-admin",
            );
        }
        entries.insert(
            key,
            AccountEntry {
                principal,
                // `Instant + Duration` panics past the clock's own range. A two-day
                // lifetime cannot reach it on a monotonic clock, and the fallback
                // keeps the entry the shortest-lived one rather than panicking a
                // request that is already being answered from the wire.
                expires_at: now.checked_add(ttl).unwrap_or(now),
            },
        );
    }

    /// The lock, recovered from a poison rather than answered with a panic. Both
    /// methods are synchronous and hold the guard across no `await`, so no panic
    /// can leave it poisoned; the recovery keeps the crate's no-`unwrap` rule.
    fn lock(&self) -> MutexGuard<'_, HashMap<String, AccountEntry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The entry whose lifetime ends first, the one [`AccountNameCache::put`] drops
/// past the cap; ties break on the key so the choice is the same every run.
fn soonest_to_expire(entries: &HashMap<String, AccountEntry>) -> Option<String> {
    entries
        .iter()
        .min_by(|(left_key, left), (right_key, right)| {
            left.expires_at
                .cmp(&right.expires_at)
                .then_with(|| left_key.cmp(right_key))
        })
        .map(|(key, _)| key.clone())
}

impl AdminServices {
    /// `RemoteUserAccountServiceConnector.GetUserAccount(scopeID, firstName,
    /// lastName)` (145–158), the override `Grid.ini` 19 ships: the connector's
    /// cache first and the base post only on a miss.
    ///
    /// A hit returns before [`crate::grid::account_row_by_name`] runs, so nothing
    /// is posted — 150–151 — and the entry's lifetime is the pin's: an hour for an
    /// account on this grid, two days for one off it
    /// (`UserAccountCache.cs` 86–91). A miss posts and stores under the **reply's**
    /// own name (153–155), so a service that answers a different name from the one
    /// asked for keys the entry somewhere the next read never looks and the next
    /// request posts again, exactly as the pin does. A null is not stored and the
    /// caller reads it as the pin's null account.
    ///
    /// `scope` is the cell the base would post and the key does not carry, which is
    /// why [`crate::update_user`]'s lookup at 1404 and the `ChangeUserPassword`
    /// helper's at 2643 — made at the zero scope — agree on one principal from one
    /// post.
    pub async fn account_named(
        &self,
        scope: Uuid,
        first: &str,
        last: &str,
    ) -> Result<Option<Uuid>, crate::grid::GridError> {
        let asked = format!("{first} {last}"); // 149: raw, and `get` maps it as 116
        // 149–151: the hit answers the interface call and the base is never called.
        if let Some(principal) = self.accounts_cache.get(&asked) {
            return Ok(Some(principal));
        }
        // 153–155: the base post, and the write guarded on the account being there.
        let Some(row) =
            crate::grid::account_row_by_name(&self.accounts_uri, scope, first, last).await?
        else {
            return Ok(None);
        };
        let ttl = if row.local_to_grid {
            ACCOUNT_CACHE_LOCAL
        } else {
            ACCOUNT_CACHE_ALIEN
        };
        self.accounts_cache.put(&row.name_key(), row.principal, ttl);
        Ok(Some(row.principal))
    }
}

/// Bytes in one remote-admin XML-RPC request body (`remote-admin.request-body`).
///
/// The pin's only cap is the one its HTTP parser puts on every request:
/// `OSHttpServer/HttpRequest.cs` 15 declares `MAXCONTENTLENGTH` as
/// `250 * 1024 * 1024`, and 327–328 answers `413 Request Entity Too Large` when
/// the declared `Content-Length` is past it. `XmlRpcRequestDeserializer` itself
/// has no cap, so this bound is the pin's HTTP-layer one and nothing tighter.
pub const MAX_REQUEST_BODY: usize = 250 * 1024 * 1024;

/// The bound a crossing of an inbound body's size is reported under.
///
/// Two bounds read one body, and they are not the same bound: the message cap
/// holds until the body has named its method and the admin cap holds after, so
/// a refusal has to say which one was crossed or the readout names a bound the
/// request never reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Leg {
    /// [`crate::grid_instant_message::MAX_REQUEST_BODY`], reported under
    /// `im.grid-inbound-body`.
    Inbound,
    /// [`MAX_REQUEST_BODY`], reported under `remote-admin.request-body`.
    Admin,
}

impl Leg {
    /// The bound's bytes.
    fn bytes(self) -> usize {
        match self {
            Self::Inbound => crate::grid_instant_message::MAX_REQUEST_BODY,
            Self::Admin => MAX_REQUEST_BODY,
        }
    }

    /// Charge one crossing to this bound, with the size actually read.
    pub(crate) fn refuse(self, observed: usize) {
        match self {
            Self::Inbound => crate::grid_instant_message::refuse_body(observed),
            Self::Admin => refuse_body(observed),
        }
    }
}

/// The port a body arrives on, which fixes its bounds and the leg each reports
/// a crossing under.
///
/// In the pin the two are one server and one dispatch
/// (`BaseHttpServer.HandleXmlRpcRequests`), and one bound: `HttpRequest.cs` 15's
/// `MAXCONTENTLENGTH` on the request as it arrives. Ferroan's region port also
/// carries the message cap, because the only method it dispatches is the grid
/// one and a body under that cap is the most it can use; the shared server
/// carries the admin cap and reads the message cap first, because the bound that
/// applies to the rest of a body is chosen by the name in its opening.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mount {
    /// [`crate::grid_instant_message::root`], the region's own port.
    Inbound,
    /// [`root_with`], the shared server's XML-RPC dispatch.
    Shared,
}

impl Mount {
    /// The most the request's own frames may hold. A gzip stream is read through
    /// this and no further however far it expands; [`Self::open_cap`] is the
    /// bound on what it expands to and never passes it.
    pub(crate) fn raw_cap(self) -> usize {
        match self {
            Self::Inbound => crate::grid_instant_message::MAX_REQUEST_BODY,
            Self::Shared => MAX_REQUEST_BODY,
        }
    }

    /// The leg a crossing of [`Self::raw_cap`] is reported under.
    pub(crate) fn raw_leg(self) -> Leg {
        match self {
            Self::Inbound => Leg::Inbound,
            Self::Shared => Leg::Admin,
        }
    }

    /// The cap on the bytes a body reads as, counted after inflation, while its
    /// method is not yet known.
    fn open_cap(self) -> usize {
        Leg::Inbound.bytes()
    }

    /// The cap and the leg that hold once the body has named its method: the
    /// message cap for the grid one and the admin cap for the rest, never past
    /// [`Self::raw_cap`].
    fn named_cap(self, grid: bool) -> (usize, Leg) {
        let leg = match (self, grid) {
            (Self::Inbound, _) => Leg::Inbound,
            (Self::Shared, true) => Leg::Inbound,
            (Self::Shared, false) => Leg::Admin,
        };
        (leg.bytes().min(self.raw_cap()), leg)
    }
}

/// Whether a [`Source`]'s head read the name the grid handler is registered under.
///
/// 1209-1213 looks the *parsed* name up, and [`xml::head`] reads the same name
/// off the same bytes with the same reader [`MethodCall::parse`] uses, so the two
/// agree on every body the head can read. The root's name is part of the test
/// because the deserializer requires it: a `methodName` under another root is no
/// method at all, and [`MethodCall::parse`] answers 404 for it rather than
/// dispatching. A name the head has not read is `false`, which costs the routing
/// and nothing more — the parse in [`RemoteAdmin::dispatch`] finds the name or
/// answers as the pin answers.
fn names_the_grid_method(head: &xml::Head) -> bool {
    matches!(
        head,
        xml::Head::Method { root, text }
            if root == "methodCall" && text == crate::grid_instant_message::METHOD
    )
}

/// The password the shipped `RegionServerDefaults.ini` sets (1893).
///
/// Section 5 item 4 refuses to bind while the configured password is this word,
/// because an operator who left it has not chosen one.
pub const SHIPPED_PASSWORD: &str = "unknown";

/// `XmlRpcErrorCodes.SERVER_ERROR_METHOD`, the fault code
/// `BaseHttpServer.HandleXmlRpcRequests` answers for a method nobody registered
/// (1266–1268). `fixtures/remote-admin/http.json` records the value under
/// `error_codes`.
pub const SERVER_ERROR_METHOD: i32 = -32601;

/// The method `RemoteAdminPlugin.cs` 176–177 adds only when `enabled_methods`
/// is not empty. P5.77b gives that registration rule and the logging rule for
/// the command text, and no body: this build has no console door to run a
/// command string through, so the name registers under the rule and the
/// dispatch answers the not-implemented throw, which the catch at 232–239 turns
/// into `success` false and an `error` beside it.
pub const CONSOLE_COMMAND_METHOD: &str = "admin_console_command";

/// The method `XmlRpcCreateRegionMethod` (696) answers, whose body P5.75 (Q689)
/// ports in [`crate::create_region`].
pub const CREATE_REGION_METHOD: &str = "admin_create_region";

/// The names `RemoteAdminPlugin.Initialise` puts in its `availableMethods`
/// table, in the order it adds them (124–167), before the conditional
/// [`CONSOLE_COMMAND_METHOD`] (177).
///
/// `fixtures/remote-admin/methods.json` is the cross-read: the oracle lifts
/// these names out of the pinned source in source order and the test compares
/// the two, so a name the pin adds or drops fails the build.
pub const METHOD_NAMES: &[&str] = &[
    "admin_alert_user",
    "admin_broadcast",
    "admin_create_region",
    "admin_delete_region",
    "admin_close_region",
    "admin_modify_region",
    "admin_region_query",
    "admin_shutdown",
    "admin_dialog",
    "admin_restart",
    "admin_load_heightmap",
    "admin_save_heightmap",
    "admin_reset_land",
    "admin_get_agents",
    "admin_teleport_agent",
    "admin_create_user",
    "admin_create_user_email",
    "admin_exists_user",
    "admin_update_user",
    "admin_authenticate_user",
    "admin_load_xml",
    "admin_save_xml",
    "admin_load_oar",
    "admin_save_oar",
    "admin_acl_clear",
    "admin_acl_add",
    "admin_acl_remove",
    "admin_acl_list",
    "admin_estate_reload",
    "admin_refresh_search",
    "admin_refresh_map",
    "admin_get_opensim_version",
    "admin_get_agent_count",
];

/// What the configuration decides about the listener.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindPolicy {
    /// `[RemoteAdmin]` is absent or `enabled` is false (91–95). Nothing binds
    /// and no route is served, which is what the shipped file gives.
    Off,
    /// Section 5 item 4: `enabled` is true but no usable password is configured.
    /// Nothing binds, and the refusal is logged.
    Refused(BindRefusal),
    /// `port` is zero, so the plugin gets the region's own HTTP server
    /// (`MainServer.GetHttpServer` 377–380 answers `DefaultServer` for port 0
    /// and never reads the address). The XML-RPC dispatch goes on that server's
    /// root, which is the only path `BaseHttpServer.HandleRequest` dispatches it
    /// from (639–701).
    Shared,
    /// `port` is non-zero, so a server of its own is created and started
    /// (`MainServer.cs` 387–399). `address` is `None` when `bind_ip_address` is
    /// empty, and the server then binds where `[Network] bind_ip_address` says
    /// (118–120).
    Listen { address: Option<IpAddr>, port: u16 },
}

/// Why section 5 item 4 refused to bind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindRefusal {
    /// `access_password` is absent or empty. The pin binds here and accepts any
    /// non-empty password (TB226, `FailIfRemoteAdminNotAllowed` 253).
    EmptyPassword,
    /// `access_password` is still [`SHIPPED_PASSWORD`].
    ShippedPassword,
    /// `bind_ip_address` is not an address. `RemoteAdminPlugin.cs` 120 parses it
    /// with `IPAddress.Parse`, not `TryParse`, so the pin throws an
    /// `ArgumentException` that its `catch (NullReferenceException)` at 197 does
    /// not catch and no listener is created. Ferroan refuses to bind and logs
    /// the value instead of falling back to every interface, which is the other
    /// way a typo would move a listener.
    BadAddress(String),
}

impl BindRefusal {
    /// The reason the log line and the found record carry.
    pub fn reason(&self) -> Cow<'_, str> {
        match self {
            Self::EmptyPassword => Cow::Borrowed("access_password is empty"),
            Self::ShippedPassword => Cow::Borrowed("access_password is still the shipped word"),
            Self::BadAddress(value) => Cow::Owned(format!(
                "[RemoteAdmin] bind_ip_address \"{value}\" is not an IP address"
            )),
        }
    }
}

/// A configured name that is not a registered method (TB242).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownMethod(pub String);

impl std::fmt::Display for UnknownMethod {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "[RemoteAdmin] enabled_methods names {0}, which RemoteAdminPlugin does not register",
            self.0
        )
    }
}

impl std::error::Error for UnknownMethod {}

/// The listener's state: the password, the address list and the registered
/// names. Built once from the configuration, as the plugin builds them once in
/// `Initialise`.
#[derive(Clone)]
pub struct RemoteAdmin {
    /// `m_requiredPassword` (100). Empty means the pin accepts any non-empty
    /// password; [`BindPolicy::Refused`] keeps that case from binding, so the
    /// listener never runs with it empty.
    password: String,
    /// `m_accessIP` (103–115). Empty means every address is allowed (246).
    allowed: HashSet<String>,
    /// The names `AddXmlRPCHandler` registered (185, 192).
    registered: HashSet<String>,
    /// What `admin_create_region` runs on (P5.75, Q689): the registry, the
    /// estate store and the regions directory. `None` leaves the method on the
    /// not-implemented answer above, which is what this module's own tests run.
    create_context: Option<Arc<crate::create_region::CreateContext>>,
    /// The region the ported method bodies read (Q691's five and Q696's reset
    /// land). `None` on a listener built
    /// without one — a test, or a region whose scene has not loaded — which is
    /// the pin's "no scene matches" case: the root lookup finds nobody, the
    /// two walks reach nobody, and every region-parameter lookup answers the
    /// not-found text.
    region: Option<AdminRegion>,
    /// The two services `admin_exists_user` posts to (P5.76a1, Q694a). `None`
    /// on a listener built without one, which is the pin's scene manager
    /// holding no scene: `CurrentOrFirstScene` is then null and the body's
    /// first read, the scope at 1280, throws the runtime's null-reference text.
    services: Option<AdminServices>,
    /// The two `[Startup]` keys `admin_restart` reads (Q692). The pin reads them
    /// from its own configuration source at the request (272, 341), and a
    /// listener a test built without one carries [`RestartStartup::default`],
    /// the two `false` the shipped `RegionServerDefaults.ini` 185 gives. Those
    /// are not what the pin answers when the section is absent: it guards at
    /// 272 and dereferences at 341 with no guard of its own, so it faults after
    /// the caller's region was accepted, which
    /// [TB428](../../../docs/tranquillity-bugs/tb428-a-restart-with-no-startup-section.md)
    /// records and which Ferroan does not reproduce.
    startup: RestartStartup,
    /// `m_requestLock` (54): the load-XML method's lock (1836), the only one
    /// of the four P5.77a bodies that takes one — the save method (1883) and
    /// the two heightmap methods (483, 521) run without a lock. The guard
    /// covers what the pin's `lock` block covers: the checks, the source
    /// read, the frame answer and the completion line the pin logs inside
    /// the block (1879). The `Arc` carries the pin's single static lock
    /// across [`Clone`], which tokio's mutex is not.
    request_lock: Arc<tokio::sync::Mutex<()>>,
    /// The one name a region-wide module registers beside the admin names
    /// (Q868). `MessageTransferModule.PostInitialise` 103-109 at Pin10
    /// `7dbaf74dd6` puts `grid_instant_message` on the same handler dictionary
    /// the admin plugin fills, and `BaseHttpServer` reaches that dictionary only
    /// at `/` (639, 659) and only by the name in the body (1209-1213), so when
    /// the admin listener is shared onto the region's port this slot is where the
    /// name is answered — the module's own handler, not [`Self::invoke`], because
    /// the pin's dictionary lookup at 1212 happens before `InvokeXmlRpcMethod`'s
    /// password and address checks and a grid message carries neither. `None`
    /// while the module is disabled or while no admin is shared onto this port,
    /// in which case `crate::grid_instant_message::mount` is the layer carrying
    /// the name and it reaches the not-found fault below as it reaches the pin's.
    grid_instant_message:
        Arc<tokio::sync::RwLock<Option<Arc<crate::grid_instant_message::Handler>>>>,
    /// Tests only (Q696's self-review): arms the reset door's refusal seam, so
    /// the body's frame-gone branch — the one reply shape the pin never emits —
    /// is reachable by a capture without a public stop API no production path
    /// wants. [`Self::reset_door_send`] reads it; no production path arms it.
    #[cfg(test)]
    door_refused: bool,
}

impl RemoteAdmin {
    /// Build the listener from the configuration, or report the configured name
    /// that is not a method (TB242).
    ///
    /// The pin lower-cases only the comparison against `"all"` (181) and looks
    /// every whitelist name up case-sensitively (192), so the whitelist is
    /// case-sensitive here too. A name it does not know throws
    /// `KeyNotFoundException`, and `Initialise` catches only
    /// `NullReferenceException` (197), so the pin fails to start. Ferroan
    /// returns the error and the caller stops startup rather than serve a
    /// whitelist it did not apply.
    pub fn new(settings: &RemoteAdminSettings) -> Result<Self, UnknownMethod> {
        Ok(Self {
            password: settings.access_password.clone(),
            allowed: settings.access_ip_addresses.iter().cloned().collect(),
            registered: register(&settings.enabled_methods)?,
            create_context: None,
            region: None,
            services: None,
            startup: RestartStartup::default(),
            request_lock: Arc::new(tokio::sync::Mutex::new(())),
            grid_instant_message: Arc::new(tokio::sync::RwLock::new(None)),
            #[cfg(test)]
            door_refused: false,
        })
    }

    /// Install the region-wide module's one name (Q868). Called once during
    /// startup, before the listener is served; a second call replaces the first.
    pub async fn set_grid_instant_message(
        &self,
        handler: Arc<crate::grid_instant_message::Handler>,
    ) {
        *self.grid_instant_message.write().await = Some(handler);
    }

    /// Attach what [`CREATE_REGION_METHOD`] runs on (P5.75, Q689). The listener
    /// `main.rs` builds for a bound admin always carries one; without it the
    /// method keeps the not-implemented answer.
    pub fn with_create_context(
        mut self,
        context: Option<Arc<crate::create_region::CreateContext>>,
    ) -> Self {
        self.create_context = context;
        self
    }

    /// Attach the region the P5.75b method bodies read (Q691, P5.75b). The
    /// pin's plugin reaches it through `m_application.SceneManager`, which the
    /// constructor sets from the `IOpenSimBase` (84–86), while Ferroan builds
    /// the listener from the configuration alone and attaches the region the
    /// frame holds here, at both of `serve`'s construction points. A listener
    /// without one answers the pin's not-found text for every region parameter
    /// and reaches nobody with an alert.
    pub fn with_region(mut self, region: AdminRegion) -> Self {
        self.region = Some(region);
        self
    }

    /// Attach the two services `admin_exists_user` posts to (P5.76a1, Q694a).
    /// The pin reaches them through its scene, which the constructor sets from
    /// the `IOpenSimBase` (84–86); Ferroan builds the listener from the
    /// configuration and attaches them here, at both of `serve`'s construction
    /// points. A listener without one answers the pin's null-reference text,
    /// which is what its scene manager answers when it holds no scene.
    pub fn with_services(mut self, services: AdminServices) -> Self {
        self.services = Some(services);
        self
    }

    /// Attach the two `[Startup]` keys `admin_restart` reads (Q692). The pin
    /// reaches them through its own configuration source, which the plugin
    /// builds in `Initialise` (272); Ferroan resolves them with the rest of the
    /// configuration and attaches them here, at both of `serve`'s construction
    /// points. A listener without one restarts one region and keeps its delay on
    /// an empty region, the two `false` the shipped file gives.
    pub fn with_startup(mut self, startup: RestartStartup) -> Self {
        self.startup = startup;
        self
    }
    /// What the configuration decides about the listener.
    ///
    /// A [`BindPolicy::Listen`] whose `address` is `None` binds where
    /// `[Network] bind_ip_address` says: the plugin passes `null` for the
    /// address when `bind_ip_address` is empty (118–120) and
    /// `MainServer.GetHttpServer` then uses `DefaultListenIPAddress`
    /// (`MainServer.cs` 394).
    pub fn bind_policy(settings: &RemoteAdminSettings, http_port: u16) -> BindPolicy {
        if !settings.enabled {
            return BindPolicy::Off;
        }
        if settings.access_password.is_empty() {
            return BindPolicy::Refused(BindRefusal::EmptyPassword);
        }
        if settings.access_password == SHIPPED_PASSWORD {
            return BindPolicy::Refused(BindRefusal::ShippedPassword);
        }
        // 119-120 reads and parses the address before 121 asks for the server,
        // so an unusable one is refused even when the port is zero and the
        // address would not be used.
        let address = match settings.bind_ip_address.as_str() {
            "" => None,
            text => match text.parse() {
                Ok(address) => Some(address),
                Err(_) => {
                    return BindPolicy::Refused(BindRefusal::BadAddress(text.to_owned()));
                }
            },
        };
        // GetHttpServer answers DefaultServer for port 0 (377–380) and again
        // when the port is the default server's own (382–385), so the dispatch
        // lands on the region's HTTP server and no socket of its own is bound.
        // Ferroan refuses `http_listener_ssl` and `https_listener` outright
        // (`config.rs` 437–445), so the default server is always that server and
        // the second test is `http_port`; where the pin's default server could be
        // the SSL one on `http_listener_sslport`, that configuration does not
        // start here.
        if settings.port == 0 || settings.port == http_port {
            return BindPolicy::Shared;
        }
        BindPolicy::Listen {
            address,
            port: settings.port,
        }
    }

    /// `BaseHttpServer.HandleXmlRpcRequests` (1133–1287) for one request body,
    /// with `RemoteAdminPlugin.InvokeXmlRpcMethod` (215–242) inside it.
    ///
    /// The method is async because the P5.75b bodies wait on the frame thread:
    /// each door of `TerrainFrame` posts its `Request` and answers over a
    /// oneshot, and the wait runs on the caller's task (`Pending::wait`, never
    /// `blocking_wait`, which panics on a tokio worker).
    ///
    /// `caller` is the address the plugin compares against the list
    /// (`remoteClient.Address.ToString()`, 228) with no script marker on it,
    /// which is every caller but a script's own `llHTTPRequest` to this host's
    /// address. The HTTP boundary reads that marker off the request and uses
    /// [`Self::handle_caller`] for it. `gzip` is true when either
    /// `Content-Encoding` or `X-Content-Encoding` says `gzip` (1158).
    pub async fn handle(&self, body: &[u8], caller: IpAddr, gzip: bool) -> Reply {
        self.handle_caller(body, caller.into(), gzip).await
    }

    /// [`Self::handle`] for a caller the boundary classified from the request
    /// headers, the way `BaseHttpServer.cs` 1219 and 1358 build one with
    /// `ScriptRequestEndPoint.Of(request)` and hand it over as Param[1]: the
    /// address the plugin compares against the list, and the script marker that
    /// makes `ControlPlaneAccess.IsTrustedCaller` 216-219 refuse it for a
    /// privileged dialog.
    pub async fn handle_caller(&self, body: &[u8], caller: HttpCaller, gzip: bool) -> Reply {
        // One frame for a whole body, which is what [`Source`] is for: the same
        // read the listener makes a frame at a time, over bytes already in hand.
        let mut source = Source::new(gzip, Mount::Shared);
        let mut read = source.push(body);
        if read.is_ok() {
            read = source.finish();
        }
        match read {
            Ok(_) => self.handle_read(&source, caller).await,
            Err(reply) => reply,
        }
    }

    /// The dispatch once a [`Source`] has read the whole body.
    ///
    /// 1209-1213: the dictionary lookup runs before `InvokeXmlRpcMethod`, so a
    /// name a region-wide module registered is answered by that module and by no
    /// password or address check of the plugin's. The name is read here off the
    /// [`Source`]'s head, which is what put this handler's cap on the body ahead
    /// of its parameters, and read again by the parse in [`Self::dispatch`] for
    /// every other name.
    async fn handle_read(&self, source: &Source, caller: HttpCaller) -> Reply {
        let body = source.body();
        if names_the_grid_method(source.head())
            && let Some(grid) = self.grid_instant_message.read().await.clone()
        {
            // The body is plain already: the source read the stream and the
            // handler's own gzip leg belongs to a caller that holds raw frames.
            return grid.reply(body, caller).await;
        }
        self.dispatch(body, caller).await
    }

    /// The dispatch once the body is plain text.
    async fn dispatch(&self, body: &[u8], caller: HttpCaller) -> Reply {
        let request = match MethodCall::parse(body) {
            Ok(request) => request,
            Err(error) => {
                // 1176–1189: a body the deserializer refuses is logged as a
                // warning and answered 404 with no body. The body argument
                // stays whole: the record takes the body's length alone, its
                // hex excerpt stops at `ferroan_diag`'s 256 bytes and its
                // error field at the crate's 4096, so the ring line is
                // bounded without a sample here. The error text is the half
                // the record does not bound — it also goes into the warning
                // below, which carries no cap of its own — so the parse
                // quotes it through [`sample`].
                ferroan_diag::log_malformed("remote-admin", body, &error);
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "Fail to decode XMLRPC request from {}: {error}",
                    caller.address
                );
                return Reply::NotFound;
            }
        };
        // 1201–1203: a blank method name is 404 with no body. The pin tests
        // IsNullOrWhiteSpace on the name the deserializer produced and then
        // takes that name as it is: the lookup at 1212 is a dictionary hit on
        // the raw string and the fault at 1267 writes it back inside brackets.
        // The padded-name cases `http.json` records settle it — a registered
        // method posted ` admin_broadcast ` faults with the caller's own spaces
        // inside the brackets rather than dispatching — so nothing here trims
        // the name. The blank test keeps the pin's rule, a name of only
        // whitespace being blank.
        let name = &request.method;
        if name.trim().is_empty() {
            return Reply::NotFound;
        }
        // 1209-1213: the dictionary lookup runs before `InvokeXmlRpcMethod`, so
        // a name a region-wide module registered is answered by that module and
        // by no password or address check of the plugin's.
        //
        // [`RemoteAdmin::handle_read`] reaches this name first, off the head the
        // [`Source`] read while the body was still arriving, and that is the leg
        // that put `im.grid-inbound-body` on the body ahead of its parameters.
        // This arm is the same lookup on the name the parse produced, which is
        // the pin's own order at 1201-1213 and what answers a body the head
        // could not read. The body is plain here — the source read the stream —
        // so the handler takes it as it is.
        if name == crate::grid_instant_message::METHOD
            && let Some(grid) = self.grid_instant_message.read().await.clone()
        {
            return grid.reply(body, caller).await;
        }
        if !self.registered.contains(name) {
            // 1262–1269: nobody registered the name, so the server answers a
            // fault. The CORS header is added only inside the branch where a
            // method was found (1260), so this reply carries none.
            return Reply::Xml {
                body: fault(
                    SERVER_ERROR_METHOD,
                    &format!("Requested method [{name}] not found"),
                ),
                cors: false,
            };
        }
        Reply::Xml {
            body: self.invoke(name, &request, caller.address).await,
            cors: true,
        }
    }

    /// `InvokeXmlRpcMethod` (215–242): the password and address checks, then
    /// the method body, with every failure answered as the pin answers it.
    ///
    /// The catch at 232–239 is one shape for every throw: log the name and the
    /// message, then answer `success` false with the message. The pin's log
    /// line also carries the stack trace (its `{2}` argument); this records the
    /// message alone, as Q688 recorded it.
    async fn invoke(&self, name: &str, request: &MethodCall, caller: IpAddr) -> Vec<u8> {
        let mut data: Vec<(String, Value)> = Vec::new();
        let outcome = match self.check(request, caller, &mut data) {
            Ok(members) => self.body(name, members).await,
            Err(message) => Err(Throw::from(message)),
        };
        match outcome {
            Ok(rows) => data.extend(rows),
            // 232–239: the body threw, the catch logs and records the message.
            // Members the body set before it threw stand —
            // `CheckRegionParams`' `accepted` false at 2470 — and `accepted`
            // is already false when a check set it.
            Err(throw) => {
                let Throw { members, message } = throw;
                tracing::error!(
                    target: "ferroan::remote-admin",
                    "Method {name} failed.  Exception {message}"
                );
                // Both tables go in by key and not by append, because
                // `responseData` is the pin's `Hashtable` (219) and a dictionary
                // write replaces the key it names. 237–238 therefore overwrite a
                // `success` or `error` the body had already set rather than
                // standing a second one beside it: [`restart_rows`] carries
                // `success` because 290 set it, and appended, the reply would
                // answer two members of one name — which [`MethodCall::parse`]
                // refuses on the way in, as the pinned deserializer does. This
                // is the one place the two meet: [`Self::check`] pushes into a
                // table no body has written and returns at once, so its
                // `accepted` cannot reach the catch's two.
                for (name, value) in members {
                    overwrite(&mut data, &name, value);
                }
                overwrite(&mut data, "success", Value::Boolean(false));
                overwrite(&mut data, "error", Value::String(message));
            }
        }
        data.sort_by(|left, right| left.0.cmp(&right.0));
        response(&data)
    }

    /// One method body, one arm per registered name.
    ///
    /// `members` is the request struct the two checks at 224–228 admitted. A
    /// name this build has not ported answers what the pin answers when a
    /// method throws: `InvokeXmlRpcMethod`'s catch at 232–239, so `success`
    /// false and a message. The message is Ferroan's own and is recorded in
    /// [docs/found/Q688.md](../../../docs/found/Q688.md); the shape is the
    /// pin's.
    async fn body(
        &self,
        name: &str,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        match name {
            ADMIN_ALERT_USER => self.alert_user(members).await,
            ADMIN_BROADCAST => self.broadcast(members).await,
            // P5.75's (Q689) body, ported in `crate::create_region`. Its
            // parameter checks push `accepted` false before they throw, and
            // those members ride the Throw into the reply the way the
            // P5.75b bodies' own pre-throw members do.
            CREATE_REGION_METHOD => match &self.create_context {
                Some(context) => {
                    let mut thrown = Vec::new();
                    let rows =
                        crate::create_region::admin_create_region(context, members, &mut thrown)
                            .await;
                    match rows {
                        Ok(rows) => Ok(rows),
                        Err(message) => Err(Throw {
                            members: thrown,
                            message,
                        }),
                    }
                }
                None => Err(Throw::new(format!(
                    "method {name} is not implemented in this build"
                ))),
            },
            ADMIN_DIALOG => self.dialog(members).await,
            ADMIN_LOAD_HEIGHTMAP => self.load_heightmap(members).await,
            ADMIN_SAVE_HEIGHTMAP => self.save_heightmap(members).await,
            ADMIN_RESET_LAND => self.reset_land(members),
            ADMIN_GET_OPENSIM_VERSION => self.version().await,
            ADMIN_GET_AGENT_COUNT => self.agent_count(members).await,
            ADMIN_GET_AGENTS => self.get_agents(members).await,
            ADMIN_TELEPORT_AGENT => self.teleport_agent(members).await,
            // Q690's four, in the pin's own order of their registrations
            // (127–130). Unlike the create body they are methods of this type
            // rather than functions beside it, because each reads the region the
            // auth resolved and the stop the region carries.
            ADMIN_DELETE_REGION => self.delete_region(members).await,
            ADMIN_CLOSE_REGION => self.close_region(members).await,
            ADMIN_MODIFY_REGION => self.modify_region(members).await,
            ADMIN_REGION_QUERY => self.region_query(members).await,
            // Q694c's (P5.76a3) two, the pin's registrations 144 and 145. Both
            // names reach one method (`XmlRpcCreateUserMethod`), ported in
            // `crate::create_user`, whose parameter checks push `accepted` false
            // before they throw and whose catch pushes the zero avatar before it
            // rethrows. Unlike the create body this takes no request lock: the
            // pin's `m_requestLock` at 1172 guards a scene the create body does
            // not hold here (docs/found/Q694c.md).
            ADMIN_CREATE_USER | ADMIN_CREATE_USER_EMAIL => {
                let mut thrown = Vec::new();
                let rows = crate::create_user::admin_create_user(
                    self.services.as_ref(),
                    members,
                    &mut thrown,
                )
                .await;
                match rows {
                    Ok(rows) => Ok(rows),
                    Err(message) => Err(Throw {
                        members: thrown,
                        message,
                    }),
                }
            }
            ADMIN_EXISTS_USER => self.user_exists(members).await,
            // Q694d's (P5.76a4), the pin's registration 147, ported in
            // `crate::update_user`. Like the create body it takes no request lock:
            // the lock at 1353 guards a scene this body does not hold here
            // (docs/found/Q694b.md), and its checks and its catch push the same two
            // pre-throw members into `thrown`.
            ADMIN_UPDATE_USER => {
                let mut thrown = Vec::new();
                let rows = crate::update_user::admin_update_user(
                    self.services.as_ref(),
                    members,
                    &mut thrown,
                )
                .await;
                match rows {
                    Ok(rows) => Ok(rows),
                    Err(message) => Err(Throw {
                        members: thrown,
                        message,
                    }),
                }
            }
            // Q692's two, the pin's registrations 131 and 133. They are methods
            // of this type rather than functions beside it because each reaches
            // the region and the process's own doors, and neither takes the
            // request lock the pin holds elsewhere: `m_requestLock` is taken at
            // 703, 974, 1027, 1085, 1172, 1353, 1501, 1637 and 1836 and at
            // neither body.
            ADMIN_SHUTDOWN => self.shutdown(members).await,
            ADMIN_RESTART => self.restart(members).await,
            ADMIN_LOAD_XML => self.load_xml(members).await,
            ADMIN_SAVE_XML => self.save_xml(members).await,
            // Q698's seven, the pin's registrations 157–161 and 164–165. The
            // four access-list bodies read and write the region's live estate
            // model through the frame's own door and resolve the request's user
            // names through the account service the region already posts to;
            // the reload re-reads the store; the two refreshes ask the two
            // modules the pin asks and answer what a scene holding neither
            // answers. [`CONSOLE_COMMAND_METHOD`] is not among them: this row
            // gives its registration rule and its logging rule, and this build
            // has no console door to run a command string through, which
            // `entries/remote-admin.md` records.
            ADMIN_ACL_CLEAR => self.acl_clear(members).await,
            ADMIN_ACL_ADD => self.acl_add(members).await,
            ADMIN_ACL_REMOVE => self.acl_remove(members).await,
            ADMIN_ACL_LIST => self.acl_list(members).await,
            ADMIN_ESTATE_RELOAD => self.estate_reload(members).await,
            ADMIN_REFRESH_SEARCH => self.refresh_search(members),
            ADMIN_REFRESH_MAP => self.refresh_map(members),
            _ => Err(Throw::new(format!(
                "method {name} is not implemented in this build"
            ))),
        }
    }

    /// `XmlRpcResetLand` (2265-2309, Pin10 `7dbaf74dd6`), P5.76b: the request's
    /// `group`, `music` and `flags` members written onto every parcel of the
    /// region, then `success` true (2306).
    ///
    /// Each member is read the way the pin reads it — `Contains` and not null,
    /// then the text `.ToString()` prints (2274-2284): `group` through
    /// `UUID.TryParse` and `flags` through `UInt32.TryParse`, either of which
    /// answering false leaves the field at its initial value and the parcel
    /// untouched (the pin records the failure in its log line and carries on —
    /// it is not an error reply), and `music` as the text however it came. An
    /// empty or all-whitespace `<string></string>` member is no write on
    /// either side: the reader captures no text for it and the deserializer
    /// boxes the null the guard skips (`Value::parse` records the mechanism,
    /// and `reset-land.json`'s empty and whitespace faces record the skip).
    /// The writes reach the scene through
    /// [`TerrainFrame::reset_land`], the frame thread's door for this request;
    /// the pin's `ForEachScene` loop (2291-2305) runs them synchronously on its
    /// own thread, and the ordering that leaves is recorded in
    /// [docs/found/Q696.md](../../../docs/found/Q696.md). The frame is the
    /// attached region's; one the region has not loaded writes nothing, as the
    /// pin's `ForEachScene` leaves a server with no scene.
    fn reset_land(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2274-2275: `set_group = UUID.TryParse(requestData["group"].ToString(), out groupID)`.
        let mut set_group = false;
        let mut group_id = Uuid::nil();
        if let Some(member) = member_value(members, "group")
            && let Some(parsed) = crate::xmlrpc::try_parse_uuid(&member.display_text())
        {
            set_group = true;
            group_id = parsed;
        }
        // 2276-2281: any member that is present and not null sets the music,
        // its text however the deserializer boxed it.
        let mut set_music = false;
        let mut music_url = String::new();
        if let Some(member) = member_value(members, "music") {
            music_url = member.display_text();
            set_music = true;
        }
        // 2283-2284: `set_flags = UInt32.TryParse(requestData["flags"].ToString(), out flags)`.
        let mut set_flags = false;
        let mut flags = 0u32;
        if let Some(member) = member_value(members, "flags")
            && let Some(parsed) = ferroan_services::parse_u32(&member.display_text())
        {
            set_flags = true;
            flags = parsed;
        }
        // 2286-2289: the request line, the parsed values the pin prints.
        tracing::info!(
            target: "ferroan::remote-admin",
            "{}",
            reset_land_request_log(
                set_group.then_some(group_id),
                set_music.then_some(music_url.as_str()),
                set_flags.then_some(flags),
            )
        );
        // 2291-2305: the scene loop. One region here is one scene: the frame
        // thread writes every parcel and answers with the map it then holds.
        // The body drops that answer — the pin's loop has finished by the time
        // the reply is written, and Ferroan's frame thread answers a moment
        // later (docs/found/Q696.md).
        let reset = ferroan_scene::parcels::ResetLand {
            group: set_group.then_some(group_id),
            music: set_music.then_some(music_url),
            flags: set_flags.then_some(flags),
        };
        // The frame is the attached region's. A listener built without one, or
        // a region whose scene has not loaded, leaves it `None`: the loop
        // iterates no parcels and nothing changes, `success` true with nothing
        // written, the pin's server whose scene manager holds none. A frame
        // that is gone answers the shape the pin's catch writes for a method
        // that threw (232-239) with Ferroan's own message, which `invoke`'s
        // error path logs and writes; docs/found/Q696.md records it.
        if let Some(frame) = self
            .region
            .as_ref()
            .and_then(|region| region.frame.as_ref())
            && let Err(error) = self.reset_door_send(frame, reset)
        {
            return Err(Throw::new(error.to_string()));
        }
        // 2306: `responseData["success"] = true`.
        let data = vec![("success".to_owned(), Value::Boolean(true))];
        // 2307: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Reset Land Request complete"
        );
        Ok(data)
    }

    /// The reset door's send (P5.76b): the frame thread takes the request, or
    /// the door reports the frame gone with [`TerrainError::Stopped`].
    ///
    /// Under `cfg(test)`, [`Self::door_refused`] stands in for the send with
    /// that same refusal, so [`Self::reset_land`]'s frame-gone branch — the
    /// one reply shape the pin never emits, its method running beside the
    /// scene it writes — is reachable by a capture. A public stop API is the
    /// wrong shape for the seam: no production path wants one, and the
    /// region's own stop path drops every handle, the listener's included
    /// (docs/found/Q696.md records the decision). The door half is pinned by
    /// `ferroan-scene`'s `the_reset_door_refuses_a_stopped_frame`: a stopped
    /// frame's door gives exactly this refusal, and the send can report no
    /// other failure.
    fn reset_door_send(
        &self,
        frame: &TerrainFrame,
        reset: ferroan_scene::parcels::ResetLand,
    ) -> Result<ferroan_scene::Pending<Option<Arc<ferroan_scene::parcels::ParcelMap>>>, TerrainError>
    {
        #[cfg(test)]
        if self.door_refused {
            return Err(TerrainError::Stopped);
        }
        frame.reset_land(reset)
    }

    /// The plugin's request lock, held across one of the three bodies that take
    /// it.
    ///
    /// `m_requestLock` (`RemoteAdminPlugin.cs` 54) is one lock for the plugin,
    /// taken at 703 by the create body and at 974, 1027 and 1085 by delete, close
    /// and modify; the query body at 1934 takes none. [`CreateContext`] holds the
    /// one Ferroan already has for create, so a listener that can serve
    /// `admin_create_region` serialises all four the way the pin does — a slow
    /// close blocks every other region admin operation, which
    /// `crates/ferroan-region/src/region_stop.rs`'s module doc records as the
    /// pin's own shape. A listener built without a context — a test's; `serve`
    /// builds one wherever a policy binds a listener — holds nothing here, and
    /// [docs/found/Q690.md](../../../docs/found/Q690.md) records that.
    async fn request_guard(&self) -> Option<tokio::sync::MutexGuard<'_, ()>> {
        match &self.create_context {
            Some(context) => Some(context.request_lock().lock().await),
            None => None,
        }
    }

    /// `XmlRpcDeleteRegionMethod` (967–990), registered as [`ADMIN_DELETE_REGION`]:
    /// the region's objects, then the region, then its region file, in the order
    /// `OpenSimBase.RemoveRegion` (`Source/OpenSim.Server.RegionServer/OpenSimBase.cs`
    /// 695–743) runs them.
    ///
    /// 976 runs `CheckStringParameters` over `region_name` **before**
    /// `CheckRegionParams` at 977, so a request carrying only a `region_id` is
    /// refused with `missing string parameter region_name` and `accepted` false,
    /// and a request carrying neither is refused there rather than by 2471's text.
    /// `regions.json` records the pair that proves the order: case 5, delete with
    /// no region member, answers `missing string parameter region_name`, and case
    /// 13, the same request to `admin_close_region`, answers `no region_name or
    /// region_id given`.
    ///
    /// The file branch (713–741) has no Ferroan counterpart. A region process hosts
    /// one region and carries no region file of its own, so the emptiness test at
    /// 713 answers `region-file=<empty>` for it — cases 0, 2, 32, 36 and 37 record
    /// that — and `admin_create_region` does not record the path of the file it
    /// wrote, so there is nothing to look up. [docs/found/Q690.md](../../../docs/found/Q690.md)
    /// records the gap and the two faces the recording shows for a scene that does
    /// have one: an `.xml` file is deleted at 717–721, and an `.ini` file survives,
    /// because 726 hands `ConfigCollection.Remove` a section *name* where
    /// `RegionInfo.WriteNiniConfig` 816 hands it an `IConfig`, the cast faults, and
    /// the bare catch at 738–740 swallows it.
    ///
    /// 984–986 answer `success`, the region's name and its id. The id is the
    /// `UUID` struct the pin assigns and its serializer has no XML-RPC mapping
    /// for, so it goes out as the empty `<value />` [`write_element`] writes; the
    /// name is the string. `create_region` answers the same member as a string
    /// because 935 calls `.ToString()` on it, and the two spellings are the
    /// recording's to tell apart.
    async fn delete_region(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 969: the entry log, which runs before the lock at 974 as the create
        // body's log runs before its own.
        tracing::info!(
            target: "ferroan::remote-admin",
            "DeleteRegion: new request"
        );
        let _lock = self.request_guard().await;
        // 976, then 977. Either refusal carries `accepted` false into the reply,
        // and the members a check pushed are what the Throw takes with it.
        let mut pushed = Vec::new();
        crate::create_region::check_strings(members, &mut pushed, &["region_name"]).map_err(
            |message| Throw {
                members: pushed,
                message,
            },
        )?;
        check_region_params(members)?;
        // 980. `GetSceneFromRegionParams`'s `out` form (2475–2503) writes `error`
        // and throws the same text, so the catch overwrites `error` with it and
        // no member precedes it: case 3.
        let (region, frame) = self.region_for(members).map_err(Throw::new)?;
        // 705: `scene.DeleteAllSceneObjects()`. The pin runs it on its own thread
        // before the close, so the body waits for the frame's answer and drops
        // the count, which no member carries.
        match frame.delete_all_scene_objects() {
            Ok(pending) => {
                if pending.wait().await.is_err() {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the region's objects could not be removed"
                    );
                    return Err(Throw::new(SCENE_NOT_RUNNING));
                }
            }
            Err(_) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the region's objects could not be requested"
                );
                return Err(Throw::new(SCENE_NOT_RUNNING));
            }
        }
        // 706 -> `SceneManager.CloseScene` 485–487: the dictionary removal and
        // the close, which here is the region's stop. A stop still running
        // answers `AlreadyClosing` and the body carries on, because the pin's
        // `Close()` is `void` and 984–986 write `success` either way.
        if region.stop.stop().await.is_none() {
            return Err(Throw::new(STOP_NOT_ATTACHED));
        }
        let rows = vec![
            ("success".to_owned(), Value::Boolean(true)),
            ("region_name".to_owned(), Value::String(region.name.clone())),
            ("region_id".to_owned(), Value::Nil),
        ];
        // 988: the complete log, inside the lock.
        tracing::info!(
            target: "ferroan::remote-admin",
            "DeleteRegion: request complete"
        );
        Ok(rows)
    }

    /// `XmlRpcCloseRegionMethod` (1020–1044), registered as [`ADMIN_CLOSE_REGION`]:
    /// the region closed and nothing else.
    ///
    /// The difference from delete is `OpenSimBase`'s two methods: `CloseRegion`
    /// (757–769) is `SceneManager.CloseScene` and no cleanup, so no objects are
    /// removed and no region file is touched. 1029 is `CheckRegionParams` alone —
    /// there is no `CheckStringParameters` here, which is the whole of why case 13
    /// answers a different text from case 5.
    ///
    /// 1036–1038 answer as delete's do, and 1040 reassigns `response.Value` to the
    /// same table it already held; the reassignment is inert and this build does
    /// not reproduce it.
    async fn close_region(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 1022: the entry log, before the lock at 1027.
        tracing::info!(
            target: "ferroan::remote-admin",
            "CloseRegion: new request"
        );
        let _lock = self.request_guard().await;
        check_region_params(members)?;
        let (region, _frame) = self.region_for(members).map_err(Throw::new)?;
        if region.stop.stop().await.is_none() {
            return Err(Throw::new(STOP_NOT_ATTACHED));
        }
        let rows = vec![
            ("success".to_owned(), Value::Boolean(true)),
            ("region_name".to_owned(), Value::String(region.name.clone())),
            ("region_id".to_owned(), Value::Nil),
        ];
        // 1042: the complete log, inside the lock.
        tracing::info!(
            target: "ferroan::remote-admin",
            "CloseRegion: request complete"
        );
        Ok(rows)
    }

    /// `XmlRpcShutdownMethod` (558–625), registered as [`ADMIN_SHUTDOWN`]: the
    /// notices, then the process ending after a wait the request may name.
    ///
    /// The body reads no region parameter. 563 takes the request table and 571
    /// is its first read of anything else, so `admin_shutdown` names no region
    /// and reaches every scene the process hosts, which is what separates it
    /// from Q690's four; it takes no `m_requestLock` either, held at 703, 974,
    /// 1027, 1085, 1172, 1353, 1501, 1637 and 1836 and at neither of this row's
    /// two bodies. It also has no `try`, so every throw below reaches
    /// `InvokeXmlRpcMethod`'s catch (232–239) whole, with `accepted` true — set
    /// at 565, before any read that can fault — riding into the reply beside
    /// the `success` false and the `error` the catch writes.
    ///
    /// 568 sets the wait to two seconds and 571–584 choose it and the message
    /// the pin announces. The delayed branch needs `shutdown` to read as the
    /// text `delayed` **and** `milliseconds` to be present, and `ContainsKey` at
    /// 573 is the dictionary's test and not [`member_value`]'s: a `<nil/>`
    /// member is present with a null value, so 575 stringifies the null and
    /// faults. The message quotes `timeout / 1000`, C#'s integer division, which
    /// truncates toward zero, so a negative wait announces a negative number of
    /// seconds before the timer at 614 refuses it.
    ///
    /// 586–611 are the notices, and they run **before** the timer, so a request
    /// the timer refuses still tells every avatar what is happening. The pin
    /// walks `m_application.SceneManager.ForEachScene` and asks each scene for
    /// its `IDialogModule`; a Ferroan region process hosts one scene, so the
    /// walk is [`TerrainFrame::admin_dialog`] for a `noticetype` of `dialog` and
    /// [`TerrainFrame::admin_broadcast`] for every other value the 600–601 test
    /// leaves in. Both walks and their `DialogModule` implementations are Q691's.
    ///
    /// 614–620 are the timer, and the one piece here with no counterpart in the
    /// pin: `new System.Timers.Timer(timeout)` with `AutoReset = false` and an
    /// `Elapsed` handler of one line, `m_application.Shutdown()` (627–630).
    /// Ferroan's region has no `Shutdown()`; [`crate::region_lifecycle`] holds
    /// the wait and the door the process leaves through, refuses a second action
    /// while one stands where the pin arms a second timer and ends the process
    /// twice, and bounds the wait the pin leaves open to `Int32.MaxValue`
    /// milliseconds.
    ///
    /// 622 answers `success` true and 624 logs, both before the wait elapses.
    /// That order is the pin's and it is why the caller's reply is not the
    /// region's last word: a wrong password and an address that is not allowed
    /// are the two requests that must never reach any of it, and
    /// [`RemoteAdmin::check`] refuses both before `body` runs, so neither
    /// schedules anything, and `p575c_rules::a_wrong_password_or_a_denied_address_stops_nothing`
    /// is the proof over both methods.
    async fn shutdown(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 560: the entry log, which runs before the reply table is read at 563.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Shutdown Administrator Request"
        );
        // 565: `accepted` true, and 566's re-assignment of `response.Value` to
        // the table it already held is inert, as `close_region`'s 1040 is.
        // 568, then 571–584: the wait in the request's own unit, and the message.
        // The raw `Int32` is kept rather than a `Duration` because 577's message
        // quotes its truncated seconds and 614's timer refuses a non-positive one
        // only once the notices have gone out.
        let (milliseconds, message) = shutdown_wait(members).map_err(|message| Throw {
            members: shutdown_members(),
            message,
        })?;
        // 586–611: the notices, one walk over the scene the process hosts.
        let notice = shutdown_notice(members).map_err(|message| Throw {
            members: shutdown_members(),
            message,
        })?;
        if let Some(notice) = notice {
            self.shutdown_walk(notice, &message).await;
        }
        // 614–620: the wait, and the door it fires. A zero or a negative interval
        // is refused here and after the notices, which is the pin's own order: the
        // notices at 586–611 run before the timer at 614, whose constructor throws
        // `ArgumentException` for either, so a request it refuses still tells every
        // avatar what is happening — including 578's "0 second(s)" text.
        let delay = match u64::try_from(milliseconds) {
            Ok(0) => {
                return Err(Throw {
                    members: shutdown_members(),
                    message: DELAY_ZERO.to_owned(),
                });
            }
            Ok(milliseconds) => Duration::from_millis(milliseconds),
            Err(_) => {
                return Err(Throw {
                    members: shutdown_members(),
                    message: DELAY_NEGATIVE.to_owned(),
                });
            }
        };
        if let Err(refusal) =
            crate::region_lifecycle::schedule(crate::region_lifecycle::Lifecycle::ShutDown, delay)
        {
            return Err(Throw {
                members: shutdown_members(),
                message: refusal.to_string(),
            });
        }
        // 622: `success` true, over nothing — the method never set it false —
        // and 624: the complete log, both before the wait elapses.
        let mut rows = shutdown_members();
        rows.push(("success".to_owned(), Value::Boolean(true)));
        tracing::info!(
            target: "ferroan::remote-admin",
            "Shutdown Administrator Request complete"
        );
        Ok(rows)
    }

    /// `XmlRpcRestartMethod` (261–399), registered as [`ADMIN_RESTART`]: the
    /// region started again in this process, or the process ended, after a wait
    /// the request may name, cancel or shorten to nothing.
    ///
    /// The restart is [`crate::region_restart::request`] and nothing else. Q819
    /// built the door the binary's loop reads — `serve` answers
    /// [`crate::region_restart::RegionEnd::Restart`] and `run_starts` calls
    /// `start_region` again — and this body adds no second way to start a region:
    /// it holds the wait, reads the two `[Startup]` keys and fires that one door.
    /// The pin reaches the same place one module further out, through
    /// `RestartModule.ScheduleRestart` and its countdown timer, whose `Elapsed`
    /// handler calls `Scene.RestartNow()`; Ferroan has no restart module, no
    /// marker file and no console command registry, so the module's ladder and
    /// its `RegionRestartSeconds` alerts (203–217) have no counterpart here and
    /// [docs/found/Q692.md](../../../docs/found/Q692.md) records the gap.
    ///
    /// 271–279 read `[Startup] InworldRestartShutsDown`, and the key does two
    /// things at once: it sets `restartAll`, so the countdown is scheduled on
    /// every scene the manager holds, and it makes `Scene.RestartNow`
    /// (`Scene.cs` 1503–1505) run the console's `shutdown` command instead of
    /// closing and rebuilding. A Ferroan region process hosts one scene, so the
    /// fan-out has one destination and the two halves are one answer: with the
    /// key set the row's "restart of all" **ends the process**, and with it unset
    /// — the shipped `RegionServerDefaults.ini` 185 — the named region starts
    /// again. The region parameters are not read at all on the first path, which
    /// is 281's own condition.
    ///
    /// 288 asks the scene for its `IRestartModule` and 331 gates the cancel on
    /// the answer. Ferroan has no module to ask, so the gate never binds and
    /// [TB429](../../../docs/tranquillity-bugs/tb429-a-restart-with-no-module-reports-success.md)'s
    /// "success true for a restart no code scheduled" cannot arise: a request
    /// here either schedules, cancels, or is refused. The pin's
    /// `SkipDelayOnEmptyRegion` count (341–373) is the avatar case the row names,
    /// and it counts root presences that are neither a child nor an NPC, which is
    /// [`PresenceRow::child`] and [`PresenceRow::kind`] and not
    /// `Scene.GetRootAgentCount` — that counter includes root NPCs.
    ///
    /// The catch at 390–396 logs, sets `rebooting` false and rethrows, so every
    /// throw in this body answers `success` false and `rebooting` false: one
    /// after 292 over `accepted` true, which 291 already set, and one before it —
    /// the two region reads — over only the members those reads themselves
    /// pushed, which is why the body adds the flag at their call sites. The
    /// cancel at 331–337 answers `success` true and
    /// `rebooting` false and **returns**, so 398's log does not run.
    async fn restart(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 271–279: the key restarts every scene and takes the manager's current
        // or first one. A Ferroan process hosts one, so that is the region the
        // listener carries and the parameters are not read on this path.
        let restart_all = self.startup.restart_shuts_down;
        // The variant is named here, at the key's own reading (274–278), and not
        // beside the schedule at 375–387, because 331–337's cancel has to name
        // the same one: with the key set the restart's countdown ends the
        // process, and a cancel that could not drop what it armed would answer
        // the pin's `success` true over an end that then fired.
        let kind = if restart_all {
            crate::region_lifecycle::Lifecycle::RestartShutsDown
        } else {
            crate::region_lifecycle::Lifecycle::Restart
        };
        let mut region = if restart_all {
            self.region.as_ref()
        } else {
            None
        };
        // 281–286: `CurrentOrFirstScene` answers null when the manager holds no
        // scene and the pin reads the parameters then, so a listener with no
        // region attached does the same. 283 is `CheckRegionParams`, whose
        // failure is the one throw that carries a member of its own —
        // `accepted` false at 2470 — and 285 is `GetSceneFromRegionParams`,
        // whose miss sets `error` and throws the same text the catch writes
        // back over it. The catch at 390–396 sits around both reads and sets
        // `rebooting` false before it rethrows, so either throw answers that
        // member too even before 290–292 write the three flags: 283's failure
        // keeps its `accepted` false and gains the flag, 285's miss and a cast
        // fault inside 2463–2464's condition — which set no member — gain it
        // alone. `check_region_params` is shared with bodies the pin's restart
        // catch never touches, so the member is added at these two call sites
        // and not in the fold.
        if region.is_none() {
            check_region_params(members).map_err(|mut throw| {
                throw
                    .members
                    .push(("rebooting".to_owned(), Value::Boolean(false)));
                throw
            })?;
            region = Some(
                self.region_for(members)
                    .map_err(|message| Throw {
                        members: vec![("rebooting".to_owned(), Value::Boolean(false))],
                        message,
                    })?
                    .0,
            );
        }
        // 288: the module read, which has no counterpart here. The pin gates the
        // cancel on its answer at 331 and re-reads it per scene at 384, so a
        // scene with no module is scheduled by nothing and still answers
        // `success` true; Ferroan's door is always attached, so every request
        // this body accepts schedules something and [TB429] has no face here.
        //
        // 290–292 set the three flags before the wait is read, so a throw from
        // it finds a table already carrying all three; the catch at 390–396 sets
        // `rebooting` false and rethrows, and the outer catch writes `success`
        // false and the message, so the reply is [`restart_rows`]' `(false,
        // false)` either way and the intermediate table is not carried.
        //
        // [TB429]: ../tranquillity-bugs/tb429-a-restart-with-no-module-reports-success.md
        // 294–329: the wait, in the request's own unit, or the cancel.
        let wait = restart_wait(members).map_err(|message| Throw {
            members: restart_rows(false, false),
            message,
        })?;
        let RestartWait::Seconds(mut seconds) = wait else {
            // 302 and 321: the cancel log, which the pin writes inside the
            // request's own branch and before 331's module test, so it runs
            // whether or not a module is there to abort. 331–337 then answer
            // `success` true and `rebooting` false and return, which is why 398's
            // log does not run. A cancel that finds nothing standing still answers
            // the same reply.
            //
            // The kind is named because the pin's two waits are two objects and
            // only one of them is the countdown 333 aborts: the shutdown's timer
            // is built inside its own method at 614 and nothing outside it can
            // reach it, so a restart cancel that dropped a standing shutdown
            // would undo an end the operator asked for. `kind` is the variant
            // this request would have scheduled at 375–387, `RestartShutsDown`
            // with the key set, so the cancel takes the restart's own countdown
            // back whatever door it reaches. [`Refusal`] is not in this reply:
            // 334–335 answer the same three members either way.
            let cancelled = crate::region_lifecycle::cancel(kind);
            // Q726: the pin's `AbortRestart` (`RestartModule.cs` 285–298) stops
            // the one `m_CountdownTimer` (46) whatever armed it — 333's call
            // reaches the same module 386 scheduled through and
            // `EstateManagementModule.cs` 783 arms for the viewer — so an
            // operator cancel stands a viewer-scheduled countdown down too, and
            // 333's text is the notification 291–292 sends to every root client
            // inside that same timer guard. Ferroan holds that timer as two
            // objects, the ladder above and the one-shot cancelled here, so the
            // guard reads both: the ladder answers for its own half and
            // `cancelled` carries this one. A cancel that found neither standing
            // stops nothing and tells nobody, as the pin's abort of a timer that
            // is not standing is.
            crate::estate_restart::abort(crate::estate_restart::ABORT_MESSAGE, cancelled);
            tracing::info!(
                target: "ferroan::remote-admin",
                cancelled,
                "[RADMIN]: Request to cancel restart."
            );
            return Ok(restart_rows(true, false));
        };
        // 339: the entry log, which the cancel path above never reaches.
        tracing::info!(
            target: "ferroan::remote-admin",
            "[RADMIN]: Request to restart Region."
        );
        // 341–373: the avatar count, and the delay it shortens to nothing.
        if self.startup.skip_delay_on_empty_region {
            // 343: the pin logs the count before it takes it.
            tracing::info!(
                target: "ferroan::remote-admin",
                "[RADMIN]: Counting affected avatars"
            );
            let avatars = self.restart_avatars(region).await;
            tracing::info!(
                target: "ferroan::remote-admin",
                "[RADMIN]: Avatars in region: {avatars}"
            );
            if avatars == 0 {
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "[RADMIN]: No avatars detected, shutting down without delay"
                );
                seconds = 0;
            }
        }
        // 375–387: the list, and the schedule. One scene means one entry, and
        // the key that set `restartAll` is the key that makes `RestartNow` run
        // the console's `shutdown`, so the two are one door each — and the door
        // is the `kind` named at 274–278, which the cancel above can also reach.
        let delay = match u64::try_from(seconds) {
            Ok(seconds) => Duration::from_secs(seconds),
            Err(_) => {
                // A negative countdown is refused here. The pin reaches it only
                // with avatars in the region — 134–141 restarts an empty one at
                // once — and `SkipDelayOnEmptyRegion` sets the count to zero at
                // 371, so a request that names no wait and an empty region does
                // not reach it either.
                return Err(Throw {
                    members: restart_rows(false, false),
                    message: DELAY_NEGATIVE.to_owned(),
                });
            }
        };
        if let Err(refusal) = crate::region_lifecycle::schedule(kind, delay) {
            return Err(Throw {
                members: restart_rows(false, false),
                message: refusal.to_string(),
            });
        }
        // 388: `success` true, and 398: the complete log.
        let rows = restart_rows(true, true);
        tracing::info!(
            target: "ferroan::remote-admin",
            "[RADMIN]: Restart Region request complete"
        );
        Ok(rows)
    }

    /// 586–611's walk: the notice the request asked for, to the scene the
    /// process hosts.
    ///
    /// The pin walks every scene and asks each for its `IDialogModule`, and a
    /// scene without one is skipped; a Ferroan listener with no region attached
    /// is the same manager holding no scene, so the walk reaches nobody and the
    /// wait is still held and the process still ends. A frame that refuses the
    /// question after the guard matched is logged and carried past, as Q691's
    /// two bodies carry a failed write past.
    async fn shutdown_walk(&self, notice: ShutdownNotice, message: &str) {
        let Some(frame) = self
            .region
            .as_ref()
            .and_then(|region| region.frame.as_ref())
        else {
            return;
        };
        let asked = match notice {
            // 595: `SendNotificationToUsersInRegion(UUID.Zero, "System", message)`,
            // whose two from-fields the implementation never reads.
            ShutdownNotice::Dialog => frame.admin_dialog(message.to_owned()),
            // 608: `SendGeneralAlert(message)`.
            ShutdownNotice::Alert => frame.admin_broadcast(message.to_owned()),
        };
        match asked {
            Ok(pending) => {
                let _walked = pending.wait().await.unwrap_or(0);
            }
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the shutdown notice could not reach the frame: {error}"
                );
            }
        }
    }

    /// 341–373's count: the root presences that are neither a child nor an NPC.
    ///
    /// `restartAll` walks every scene the manager holds and the other arm one,
    /// and a Ferroan region process hosts one scene, so both read the same list
    /// through [`RemoteAdmin::presence_rows`]. The pin's filter is
    /// `!sp.IsChildAgent && !sp.IsNPC` over `Scene.GetScenePresences()`, and
    /// [`PresenceRow::child`] is `IsChildAgent` (ScenePresence.cs 1001) and
    /// [`PresenceRow::kind`] `PresenceType` (130–137), so the count is the pin's
    /// and not `Scene.GetRootAgentCount`'s — that counter's walk includes root
    /// NPCs, which this one drops.
    ///
    /// Of the pin's two legs a test witnesses the first only. The seated round
    /// in this file's `p575c_rules` module counts a frame holding one root and
    /// one child and asserts one, so dropping `!row.child` reddens it; before
    /// that round asserted the count and not only the delay, a filter that
    /// dropped the child would have counted two, kept the minute and passed
    /// every assertion in it. Nothing seats an NPC on a test frame — the frame's
    /// NPC path is the inbound create P5.41 drives behind the NPC module's own
    /// gate — so `matches!(row.kind, PresenceType::User)` has no test that can
    /// fail, and the gap is recorded here and not in a document: it is the
    /// module's own shape and not a divergence from the pin.
    ///
    /// A listener with no region attached, and a frame that refuses the
    /// question, both count nobody. The pin's own answer for no presences is
    /// 134–141's "No avatars in region {0}, restarting now...", so counting
    /// nobody schedules the restart with no wait, which is the same outcome a
    /// stopped scene gets and the safer of the two readings for a count that
    /// only ever decides a delay.
    async fn restart_avatars(&self, region: Option<&AdminRegion>) -> i64 {
        let rows = self
            .presence_rows(region.and_then(|region| region.frame.as_ref()))
            .await
            // [`SCENE_NOT_RUNNING`] is the pin's answer for a lookup that found
            // no scene, and the count has no reply member to carry it: an
            // empty list reads zero, which is the pin's no-presence outcome.
            .unwrap_or_default();
        rows.iter()
            .filter(|row| !row.child && matches!(row.kind, ferroan_scene::npc::PresenceType::User))
            .count() as i64
    }

    /// `XmlRpcModifyRegionMethod` (1078–1125), registered as [`ADMIN_MODIFY_REGION`]:
    /// the estate's `PublicAccess`, then the two voice bits on every parcel.
    ///
    /// 1093–1094 read `public` through the plugin's `GetBoolean` (2507–2528) with
    /// the estate's current value as the default, so three answers differ: an
    /// absent key and an unreadable word both keep the value, while a member the
    /// deserializer boxes as null — a `<nil/>`, or an empty `<string></string>`,
    /// which [`Value::parse`] boxes as null too — reaches `.ToLower()` on a null
    /// and throws the null-reference text, which is case 50. The write is guarded
    /// by `RegionInfo.Persistent` at 1095, a flag a Ferroan region configuration
    /// does not carry; the store call goes when a store is configured and the
    /// region is linked to an estate, and lands nowhere otherwise, which is
    /// case 55's shape — the pin's non-persistent region changes its settings and
    /// stores nothing.
    ///
    /// 1098–1117 run only when the key is present, and reach the parcels through
    /// the frame's voice door, which ORs or AND-NOTs both bits and writes every
    /// parcel back through `UpdateLandObject` (1115). The pin's loop is
    /// synchronous, so the body waits for it: `regions.json`'s four voice cases
    /// read the flags after the call, and the two it records for `public` alone
    /// read `landdata_replaced` false, which is how the recording tells the two
    /// halves apart.
    async fn modify_region(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 1080: the entry log, before the lock at 1085.
        tracing::info!(
            target: "ferroan::remote-admin",
            "ModifyRegion: new request"
        );
        let _lock = self.request_guard().await;
        check_region_params(members)?;
        let (region, frame) = self.region_for(members).map_err(Throw::new)?;
        // 1093–1096: the estate. The default the pin reads is the settings
        // object's own current value, which here is the stored estate's, and
        // false for a region no estate links — the pin's fresh `EstateSettings`.
        let pool = self
            .create_context
            .as_ref()
            .and_then(|context| context.estate.as_ref());
        let estate = match pool {
            Some(pool) => match ferroan_scene::load_estate(pool, region.id).await {
                Ok(estate) => estate,
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the region's estate could not be read: {error}"
                    );
                    None
                }
            },
            None => None,
        };
        let current = estate.as_ref().is_some_and(|estate| estate.public_access);
        let public = crate::create_region::plugin_get_bool(members, "public", current)
            .map_err(Throw::new)?;
        if let (Some(pool), Some(mut estate)) = (pool, estate) {
            // 1096: `StoreEstateSettings`. The pin's guard is `Persistent`,
            // which this configuration does not carry, so the store call stands
            // in for it and a region with no store answers nothing.
            estate.public_access = public;
            if let Err(error) = ferroan_scene::write_estate(pool, &estate).await {
                return Err(Throw::new(format!(
                    "the region's estate could not be stored: {error}"
                )));
            }
        }
        // 1098: the voice half runs only when the key is present, `find` being
        // the `ContainsKey`, and the default the pin passes is `true` (1100).
        if find(members, "enable_voice").is_some() {
            let on = crate::create_region::plugin_get_bool(members, "enable_voice", true)
                .map_err(Throw::new)?;
            // 1101–1115: every parcel's two bits. The body waits for the frame's
            // answer and drops the parcel map, as [`Self::reset_land`] drops its
            // own: the pin's `UpdateLandObject` keeps the land rows in memory
            // and a production region's subscriptions persist them.
            match frame.set_parcels_voice(ferroan_scene::parcels::ParcelVoice { on }) {
                Ok(pending) => {
                    if pending.wait().await.is_err() {
                        tracing::warn!(
                            target: "ferroan::remote-admin",
                            "the region's parcels could not be written"
                        );
                        return Err(Throw::new(SCENE_NOT_RUNNING));
                    }
                }
                Err(_) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the region's parcels could not be requested"
                    );
                    return Err(Throw::new(SCENE_NOT_RUNNING));
                }
            }
        }
        let rows = vec![
            ("success".to_owned(), Value::Boolean(true)),
            ("region_name".to_owned(), Value::String(region.name.clone())),
            ("region_id".to_owned(), Value::Nil),
        ];
        // 1123: the complete log, inside the lock.
        tracing::info!(
            target: "ferroan::remote-admin",
            "ModifyRegion: request complete"
        );
        Ok(rows)
    }

    /// `XmlRpcRegionQueryMethod` (1934–1961), registered as [`ADMIN_REGION_QUERY`]:
    /// the region's health, flags and message.
    ///
    /// It is the one body of the four that takes no `m_requestLock` (1934–1961 has
    /// no `lock`), and the one whose `CheckRegionParams` at 1944 runs **outside**
    /// its try: a request with no usable region parameter reaches the plugin's
    /// catch and answers `success` false with `accepted` false, which is cases 29
    /// and 30, while a miss inside the try is caught at 1951–1954 and answered as
    /// a success carrying `error` as the null, which is cases 27 and 28.
    ///
    /// 1938–1941 initialise `health`, `flags` and `message` and set `success` true
    /// before the check, and 1957–1960 set them again after; the second write is
    /// the one that reaches the reply, and `message` is the empty string throughout
    /// because `Scene.GetHealth` (`Scene.cs` 6038–6114) assigns it at 6058 and
    /// never reassigns it. The three numbers are the frame's own reading, from the
    /// same arithmetic the pin runs; `regions.json` records 0/0/"" because the
    /// oracle's test scene never runs a heartbeat, and a live frame is not in
    /// startup. [docs/found/Q690.md](../../../docs/found/Q690.md) records that the
    /// reply's shape is what the recording fixes and those two numbers are not.
    async fn region_query(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        check_region_params(members)?;
        // 1938-1941 start the three readings at the pin's own zeros and 1957-1960
        // write them after the try either way, so a miss answers the zeros under
        // the null the catch wrote rather than dropping the members.
        let mut health = 0;
        let mut flags = 0;
        let mut message = String::new();
        let mut rows = Vec::new();
        match self.region_for(members) {
            Ok((_region, frame)) => {
                let read = frame.health().read();
                health = read.health;
                flags = read.flags;
                message = read.message.to_owned();
            }
            // 1953: the catch writes the null, and the body then answers success.
            Err(_) => rows.push(("error".to_owned(), Value::Nil)),
        }
        rows.push(("success".to_owned(), Value::Boolean(true)));
        rows.push(("health".to_owned(), Value::Integer(i64::from(health))));
        rows.push(("flags".to_owned(), Value::Integer(i64::from(flags))));
        rows.push(("message".to_owned(), Value::String(message)));
        Ok(rows)
    }

    /// `XmlRpcUserExistsMethod` (1264–1301), registered as [`ADMIN_EXISTS_USER`]:
    /// does an account with these two names exist, and when did it last log in.
    /// P5.76a1 (Q694a), the first of the five user bodies.
    ///
    /// The two names are checked first, in the order the array lists them
    /// (1272 → [`check_string_param`]), and then written back into the reply
    /// (1277–1278) before either service is reached — so a request that gets
    /// this far answers them whatever the accounts say, and a throw after this
    /// point still carries them, the way the pin's one `Hashtable` does.
    ///
    /// The account lookup is the connector's (1282): one `METHOD=getaccount`
    /// post carrying the scope, the first name and the last name. A null answer
    /// takes the 1284–1288 branch — `success` false and `lastlogin` 0, and **no
    /// `error` member** — and a null answer is a miss, an empty service URI, or
    /// a call that failed, because the connector's own catch hands its caller a
    /// null account (`UserAccountServicesConnector.cs` 364–400). A caller
    /// therefore cannot tell a free name from an account service that did not
    /// answer, which is the shape `create_region.rs` 497 already reads the same
    /// call as.
    ///
    /// An account takes the 1289–1298 branch: one `METHOD=getgriduserinfo` post
    /// for its principal id (1291), and `lastlogin` from the row's `Login` cell
    /// when the grid user service holds one (1293) or 0 when it holds no row
    /// (1295) — which is also what a failed call answers, the connector's catch
    /// returning null there too (`GridUserServicesConnector.cs` 220–237).
    /// `success` is written last (1297), after `lastlogin`; the reply's ordinal
    /// key order hides that, and the pin's own member order does not.
    ///
    /// Three quirks the recording carries. The reply key is `lastlogin`, while
    /// the doc comment at 1256 names `user_lastlogin`. The null-account branch
    /// writes no `error`, though 1260–1261 documents one. And the two names are
    /// echoed as the request spelled them, with no folding of its own: the
    /// account service's by-name query decides, and it folds to the culture
    /// (`UserAccountService.cs` 170–202).
    async fn user_exists(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 1266: the request line.
        tracing::info!(target: "ferroan::remote-admin", "UserExists: new request");
        // 1272 -> 2431-2446: the two names, in the order the array lists them.
        let first = check_string_param(members, "user_firstname")?;
        let last = check_string_param(members, "user_lastname")?;
        // 1277-1278: the reply carries the names as the request spelled them.
        let mut data = vec![
            ("user_firstname".to_owned(), Value::String(first.clone())),
            ("user_lastname".to_owned(), Value::String(last.clone())),
        ];
        // 1280: the scene's scope, the first of the three reads a null scene
        // reaches. A listener built without services is that scene, and 1280 is
        // where its null reference throws — after the names are already in the
        // reply, so they ride the throw.
        let Some(services) = self.services.as_ref() else {
            return Err(Throw {
                members: data,
                message: NULL_REFERENCE.to_owned(),
            });
        };
        // 1282: the account service, by name, in the scene's scope.
        let account = crate::grid::account_principal_by_name(
            &services.accounts_uri,
            services.scope_id,
            &first,
            &last,
        )
        .await;
        // 1284-1288: a null account. A failed call reads as null here, as the
        // connector's catch hands it to the pin; docs/found/Q694a.md records
        // how that differs from a scene whose service is null.
        let Ok(Some(principal)) = account else {
            data.push(("success".to_owned(), Value::Boolean(false)));
            data.push(("lastlogin".to_owned(), Value::Integer(0)));
            // 1300: the completion line.
            tracing::info!(
                target: "ferroan::remote-admin",
                "UserExists: request complete"
            );
            return Ok(data);
        };
        // 1291-1295: the grid user row's login, or the epoch's zero when the
        // service holds no row for the principal — which it also answers for a
        // call that failed.
        let lastlogin = match services.grid_user.login(principal).await {
            Ok(Some(seconds)) => i64::from(seconds),
            Ok(None) | Err(_) => 0,
        };
        data.push(("lastlogin".to_owned(), Value::Integer(lastlogin)));
        // 1297: `success`, written after `lastlogin` as the pin writes it.
        data.push(("success".to_owned(), Value::Boolean(true)));
        // 1300: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "UserExists: request complete"
        );
        Ok(data)
    }

    /// `XmlRpcAccessListClear` (1977–1997), registered as [`ADMIN_ACL_CLEAR`]:
    /// the region's estate allow list becomes empty.
    ///
    /// 1984 sets `success` true **before** the two checks at 1986 and 1989, so
    /// either throw reaches the catch at 232–239 with the member already written
    /// and the catch overwrites it false; the two `?` below drop it, which is
    /// the reply the pin answers either way. 1991 assigns
    /// `EstateSettings.EstateAccess = new UUID[]{}` — the property's setter, not
    /// one of `EstateSettings`'s own list methods — and 1993–1994 store the row
    /// when `RegionInfo.Persistent` is set. A Ferroan region configuration
    /// carries no such flag, so the store is Q723's admission, which admits
    /// nothing for a region the store holds no row for; the divergence is the
    /// one [docs/found/Q723.md](../../../docs/found/Q723.md) already records.
    ///
    /// The reply carries `success` and nothing else: this body writes no count
    /// member, unlike the add's and the remove's.
    async fn acl_clear(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 1979: the entry line, ahead of the checks.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Access List Clear Request"
        );
        check_region_params(members)?;
        let (_, frame) = self.region_for(members).map_err(Throw::new)?;
        // 1991, then 1993–1994 through the admission the door runs.
        self.estate_access_edit(frame, ferroan_scene::EstateAccessEdit::Clear)
            .await?;
        // 1996: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Access List Clear Request complete"
        );
        Ok(vec![("success".to_owned(), Value::Boolean(true))])
    }

    /// `XmlRpcAccessListAdd` (1999–2046), registered as [`ADMIN_ACL_ADD`]: the
    /// request's user names resolved to accounts, then the ids those accounts
    /// hold appended to the estate allow list.
    ///
    /// 2013's `Contains` is the deserializer's key test, so a `<nil/>` member is
    /// present: the cast at 2017 succeeds on a null and 2019's `.Values` is the
    /// null reference. Each element is boxed as a string at 2019, and 2021's
    /// `name.Split()` takes **no argument**, which parts the name at every
    /// whitespace character and keeps the empty entries — not at the space alone
    /// and not dropping them. `acl.json` witnesses both halves: a name whose two
    /// halves a tab joins parts into two names and resolves, while `"First  Last"`
    /// parts into `First`, an empty last name and `Last`, so the lookup goes out
    /// with the empty half and misses; `" First"` parts into an empty first name
    /// and `Last` and misses the same way. A name `Split` leaves one word leaves
    /// `parts[1]` out of range at 2022. The pin's own mis-parse;
    /// [docs/found/Q698.md](../../../docs/found/Q698.md) records it.
    ///
    /// 2023–2027 skip a null account — a miss and a failed call, the
    /// connector's catch handing the pin a null there too
    /// (`UserAccountServicesConnector.cs` 364–400). 2029–2037 copy the live
    /// list, append the ids it does not hold and count the new ones, so a
    /// repeated id counts once. None of `EstateSettings`'s rules runs on the
    /// pin's route: no 500 cap, no zero-id skip and no ban row taken away
    /// with the entry, the difference from the estate module's allow branch
    /// and the reason this body reaches [`TerrainFrame::estate_access_edit`] and not
    /// [`TerrainFrame::estate_access_delta`]. The cap alone this port carries onto
    /// that door; D-Q698 records it.
    ///
    /// 2038–2040 assign the array and store the row **inside** 2013's
    /// `Contains("users")`, which closes at 2041, so a request that names no
    /// `users` member writes neither the list nor the store and the door below
    /// is not run for it. `acl.json` records that on its own terms: "add with
    /// no users member" carries no estate service call, while "add an empty
    /// users struct" — present, so the branch runs — and "add a user who is on
    /// the list already" — which moves nothing — each carry one.
    ///
    /// The reply carries `added` and **no `success`** (2043), which is the one
    /// of the four access-list bodies that answers no `success` at all.
    async fn acl_add(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2001: the entry line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Access List Add Request"
        );
        check_region_params(members)?;
        let (region, frame) = self.region_for(members).map_err(Throw::new)?;
        let mut added = 0usize;
        if let Some(users) = find(members, "users") {
            let rows = match users {
                Value::Struct(rows) => rows,
                // 2017 on a `<nil/>`: the cast holds, and 2019's `.Values` is
                // the null reference.
                Value::Nil => return Err(Throw::new(NULL_REFERENCE.to_owned())),
                other => {
                    return Err(Throw::new(cast_fault(
                        other,
                        "System.Collections.Hashtable",
                    )));
                }
            };
            let mut ids = Vec::new();
            for (_, value) in rows {
                // 2019: `foreach (string name in users.Values)` boxes each
                // element, and a `<nil/>` element is the null `Split` throws on.
                let name = match value {
                    Value::String(text) => text.clone(),
                    Value::Nil => return Err(Throw::new(NULL_REFERENCE.to_owned())),
                    other => return Err(Throw::new(cast_fault(other, "System.String"))),
                };
                // 2021: `name.Split()`, the whitespace split above — every
                // whitespace character a part, the empty parts kept.
                let mut parts = name.split(|c: char| c.is_whitespace());
                let (Some(first), Some(last)) = (parts.next(), parts.next()) else {
                    return Err(Throw::new(INDEX_OUT_OF_RANGE.to_owned()));
                };
                // 2015 and 2016: the scene's account service, read for every
                // lookup, so a listener built without services is the null the
                // first one throws on — and an empty `users` struct with no
                // service answers `added` 0, as the pin's loop that never runs
                // does.
                let Some(services) = self.services.as_ref() else {
                    return Err(Throw::new(NULL_REFERENCE.to_owned()));
                };
                // 2022: a miss and a failed call are both the null account 2023
                // skips.
                if let Ok(Some(principal)) = crate::grid::account_principal_by_name(
                    &services.accounts_uri,
                    services.scope_id,
                    first,
                    last,
                )
                .await
                {
                    ids.push(principal);
                    // 2026: the pin's debug line, the name as the request spelled
                    // it and the region's own name.
                    tracing::debug!(
                        target: "ferroan::remote-admin",
                        "adding \"{name}\" to ACL for \"{}\"",
                        region.name
                    );
                }
            }
            // 2029–2037: the live list, the appends and the count.
            added = self
                .estate_access_edit(frame, ferroan_scene::EstateAccessEdit::Add(ids))
                .await?;
        }
        // 2043: `responseData["added"] = addedUsers;`, and no `success`.
        let data = vec![("added".to_owned(), Value::Integer(added as i64))];
        // 2045: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Access List Add Request complete"
        );
        Ok(data)
    }

    /// `XmlRpcAccessListRemove` (2048–2096), registered as [`ADMIN_ACL_REMOVE`]:
    /// the request's user names resolved to accounts, then the ids those accounts
    /// hold taken off the estate allow list.
    ///
    /// The shape is [`Self::acl_add`]'s down to the same whitespace `Split` at
    /// 2071 and the same null-account skip at 2073–2076, and three things differ.
    /// There is no per-account debug line. 2078–2086 removes through
    /// `List.Remove`, which takes the **first** occurrence and is silent on a
    /// miss, so an id the list holds once and the request names twice is removed
    /// once and counted once, as `acl.json` records. And the reply carries
    /// `removed` (2092) **and** `success` true (2093), in that order — the
    /// ordinal sort hides it, and the pin's own member order does not. The
    /// store guard is the same shape at 2062, closing at 2090 with 2088–2089
    /// inside it, so a request naming no `users` stores nothing here either.
    async fn acl_remove(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2050: the entry line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Access List Remove Request"
        );
        check_region_params(members)?;
        let (_, frame) = self.region_for(members).map_err(Throw::new)?;
        let mut removed = 0usize;
        if let Some(users) = find(members, "users") {
            let rows = match users {
                Value::Struct(rows) => rows,
                Value::Nil => return Err(Throw::new(NULL_REFERENCE.to_owned())),
                other => {
                    return Err(Throw::new(cast_fault(
                        other,
                        "System.Collections.Hashtable",
                    )));
                }
            };
            let mut ids = Vec::new();
            for (_, value) in rows {
                let name = match value {
                    Value::String(text) => text.clone(),
                    Value::Nil => return Err(Throw::new(NULL_REFERENCE.to_owned())),
                    other => return Err(Throw::new(cast_fault(other, "System.String"))),
                };
                // 2071: `name.Split()`, the whitespace split [`Self::acl_add`]
                // records.
                let mut parts = name.split(|c: char| c.is_whitespace());
                let (Some(first), Some(last)) = (parts.next(), parts.next()) else {
                    return Err(Throw::new(INDEX_OUT_OF_RANGE.to_owned()));
                };
                let Some(services) = self.services.as_ref() else {
                    return Err(Throw::new(NULL_REFERENCE.to_owned()));
                };
                if let Ok(Some(principal)) = crate::grid::account_principal_by_name(
                    &services.accounts_uri,
                    services.scope_id,
                    first,
                    last,
                )
                .await
                {
                    ids.push(principal);
                }
            }
            // 2078–2087: the live list, the removals and the count.
            removed = self
                .estate_access_edit(frame, ferroan_scene::EstateAccessEdit::Remove(ids))
                .await?;
        }
        // 2092–2093: `removed`, then `success`.
        let data = vec![
            ("removed".to_owned(), Value::Integer(removed as i64)),
            ("success".to_owned(), Value::Boolean(true)),
        ];
        // 2095: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Access List Remove Request complete"
        );
        Ok(data)
    }

    /// `XmlRpcAccessListList` (2098–2127), registered as [`ADMIN_ACL_LIST`]:
    /// every id on the estate allow list, each with the account's two names.
    ///
    /// 2110 reads the live list and 2113–2121 read one account per id through
    /// `GetUserAccount(scopeID, user)`, skipping the nulls — which is a miss, a
    /// failed call the connector's catch answers null, and an id the account
    /// service holds no account for. The entry is keyed by the id's own text and
    /// carries `FirstName + " " + LastName` (2119), so an account whose two names
    /// are both empty still answers a member holding one space.
    ///
    /// The reply carries `users` (2123) and `success` true (2124). The pin's
    /// `Hashtable` enumerates in a per-process hash order, so the members go out
    /// in ordinal key order as every reply here does.
    async fn acl_list(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2100: the entry line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Access List List Request"
        );
        check_region_params(members)?;
        let (_, frame) = self.region_for(members).map_err(Throw::new)?;
        let allowed = self.estate_allowed(frame).await?;
        let mut users = Vec::new();
        for id in &allowed {
            // 2115 and 2116: the scene's scope and its account service, read per
            // id, so a listener built without services is the null the first
            // lookup throws on — and a region holding an empty list answers the
            // empty `users` struct either way.
            let Some(services) = self.services.as_ref() else {
                return Err(Throw::new(NULL_REFERENCE.to_owned()));
            };
            // 2117–2120: a null account is skipped.
            if let Ok(Some((first, last))) =
                crate::grid::account_name(&services.accounts_uri, services.scope_id, *id).await
            {
                users.push((id.to_string(), Value::String(format!("{first} {last}"))));
            }
        }
        // 2123–2124: `users`, then `success`.
        let data = vec![
            ("users".to_owned(), Value::Struct(ordinal(users))),
            ("success".to_owned(), Value::Boolean(true)),
        ];
        // 2126: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Access List List Request complete"
        );
        Ok(data)
    }

    /// `XmlRpcEstateReload` (2129–2143), registered as [`ADMIN_ESTATE_RELOAD`]:
    /// every scene's estate settings replaced by a fresh read of the store.
    ///
    /// 2134 comments the request struct out, so the body takes **no** region
    /// parameter and runs no [`check_region_params`]: a request with neither
    /// `region_id` nor `region_name` reloads like any other, and the only thing
    /// the parameter checks reach is [`Self::check`]'s own cast of `Params[0]`.
    /// `SceneManager.ForEachScene` (`SceneManager.cs` 519–524) walks the loaded
    /// scenes, and a region process hosts one.
    ///
    /// Two of the pin's own gaps are reproduced rather than repaired. The
    /// service is read inside the loop with no null guard, so a region with no
    /// estate store answers the null-reference text — and a listener with no
    /// scene never reaches the read and answers `success` true. And what the
    /// read answers is assigned with no guard either. Every shipped
    /// configuration names the in-process service (`Standalone.ini` 37–38, and
    /// its three siblings, `[EstateDataStore] LocalServiceModule`), which
    /// forwards to the configured store, and that store answers a default
    /// `EstateSettings` when no row matches and `create` is false —
    /// `SQLiteEstateData.DoLoad` 108–163 reads no row and creates nothing, and
    /// wires `OnSave` at 111 whatever it read — so the access-list bodies' store
    /// call would create the row. The connector that answers null on an empty
    /// reply (`EstateDataConnector.cs` 174–204) is in the tree and no shipped
    /// configuration names it. Ferroan's model is a value, not a reference: a
    /// region the store holds no row for installs a fresh `EstateInfo`, which is
    /// the default the pin installs, and admits no store write where the pin's
    /// wired object would create one;
    /// [docs/found/Q698.md](../../../docs/found/Q698.md) records the difference.
    ///
    /// The body is **not** `Scene.ReloadEstateData` (`Scene.cs` 6319–6332),
    /// which the estate handler's `update_estate` action reaches: it logs on a
    /// null load and clears every parcel environment when the override bit
    /// flips, and 2137 calls neither. The assignment alone is
    /// [`TerrainFrame::swap_estate`].
    async fn estate_reload(
        &self,
        _members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 2131: the entry line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Estate Reload Request"
        );
        // 2136–2138: the loop over the manager's scenes. No scene is no
        // iteration, and the store is never read.
        let Some(region) = self
            .region
            .as_ref()
            .and_then(|region| region.frame.as_ref().map(|frame| (region, frame)))
        else {
            tracing::info!(
                target: "ferroan::remote-admin",
                "Estate Reload Request complete"
            );
            return Ok(vec![("success".to_owned(), Value::Boolean(true))]);
        };
        let (region, frame) = region;
        // 2137: `m_application.EstateDataService`, read inside the loop and
        // unguarded. `None` is the null service
        // [`crate::create_region::CreateContext::estate`] already records.
        let Some(pool) = self
            .create_context
            .as_ref()
            .and_then(|context| context.estate.as_ref())
        else {
            return Err(Throw::new(NULL_REFERENCE.to_owned()));
        };
        // 2137: `LoadEstateSettings(s.RegionInfo.RegionID, false)` — the second
        // argument is `create`, and the pin passes false, so a region the store
        // holds no row for answers null and nothing is created.
        let loaded = ferroan_scene::load_estate(pool, region.id)
            .await
            .map_err(|error| {
                Throw::new(format!("the region's estate could not be read: {error}"))
            })?;
        let (estate, base) = match loaded {
            Some(row) => (ferroan_scene::EstateInfo::from_stored(&row), Some(row)),
            // The pin assigns the null; see the doc above.
            None => (ferroan_scene::EstateInfo::default(), None),
        };
        // 2137: the assignment, on the frame thread, and with it the row every
        // later estate write overlays onto (Q723).
        let pending = frame
            .swap_estate(estate, base)
            .map_err(|_| Throw::new(SCENE_NOT_RUNNING))?;
        pending
            .wait()
            .await
            .map_err(|_| Throw::new(SCENE_NOT_RUNNING))?;
        // 2140: `responseData["success"] = true`.
        let data = vec![("success".to_owned(), Value::Boolean(true))];
        // 2142: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Estate Reload Request complete"
        );
        Ok(data)
    }

    /// `XmlRpcRefreshSearch` (2310–2334), registered as [`ADMIN_REFRESH_SEARCH`]:
    /// the scene's search module asked to refresh.
    ///
    /// This build has no search module — Phase 6 owns it — so 2322's
    /// `RequestModuleInterface<ISearchModule>()` answers null on every request
    /// and the 2330 branch is the answer the body gives, which is also what
    /// `acl.json` records for the pin's own fixture scene, a scene holding no
    /// module for the same reason. P5.77b registers the name with that answer;
    /// the refresh itself is not built here.
    fn refresh_search(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2312: the entry line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Refresh Search Request"
        );
        // 2317–2320: the two checks, which is all the region reaches.
        check_region_params(members)?;
        self.region_for(members).map_err(Throw::new)?;
        // 2330: `responseData["success"] = false`.
        let data = vec![("success".to_owned(), Value::Boolean(false))];
        // 2333: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Refresh Search Request complete"
        );
        Ok(data)
    }

    /// `XmlRpcRefreshMap` (2336–2363), registered as [`ADMIN_REFRESH_MAP`]: the
    /// scene's map image module asked to draw and post this region's tile.
    ///
    /// 2348–2360 ask for the module and, when the scene holds one, run
    /// `UploadMapTile` through `Util.FireAndForget` and answer `success` true
    /// (2355); a scene holding none answers `success` false (2359).
    /// [`MapImageService::request`] is the same fire-and-forget — a permit on the
    /// worker's own notify, which no caller waits for — and its
    /// [`crate::map_upload::Trigger::Disabled`] is the module off, which
    /// `MapImageServiceModule.AddRegion` (130–133) answers by registering no
    /// interface at all.
    ///
    /// [`crate::map_upload::Trigger::Busy`] is Ferroan's own refusal and not the
    /// pin's: `MapImageServiceModule.UploadMapTile` (194) has no guard, so a
    /// request arriving while one draws starts a second upload and still answers
    /// true, where this build's worker refuses the second draw and reports
    /// `mapupload.busy`. The reply follows the pin, which tests only whether the
    /// module is there.
    fn refresh_map(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2338: the entry line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Refresh Map Request"
        );
        check_region_params(members)?;
        self.region_for(members).map_err(Throw::new)?;
        // 2348–2354: the module, and the upload when the scene holds one.
        let success = match self.services.as_ref() {
            // A listener built without services is a scene holding no module.
            None => false,
            Some(services) => match services.map_image.request() {
                crate::map_upload::Trigger::Disabled => false,
                crate::map_upload::Trigger::Accepted | crate::map_upload::Trigger::Busy => true,
            },
        };
        // 2355 or 2359: `success`, true or false.
        let data = vec![("success".to_owned(), Value::Boolean(success))];
        // 2362: the completion line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Refresh Map Request complete"
        );
        Ok(data)
    }

    /// The allow-list edit's frame door (P5.77b, Q698): the frame thread runs the
    /// pin's one list operation over the live estate model, admits Q723's store
    /// write and answers the count the pin's reply carries. A frame the region
    /// has stopped answers [`SCENE_NOT_RUNNING`], Ferroan's own message in the
    /// shape the pin's catch writes for a method that threw (232–239); the pin's
    /// body runs beside the scene it writes and cannot meet this.
    async fn estate_access_edit(
        &self,
        frame: &TerrainFrame,
        edit: ferroan_scene::EstateAccessEdit,
    ) -> Result<usize, Throw> {
        let pending = frame
            .estate_access_edit(edit)
            .map_err(|_| Throw::new(SCENE_NOT_RUNNING))?;
        pending
            .wait()
            .await
            .map_err(|_| Throw::new(SCENE_NOT_RUNNING))
    }

    /// The live estate allow list (P5.77b, Q698), through the frame's own
    /// request-shaped reading of `Scene.RegionInfo`. The same refusal as
    /// [`Self::estate_access_edit`] for a frame the region has stopped.
    async fn estate_allowed(&self, frame: &TerrainFrame) -> Result<Vec<Uuid>, Throw> {
        let pending = frame
            .region_info_state()
            .map_err(|_| Throw::new(SCENE_NOT_RUNNING))?;
        let (model, _) = pending
            .wait()
            .await
            .map_err(|_| Throw::new(SCENE_NOT_RUNNING))?;
        Ok(model.estate.allowed)
    }

    /// The checks the pin runs before the body, in its order, answering the
    /// request struct the body reads (224).
    fn check<'a>(
        &self,
        request: &'a MethodCall,
        caller: IpAddr,
        data: &mut Vec<(String, Value)>,
    ) -> Result<&'a [(String, Value)], String> {
        // 224: the first parameter must be the request struct. A parameter that
        // is missing or of another type throws here, before any check runs, and
        // the reply then carries only `success` and `error`. The no-parameters
        // case reads the appended `IPEndPoint`, which a `const` holds so the
        // borrow outlives the call whatever the parameters hold.
        const ENDPOINT: Value = Value::Endpoint;
        let first = request.params.first().unwrap_or(&ENDPOINT);
        let members = match first {
            Value::Struct(members) => members,
            Value::Nil => {
                // A `<nil/>` parameter casts to a null `Hashtable`, so the cast
                // at 224 succeeds and `CheckStringParameters`' `Contains` at
                // 2435 throws instead. The message is .NET's null-reference
                // text, which `auth.json` records under "the first parameter is
                // nil" rather than Ferroan reading it.
                return Err("Object reference not set to an instance of an object.".to_owned());
            }
            other => {
                return Err(format!(
                    "Unable to cast object of type '{0}' to type 'System.Collections.Hashtable'.",
                    other.clr_type()
                ));
            }
        };
        // 226 -> 2431-2446: the password key must be present and not empty.
        let password = match members.iter().find(|(key, _)| key == "password") {
            None => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err("missing string parameter password".to_owned());
            }
            // 2435 then 2440: the key present with a null value — a `<nil/>`
            // member, or an empty `<string></string>` or bare `<value></value>`,
            // which the deserializer boxes as the null like the nil does (the
            // parse arms record why) — so `Contains` is true and `(string)null`
            // does not throw at 228 either. The throw is `String.IsNullOrEmpty(null)`
            // at 2440, which gives the same message and the same `accepted` member
            // for both faces. `auth.json` records them under "the password member
            // is nil" and "the password is empty", and neither is the cast fault
            // the next arm answers: only a value that is neither null nor a string
            // boxes as something `(string)` refuses.
            Some((_, Value::Nil)) => {
                data.push(("accepted".to_owned(), Value::Boolean(false)));
                return Err("parameter password is empty".to_owned());
            }
            Some((_, Value::String(text))) => text,
            Some((_, other)) => {
                return Err(format!(
                    "Unable to cast object of type '{0}' to type 'System.String'.",
                    other.clr_type()
                ));
            }
        };
        // 228 -> 244-259: the address list first, then the password.
        let address = caller.to_string();
        if !self.allowed.is_empty() && !self.allowed.contains(&address) {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "Unauthorized access blocked from IP {address}"
            );
            data.push(("accepted".to_owned(), Value::Boolean(false)));
            return Err("not authorized".to_owned());
        }
        if !self.password.is_empty() && password != &self.password {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "Wrong password, blocked access from IP {address}"
            );
            data.push(("accepted".to_owned(), Value::Boolean(false)));
            return Err("wrong password".to_owned());
        }
        Ok(members)
    }

    /// `XmlRpcAlertUserMethod` (401–432), registered as [`ADMIN_ALERT_USER`]:
    /// one `AlertMessagePacket` to one root presence's viewer.
    ///
    /// The pin's order decides the reply's members. Both reads at 408–409 run
    /// before `accepted` is set at 411: a value that is neither text nor
    /// `<nil/>` throws the cast fault into the catch at 232–239 with no
    /// `accepted` in the reply, while an absent key reads the `Hashtable`
    /// indexer's null and goes on as the empty text (the face `messages.json`
    /// records for `agent_id` is `Invalid agent_id` with the flag set). The
    /// parse at 413 answers `success` false with `Invalid agent_id` for text
    /// it refuses, and the root lookup at 421 —
    /// `SceneManager.TryGetRootScenePresence` (469–481), which requires a
    /// non-child presence — answers `User not found or not online` on a miss.
    /// A presence the frame finds answers `success` true; an NPC root answers
    /// it too, because `NPCAvatar.SendAlertMessage` (NPCAvatar.cs 920–922) is
    /// an empty override and the packet lands nowhere.
    async fn alert_user(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 408–409: both reads before the flag. A `<nil/>` member and an
        // absent key alike cast to null and read as the empty text, which
        // fails the parse below — `messages.json` records both faces
        // answering `Invalid agent_id` with the flag set, the parse
        // refusing the null the same way it refuses the empty string.
        let agent_id = required_string(members, "agent_id")?;
        let message = required_string(members, "message")?;
        let mut data = vec![("accepted".to_owned(), Value::Boolean(true))];
        // 413: OpenMetaverse's `UUID.TryParse`, whose nineteen probed spellings
        // `crate::xmlrpc::try_parse_uuid` carries; the same callee
        // (`XMLRPCModule.cs` 707) the probe fixture recorded them from.
        let Some(agent) = try_parse_uuid(&agent_id) else {
            // 414–419: the flag stands, `success` is false, and the log line
            // carries the caller's own two texts, bounded through [`sample`].
            tracing::info!(
                target: "ferroan::remote-admin",
                "alert to agent got invalid uuid: {}: {}",
                sample(&agent_id),
                sample(&message)
            );
            data.push(("success".to_owned(), Value::Boolean(false)));
            data.push((
                "error".to_owned(),
                Value::String("Invalid agent_id".to_owned()),
            ));
            return Ok(data);
        };
        // 421: the root lookup. A listener with no region, or a region whose
        // scene has not loaded, holds no presences, so the lookup answers its
        // miss text — what the pin answers when its manager holds no scene.
        let frame = self
            .region
            .as_ref()
            .and_then(|region| region.frame.as_ref());
        let Some(frame) = frame else {
            tracing::info!(
                target: "ferroan::remote-admin",
                "Fail to send alert to not found agent {}: {}",
                sample(&agent_id),
                sample(&message)
            );
            data.push(("success".to_owned(), Value::Boolean(false)));
            data.push((
                "error".to_owned(),
                Value::String("User not found or not online".to_owned()),
            ));
            return Ok(data);
        };
        // 423: `sp.ControllingClient.SendAlertMessage(message)` — the door's
        // walk to that one viewer's feed, which the region glue encodes as
        // packet 134. The text is cut to one recipient's bound first
        // ([`bounded_message`]); the feed builder re-applies the pin's own
        // 255-byte rule, so the wire bytes are the pin's either way.
        //
        // A frame that refused or stopped between the guard above and this
        // request has no answer of the pin's — its manager holds the scene or
        // the lookup misses — so the failure rides the catch shape as
        // Ferroan's own message, which docs/found/Q691.md records, with the
        // error logged where the reply cannot carry it. The pin's own
        // equivalent is a send that throws inside 423, which the same catch
        // at 232–239 answers — and that catch leaves the members the body
        // set standing, so the `accepted` true at 411 rides the throw here
        // too rather than being dropped with the local.
        let found = match frame.admin_alert_user(agent, bounded_message(&message)) {
            Ok(pending) => match pending.wait().await {
                Ok(found) => found,
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the alert to {agent} could not reach the frame: {error}"
                    );
                    return Err(Throw {
                        members: data,
                        message: SCENE_NOT_RUNNING.to_owned(),
                    });
                }
            },
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the alert to {agent} could not reach the frame: {error}"
                );
                return Err(Throw {
                    members: data,
                    message: SCENE_NOT_RUNNING.to_owned(),
                });
            }
        };
        match found {
            true => {
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "Sent alert to agent {}: {}",
                    sample(&agent_id),
                    sample(&message)
                );
                data.push(("success".to_owned(), Value::Boolean(true)));
            }
            // 429–430: the lookup missed — the presence is not there, or it
            // is a child, which `TryGetRootScenePresence` refuses (469–481).
            false => {
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "Fail to send alert to not found agent {}: {}",
                    sample(&agent_id),
                    sample(&message)
                );
                data.push(("success".to_owned(), Value::Boolean(false)));
                data.push((
                    "error".to_owned(),
                    Value::String("User not found or not online".to_owned()),
                ));
            }
        }
        Ok(data)
    }

    /// `XmlRpcAlertMethod` (434–456), registered as [`ADMIN_BROADCAST`]: one
    /// `AlertMessagePacket` to every root presence of every scene.
    ///
    /// The reply is the pin's whole answer — `accepted` and `success` true, no
    /// count. 441 reads the message before the flags at 444–445: a non-text
    /// value throws into the catch with no `accepted`, and an absent key
    /// reads the indexer's null, which the walk carries as the empty text
    /// (`messages.json` records the delivery it answers). The walk at
    /// 447–453 reaches every scene's `IDialogModule.SendGeneralAlert`
    /// (DialogModule.cs 112–118), which is
    /// `m_scene.ForEachRootClient(client => client.SendAlertMessage(message))`:
    /// the root, non-deleted presences, NPCs included, their empty
    /// `NPCAvatar.SendAlertMessage` (920–922) sending nothing. The pin's walk
    /// catches a per-presence exception and moves on, so a walk that reaches
    /// nobody still answers `success` true; a Ferroan frame that stopped
    /// answers the same, logged.
    async fn broadcast(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        let message = required_string(members, "message")?;
        tracing::info!(
            target: "ferroan::remote-admin",
            "Broadcasting: {}",
            sample(&message)
        );
        let data = vec![
            ("accepted".to_owned(), Value::Boolean(true)),
            ("success".to_owned(), Value::Boolean(true)),
        ];
        if let Some(frame) = self
            .region
            .as_ref()
            .and_then(|region| region.frame.as_ref())
        {
            // 450–452: `SendGeneralAlert(message)` per scene — the door's walk
            // to every root presence's viewer feed, packet 134 each. The
            // walked count is not a reply member; the door returns it for the
            // frame's own tests, and the body drops it as the pin drops it.
            match frame.admin_broadcast(bounded_message(&message)) {
                Ok(pending) => {
                    let _walked = pending.wait().await.unwrap_or(0);
                }
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the broadcast could not reach the frame: {error}"
                    );
                }
            }
        }
        Ok(data)
    }

    /// `XmlRpcDialogMethod` (458–481), registered as [`ADMIN_DIALOG`]: one
    /// `AgentAlertMessagePacket` to every root presence of every scene.
    ///
    /// The reply is `accepted` and `success` true, as [`RemoteAdmin::broadcast`]
    /// 's is, and the walk is `IDialogModule.SendNotificationToUsersInRegion`
    /// (DialogModule.cs 189–195), which is
    /// `m_scene.ForEachRootClient(client => client.SendAgentAlertMessage(message, false))`
    /// — the modal flag false, the "/" rule the feed builder owns. 466–467
    /// read the message and the `from` before the flags at 470–471: a
    /// non-text value throws into the catch with no `accepted`. The `from`
    /// text itself is read and then dropped: the pin passes it into
    /// `SendNotificationToUsersInRegion` and that implementation never reads
    /// it, which `messages.json` records by delivering the alert to every
    /// root whatever the `from` says.
    ///
    /// The message's null is the one face this body treats differently from
    /// the other two: a `<nil/>` member, an absent key and an empty
    /// `<string></string>` member alike read the null — the pinned
    /// deserializer boxes an empty string element as null (its `_text` is
    /// reset at every `<value>` start and assigned only when a text node set
    /// it), so the wire has no empty-text message face at all — and the null
    /// reaches `LLClientView.SendAgentAlertMessage` (3232–3244), whose
    /// `message.StartsWith` at 3237 dereferences it. The per-presence catch
    /// (SceneGraph.cs 1457–1464) swallows the null reference, so the walk
    /// delivers nothing to anybody and the reply keeps both flags. Ferroan
    /// follows that outcome — a null message skips the walk — and
    /// `messages.json`'s "the message is the empty text" case records the
    /// face on both walks. [TB395](../../../docs/tranquillity-bugs/tb395-sendagentalertmessage-dereferences-a-null-message.md)
    /// records the dereference.
    async fn dialog(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 466: the message, as the null-or-text face above decides.
        let message = match find(members, "message") {
            None | Some(Value::Nil) => None,
            Some(value) => Some(cast_string(value)?.to_owned()),
        };
        // 467: the `from`, read and dropped — the pin's own null reads as
        // the empty text here and reaches nothing.
        let _from = required_string(members, "from")?;
        tracing::info!(
            target: "ferroan::remote-admin",
            "Broadcasting: {}",
            sample(message.as_deref().unwrap_or_default())
        );
        let data = vec![
            ("accepted".to_owned(), Value::Boolean(true)),
            ("success".to_owned(), Value::Boolean(true)),
        ];
        if let (Some(text), Some(frame)) = (
            message.as_deref(),
            self.region
                .as_ref()
                .and_then(|region| region.frame.as_ref()),
        ) {
            match frame.admin_dialog(bounded_message(text)) {
                Ok(pending) => {
                    let _walked = pending.wait().await.unwrap_or(0);
                }
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the dialog could not reach the frame: {error}"
                    );
                }
            }
        }
        Ok(data)
    }

    /// `XmlRpcGetOpenSimVersion` (2365–2375), registered as
    /// [`ADMIN_GET_OPENSIM_VERSION`]: the version text and `success` true.
    ///
    /// The body reads no request data at all — not even the flag the other
    /// four set — so its reply is `version` and `success`. The pin answers
    /// `m_openSimVersion`, which `Initialise` set to
    /// `openSim.GetVersionText()` (86): `ServerBase.cs` 766–769's
    /// `Version: {m_version} (SIM-0.3/0.8)`, the two constants being
    /// `VersionInfo.SimulationServiceVersionSupportedMin/Max` (VersionInfo.cs
    /// 78–79), which `0.3f` and `0.8f` write in any culture. Ferroan answers
    /// its own build text in the pin's layout, per the Q435 answer 5 reading
    /// `docs/found/Q460.md` records; the divergence, including the pin's
    /// 48-character padding of `m_version` which Ferroan does not carry, is
    /// docs/found/Q691.md's.
    async fn version(&self) -> Result<Vec<(String, Value)>, Throw> {
        Ok(vec![
            ("version".to_owned(), Value::String(opensim_version_text())),
            ("success".to_owned(), Value::Boolean(true)),
        ])
    }

    /// `XmlRpcGetAgentCount` (2377–2400), registered as
    /// [`ADMIN_GET_AGENT_COUNT`]: the root-agent count of the region a
    /// `region_id` or a `region_name` names.
    ///
    /// 2384 calls [`RemoteAdmin::region_for`]'s two helpers in the pin's order:
    /// `CheckRegionParams` (2460–2473) first, whose failure is the one throw
    /// that carries a member — `accepted` false at 2470, which the catch at
    /// 232–239 does not clear — and then `GetSceneFromRegionParams`
    /// (2475–2505), whose miss sets `error` and throws the same text, so the
    /// catch writes it back over itself. A scene the lookup finds answers
    /// `count` — `scene.GetRootAgentCount()` (Scene.cs 5703–5705), the
    /// `m_numRootAgents` counter that includes root NPCs — and `success` true.
    /// The reply carries no `accepted` on that path: the pin never sets it
    /// here.
    async fn agent_count(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 2384: `CheckRegionParams` first, whose failure is the one throw that
        // carries a member into the reply, then `GetSceneFromRegionParams`.
        check_region_params(members)?;
        // The frame the lookup named: `region_for` answers the miss text for
        // a region the manager does not hold, so what it returns is the
        // loaded scene itself. The identity beside it is the count body's own
        // region and it reads no member off it.
        let (_region, frame) = self.region_for(members)?;
        match frame.admin_agent_count() {
            Ok(pending) => match pending.wait().await {
                Ok(count) => Ok(vec![
                    // `GetRootAgentCount()` returns an `int`, which the
                    // serializer writes as `<i4>` (Scene.cs 5703–5705).
                    ("count".to_owned(), Value::Integer(i64::from(count))),
                    ("success".to_owned(), Value::Boolean(true)),
                ]),
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the agent count could not be read from the frame: {error}"
                    );
                    Err(Throw::new(SCENE_NOT_RUNNING))
                }
            },
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the agent count could not be read from the frame: {error}"
                );
                Err(Throw::new(SCENE_NOT_RUNNING))
            }
        }
    }

    /// The presences one scene holds, as [`PresenceRow`] (Q693, P5.76).
    ///
    /// `None` is the region's own "the manager holds no scene" — the pin's two
    /// root lookups walk `GetScenes()` (`SceneManager.cs` 471 and 507) and find
    /// nothing, so the caller answers its own not-found text and not an empty
    /// list. A scene that refuses the question after the guard matched one, or
    /// fails to answer, carries [`SCENE_NOT_RUNNING`] the way Q691's count body
    /// does: the pin has no state this answers, and an empty list would cut the
    /// rows silently.
    ///
    /// The wait is the frame's own: [`TerrainFrame::presence_rows`] posts onto
    /// the frame's request channel and answers a `Pending` whose wait ends when
    /// the frame answers or stops, so no caller blocks on the frame thread
    /// itself and no task or thread is started per call. The channel is the
    /// frame's unbounded one, `mpsc::channel()` in `frame/scene_open.rs` with
    /// every request type riding it, so neither its depth nor the wait carries a
    /// deadline; `docs/found/Q665.md` records why a bound on it is the frame's
    /// story rather than any one row's, and leaves it to a frame-capacity round.
    async fn presence_rows(
        &self,
        frame: Option<&Arc<TerrainFrame>>,
    ) -> Result<Vec<PresenceRow>, Throw> {
        let Some(frame) = frame else {
            return Ok(Vec::new());
        };
        // No bound rides this read: the agent list is one frame round trip and
        // no delivery follows it, so there is nothing for a slot to travel to
        // (`im.grid-inflight` counts the grid message handler's, Q868).
        let read = match frame.presence_rows(None) {
            Ok(pending) => pending.wait().await,
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the agent list could not be read from the frame: {error}"
                );
                return Err(Throw::new(SCENE_NOT_RUNNING));
            }
        };
        match read {
            Ok(read) => Ok(read.rows),
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the agent list could not be read from the frame: {error}"
                );
                Err(Throw::new(SCENE_NOT_RUNNING))
            }
        }
    }

    /// `XmlRpcGetAgentsMethod` (2145–2208), registered as `admin_get_agents`
    /// (140): the region's presences as one region row of agent rows.
    ///
    /// Every member the pin adds is a `ToString()` of the value it reads, so
    /// every one is an XML-RPC `<string>` — the position, the look and the
    /// velocity are float texts (2182–2194), the three flags are `True` and
    /// `False` (2196–2198), the type is `User` or `Npc` (2178), and the ids and
    /// the parcel are uuid texts (2177, 2179). The reply is re-ordered into
    /// ordinal key order at every level, not only at the top, because each of
    /// the pin's three `Hashtable`s enumerates in its own per-process order.
    ///
    /// The list carries no cap of its own and cuts nothing silently: every
    /// presence the frame holds is a row. What bounds it is the region's own
    /// avatar limit and not a new one here — `region.root-agents` admits at most
    /// 40 root sessions (`RegionSettings.AgentLimit`), and a child admission
    /// holds one of `region.dispatch-children`' 61 child places while it runs —
    /// so the answer is bounded before it is built. That is the answer to the
    /// row's open question about a reply cap: no cap of its own, and the
    /// region's own avatar limit is the bound.
    async fn get_agents(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 2150–2153: `includeChildren` starts false. A member named
        // `include_children` is cast to a string and `bool.TryParse`d, and a
        // text that does not parse leaves it false — `TryParse` writes false to
        // its out parameter when it refuses — so an unreadable value is the
        // default rather than a failure. A `<nil/>` member casts to null and
        // `bool.TryParse(null, …)` refuses the same way.
        let include_children = match find(members, "include_children") {
            None | Some(Value::Nil) => false,
            Some(Value::String(text)) => dotnet_bool_parse(text),
            Some(other) => return Err(Throw::new(cast_fault(other, "System.String"))),
        };
        // 2155–2156: `GetSceneFromRegionParams`. Unlike the walk and count
        // bodies this one calls no `CheckRegionParams` first, so a request with
        // no region parameter reaches the throw at 2502 and not 2471's.
        let (region, frame) = self.region_for(members)?;
        let rows = self.presence_rows(Some(frame)).await?;
        let mut agents = Vec::with_capacity(rows.len());
        for row in &rows {
            // 2172–2173: a child agent is skipped unless the caller asked for
            // them. `IsChildAgent` is the flag (`ScenePresence.cs` 1001), not
            // the frame's wider "not root" test, which also covers a presence
            // that has not arrived yet.
            if row.child && !include_children {
                continue;
            }
            // 2176–2198, in the pin's own member set. `Lookat` is the stored
            // camera at axis with Z dropped and normalised (648–655), which
            // `PresenceRow::look_at` already holds; `currentParcelUUID` is
            // the pin's `UUID.Zero` field initial (`ScenePresence.cs` 197)
            // when the frame holds no parcel for the presence, and its
            // `.ToString()` spells that nil uuid the way 2179 does.
            agents.push(Value::Struct(ordinal(vec![
                ("name".to_owned(), Value::String(row.name.clone())),
                ("id".to_owned(), Value::String(row.uuid.to_string())),
                (
                    "type".to_owned(),
                    Value::String(presence_type_text(row.kind).to_owned()),
                ),
                (
                    "current_parcel_id".to_owned(),
                    Value::String(row.parcel.unwrap_or_else(Uuid::nil).to_string()),
                ),
                (
                    "pos_x".to_owned(),
                    Value::String(float_text(row.position[0])),
                ),
                (
                    "pos_y".to_owned(),
                    Value::String(float_text(row.position[1])),
                ),
                (
                    "pos_z".to_owned(),
                    Value::String(float_text(row.position[2])),
                ),
                (
                    "lookat_x".to_owned(),
                    Value::String(float_text(row.look_at[0])),
                ),
                (
                    "lookat_y".to_owned(),
                    Value::String(float_text(row.look_at[1])),
                ),
                (
                    "lookat_z".to_owned(),
                    Value::String(float_text(row.look_at[2])),
                ),
                (
                    "vel_x".to_owned(),
                    Value::String(float_text(row.velocity[0])),
                ),
                (
                    "vel_y".to_owned(),
                    Value::String(float_text(row.velocity[1])),
                ),
                (
                    "vel_z".to_owned(),
                    Value::String(float_text(row.velocity[2])),
                ),
                (
                    "is_flying".to_owned(),
                    Value::String(dotnet_bool_text(row.flying).to_owned()),
                ),
                (
                    "is_sat_on_ground".to_owned(),
                    Value::String(dotnet_bool_text(row.sit_ground).to_owned()),
                ),
                (
                    "is_sat_on_object".to_owned(),
                    Value::String(dotnet_bool_text(row.sat_on_object).to_owned()),
                ),
            ])));
        }
        // 2158–2165 and 2206–2207: one region row, `name` and `id` on it before
        // the walk and `agents` after, then `success`. `Scene.Name` is the
        // configured name (2164) and `RegionID.ToString()` the region's own id
        // (2165), both from the identity [`RemoteAdmin::region_for`] matched.
        Ok(vec![
            (
                "regions".to_owned(),
                Value::Array(vec![Value::Struct(ordinal(vec![
                    ("name".to_owned(), Value::String(region.name.clone())),
                    ("id".to_owned(), Value::String(region.id.to_string())),
                    ("agents".to_owned(), Value::Array(agents)),
                ]))]),
            ),
            ("success".to_owned(), Value::Boolean(true)),
        ])
    }

    /// `XmlRpcTeleportAgentMethod` (2210–2263), registered as
    /// `admin_teleport_agent` (141).
    ///
    /// The reply is `success` true for every agent the two lookups find and for
    /// every destination this region cannot carry, and a throw for every
    /// request that names none: 2261's own comment is the pin's — "We have no
    /// way of telling the failure of the actual teleport". What the teleport
    /// does after that belongs to the frame's door and the circuit's seat
    /// (Q482c), which own the presence check, the packets and the hop; this
    /// body resolves the agent, reads the position and the look the pin
    /// defaults to, and hands the spec over.
    ///
    /// `fixtures/remote-admin/agents.json` records the fifteen faces and Q693a
    /// replays them: `the_agents_and_the_teleport_answer_the_recording` in
    /// `crates/ferroan-region/tests/remote_admin.rs` drives all twenty-nine of
    /// the file's cases through this body and the list's, over a frame seated
    /// from the file's own `presences` block, and compares each reply byte for
    /// byte. The frame-driven tests in `p576_rules` are the weaker claim beside
    /// that replay: they name the cases they agree with and assert the pin's own
    /// texts without reading the fixture.
    async fn teleport_agent(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 2220–2245: the name pair first when both keys are present, then the
        // id, then the throw at 2245. The two lookups reach root presences only
        // — `SceneManager.TryGetRootScenePresence` 469–480 requires
        // `!IsChildAgent` through `TryGetSceneRootPresence`, and
        // `TryGetRootScenePresenceByName` 505–517 requires it of the presence
        // the name match returned.
        let named = match (
            find(members, "agent_first_name"),
            find(members, "agent_last_name"),
        ) {
            (Some(first), Some(last)) => Some((dotnet_to_string(first)?, dotnet_to_string(last)?)),
            _ => None,
        };
        // The scene both lookups walk (2224 and 2238, each behind
        // `GetScenes()`). A listener with no region — a test's, or a region
        // whose scene has not loaded — holds no presences, so every lookup
        // below answers its not-found text, which is what the pin answers when
        // its manager holds no scene.
        let region = self.region.as_ref();
        let rows = self
            .presence_rows(region.and_then(|region| region.frame.as_ref()))
            .await?;
        let row = if let Some((first, last)) = named {
            // `SceneGraph.GetScenePresence(firstName, lastName)` 1027–1037
            // compares the two parts with `StringComparison.CurrentCultureIgnoreCase`
            // and returns the first match; `TryGetRootScenePresenceByName` then
            // tests that one presence and moves to the next *scene* when it is a
            // child. With one scene a child that matches the name first is
            // therefore the answer the lookup fails on, even where a root behind
            // it carries the same name — `agents.json`'s "the child presence is
            // not a root the teleport can take" records it. The comparison is
            // ASCII-folded here and not with the pin's culture, and the faces the
            // two rules part on are measured in the decision row
            // D-Q693-the-agent-name-pair-folds-ascii-where-the-pin-reads-the-culture.
            let found = rows.iter().find(|row| {
                row.first.eq_ignore_ascii_case(&first) && row.last.eq_ignore_ascii_case(&last)
            });
            match found {
                Some(row) if !row.child => row.clone(),
                _ => {
                    return Err(Throw::new(format!(
                        "No agent found with agent_first_name {first} and agent_last_name {last}"
                    )));
                }
            }
        } else if let Some(raw) = find(members, "agent_id") {
            // 2231–2241: the id is a real `(string)` cast, unlike the two name
            // parts above, which are `.ToString()` on whatever the member holds.
            let raw = cast_string(raw)?;
            // 2235: `UUID.TryParse`, which [`try_parse_uuid`] is — OpenMetaverse's
            // own rule, probed on all nineteen spellings — and the throw at 2236
            // quotes the caller's own text, the one place in the two bodies where
            // it does. The `(UUID)(string)` cast at 2482 is the looser
            // constructor [`construct_uuid_option`] reads, and
            // [`RemoteAdmin::region_for`] uses that one.
            let Some(id) = try_parse_uuid(raw) else {
                return Err(Throw::new(format!(
                    "agent_id {raw} does not have the correct id format"
                )));
            };
            match rows.iter().find(|row| row.uuid == id && !row.child) {
                Some(row) => row.clone(),
                // 2241: the pin prints the parsed id, not the caller's text.
                None => {
                    return Err(Throw::new(format!(
                        "No agent with agent_id {id} found in this simulator"
                    )));
                }
            }
        } else {
            return Err(Throw::new(
                "No agent_id or agent_first_name and agent_last_name parameters specified",
            ));
        };

        // 2248–2249: `region_name` is read only when the key is present. An
        // absent key and a `<nil/>` member both leave the pin's `regionName`
        // null, and so does an empty or whitespace-only `<string></string>`,
        // whose text the deserializer captures as none; all three read alike.
        let region_name = optional_string(members, "region_name")?;
        // 2251–2256: `ParseFloat` 2413–2429 defaults each component to the
        // presence's own value, and a text that does not parse throws rather
        // than defaulting — `agents.json`'s "pos_x is not a float". `pos` and
        // `lookAt` are declared bare at 2217, so every one of the six
        // components is assigned here.
        let position = [
            parse_float(members, "pos_x", row.position[0])?,
            parse_float(members, "pos_y", row.position[1])?,
            parse_float(members, "pos_z", row.position[2])?,
        ];
        let look_at = [
            parse_float(members, "lookat_x", row.look_at[0])?,
            parse_float(members, "lookat_y", row.look_at[1])?,
            parse_float(members, "lookat_z", row.look_at[2])?,
        ];

        // 2258–2259 → `Scene.RequestTeleportLocation` (Scene.cs 5382–5420) with
        // `Constants.TeleportFlags.ViaLocation` (16). The destination leg has
        // three faces in the recording and Ferroan answers each as the pin
        // answers it where it can.
        let Some(region) = region else {
            // Unreachable: `rows` is empty without a region, so the lookup above
            // has already answered its not-found text. The arm answers the
            // pin's own reply rather than panicking on an outside request.
            return Ok(vec![("success".to_owned(), Value::Boolean(true))]);
        };
        let Some(name) = region_name.as_deref() else {
            // `agents.json`'s "no region name at all" and "the region name is
            // empty" both record the pin throwing
            // `Object reference not set to an instance of an object.` out of
            // the name resolution, before any transfer, and answering `success`
            // false. The null `regionName` reaches `RegionURI(null)`, which is
            // invalid, and the plugin's catch at 232–239 writes the text over;
            // which line inside the resolution throws the recording does not say
            // and docs/found/Q693.md does not claim it. Ferroan reproduces the
            // reply, which is the observable, and teleports nothing.
            tracing::info!(
                target: "ferroan::remote-admin",
                "admin_teleport_agent: the request names no region; the pin's name resolution throws"
            );
            return Err(Throw::new(NULL_REFERENCE));
        };
        if name != region.name {
            // 5406–5416: any other name goes to `GridService.GetRegionByName`,
            // which for the recording's two-region scene resolves and teleports
            // ("the region name is another region's", whose transfer line
            // carries a non-zero handle). A Ferroan request handler holds no
            // grid read — the review history refuses one for the circuit's own
            // inline lookups — and a standalone region's local grid table holds
            // only the region it hosts, so nothing resolves here: Ferroan
            // teleports nothing and sends no packet, and the reply is the pin's
            // either way because 2261 says the method cannot tell. The pin's
            // own `TeleportFailed` sentence for a zero handle is the circuit's
            // surface (Q482c), not this row's.
            tracing::info!(
                target: "ferroan::remote-admin",
                "admin_teleport_agent: region '{name}' is not this region; no teleport is requested"
            );
            return Ok(vec![("success".to_owned(), Value::Boolean(true))]);
        }
        // 5403–5405: a name that is this region's own takes the region's own
        // handle, so the landing is inside the region and the door's
        // `WithinRegion` variant carries no handle of its own.
        let Some(frame) = region.frame.as_ref() else {
            // Unreachable for the same reason as the arm above: no frame, no
            // rows, and the lookup has already answered.
            return Err(Throw::new(SCENE_NOT_RUNNING));
        };
        match frame.server_teleport(
            row.uuid,
            ServerTeleport::WithinRegion {
                position,
                look_at,
                flags: TELEPORT_FLAG_VIA_LOCATION,
            },
        ) {
            Ok(pending) => match pending.wait().await {
                // The door's refusal is the pin's silent return: a null or
                // deleted presence answers nothing (`Scene.cs` 5391–5393), and
                // a seat that is absent or full drops the command with the
                // cause reported through its own limit id. Neither reaches the
                // reply, which 2261 says cannot tell.
                Ok(Ok(())) => {}
                Ok(Err(refusal)) => {
                    tracing::info!(
                        target: "ferroan::remote-admin",
                        "admin_teleport_agent: the teleport for {} was not queued: {refusal:?}",
                        row.uuid
                    );
                }
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "admin_teleport_agent: the frame stopped before it answered the teleport for {}: {error}",
                        row.uuid
                    );
                }
            },
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "admin_teleport_agent: the frame refused the teleport for {}: {error}",
                    row.uuid
                );
            }
        }
        Ok(vec![("success".to_owned(), Value::Boolean(true))])
    }

    /// `XmlRpcLoadHeightmapMethod` (483–519, Pin10 `7dbaf74dd6`), registered
    /// as `admin_load_heightmap` (134), P5.77a (Q734): the heightmap the
    /// `filename` member names, loaded — a URL through [`crate::admin_fetch`],
    /// otherwise a file — through the Q733 and Q215 terrain readers
    /// ([`crate::terrain_formats`]) and installed through the frame's door.
    /// The readers are the single ones: no second decoder lives here, and the
    /// fetch is the bounded one commit 2 added.
    ///
    /// The pin's shape: the request line (485), `CheckStringParameters` for
    /// `filename` (497), `CheckRegionParams` (498), the scene lookup
    /// (500–501), `accepted` true (507), the `LoadHeightmap` helper (509 →
    /// 2665–2698), `success` true (511) and the completion line twice — the
    /// helper's (2695) and the method's (518) — both of which fire. The
    /// helper's own `TryGetScene` (2669–2675) and module lookup (2677–2678)
    /// are redundant against the body's scene lookup: [`RemoteAdmin::region_for`]
    /// answers the miss and the frame is the module, so its miss log (2673)
    /// and its "terrain module not available" throw (2678) are unreachable
    /// here; `docs/found/Q734.md` records both.
    ///
    /// The pin carries no lock and no catch in this method: a loader
    /// exception propagates to `InvokeXmlRpcMethod`'s catch (232–239) with
    /// `accepted` already set, which is what [`accepted_throw`] carries.
    async fn load_heightmap(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 485: the request line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Load height maps request started"
        );
        // 497: `CheckStringParameters` for `filename`.
        let file = check_string_param(members, "filename")?;
        // 498: `CheckRegionParams` — the fold the count body carries
        // (2460–2473).
        check_region_params(members)?;
        // 500–501: `GetSceneFromRegionParams`; the module the helper looks
        // up (2677–2678) is this frame.
        let (_region, frame) = self.region_for(members)?;
        // 505: the file text; 507: `accepted` rides every throw from here.
        // 2667: the terrain line, logged inside the helper before its branch.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Terrain Loading: {file}"
        );
        if admin_fetch::is_absolute_url(&file) {
            // 2679–2688: the URL branch. The pin logs the URL line (2681),
            // creates a `Uri` (2683) whose false arm does nothing silently —
            // unreachable here, because the predicate above is the parse and
            // the fetch parses the same name — then takes everything after
            // the last `/` as the file type (2686), query string and all, and
            // streams it (2687). The fetch is [`crate::admin_fetch`]'s,
            // bounded where the pin bounds its headers only; the divergences
            // are recorded in `docs/found/Q734.md`.
            tracing::info!(
                target: "ferroan::remote-admin",
                "Terrain path is URL"
            );
            let file_type = match file.rfind('/') {
                Some(at) => &file[at + 1..],
                None => &file[..],
            };
            let bytes = admin_fetch::fetch(&file)
                .await
                .map_err(|error| accepted_throw(error.to_string()))?;
            let decoded = terrain_formats::decode_from_stream(file_type, &bytes)
                .map_err(|error| decode_error(error, file_type, true))?;
            // 462: the merge into the live channel — this path carries no
            // size gate — and the frame's null channel stands in for the
            // null-reference the pin's `m_channel.Merge` would throw.
            let pending = frame
                .admin_install_heightmap(HeightmapInstall::Merge(decoded))
                .map_err(|error| {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the heightmap merge could not be posted to the frame: {error}"
                    );
                    accepted_throw(SCENE_NOT_RUNNING)
                })?;
            match pending.wait().await {
                Ok(Ok(())) => {
                    // 472: the module's success line, naming the file type
                    // its two-argument overload forwarded (440–443).
                    tracing::info!(
                        target: "ferroan::remote-admin",
                        "[TERRAIN]: File ({file_type}) loaded successfully"
                    );
                }
                Ok(Err(refusal)) => return Err(install_refusal(refusal)),
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the heightmap merge could not be read from the frame: {error}"
                    );
                    return Err(accepted_throw(SCENE_NOT_RUNNING));
                }
            }
        } else {
            // 2690–2692: the file branch. The size gate (366–371) is the
            // frame's, and its verdict is the pin's throw wrapped at 387–391
            // with its own log line; the assignment (373–374) waits for the
            // run loop's drain, so this body answers the gate's verdict, not
            // the applied map.
            let decoded = terrain_formats::load_from_file(&file)
                .map_err(|error| decode_error(error, &file, false))?;
            let (width, height) = (decoded.width(), decoded.height());
            let pending = frame
                .admin_install_heightmap(HeightmapInstall::Replace(decoded))
                .map_err(|error| {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the heightmap install could not be posted to the frame: {error}"
                    );
                    accepted_throw(SCENE_NOT_RUNNING)
                })?;
            match pending.wait().await {
                Ok(Ok(())) => {
                    // 372: the debug line the pin logs between the gate and
                    // the assignment; 393: the module's success line, after
                    // its lock.
                    tracing::debug!(
                        target: "ferroan::remote-admin",
                        "[TERRAIN]: Loaded terrain, wd/ht: {width}/{height}"
                    );
                    tracing::info!(
                        target: "ferroan::remote-admin",
                        "[TERRAIN]: File ({file}) loaded successfully"
                    );
                }
                Ok(Err(refusal)) => return Err(install_refusal(refusal)),
                Err(error) => {
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "the heightmap install could not be read from the frame: {error}"
                    );
                    return Err(accepted_throw(SCENE_NOT_RUNNING));
                }
            }
        }
        // 2695 and 518: the completion line twice — the pin logs the same
        // text in the helper and in the method, and both fire on success.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Load height maps request complete"
        );
        tracing::info!(
            target: "ferroan::remote-admin",
            "Load height maps request complete"
        );
        // 507 + 511: `accepted` and `success`.
        Ok(vec![
            ("accepted".to_owned(), Value::Boolean(true)),
            ("success".to_owned(), Value::Boolean(true)),
        ])
    }

    /// `XmlRpcSaveHeightmapMethod` (521–556, Pin10 `7dbaf74dd6`), registered
    /// as `admin_save_heightmap` (135), P5.77a (Q734): the region's live
    /// heightmap written to the `filename` member through the Q733 terrain
    /// writer ([`crate::terrain_formats`]), read through the frame's snapshot
    /// door.
    ///
    /// The pin's shape: the request line (523), the two checks (530–531), the
    /// scene lookup (533–534), the terrain line (539), `accepted` true (541),
    /// the module lookup whose "terrain module not available" throw (543–544)
    /// is unreachable against this frame, `SaveToFile` (546), `success` true
    /// (548) and the completion line (555). The save carries no lock and no
    /// catch of its own: the module's catch takes `IOException` only
    /// (420–423), logs it and falls through to the failure line (425–426), so
    /// a caught write failure still answers `success` true — the missing
    /// parent's `DirectoryNotFoundException` included, which extends
    /// `IOException` — and the one exception the catch does not take,
    /// `UnauthorizedAccessException` (a `SystemException`), propagates with
    /// `accepted` already set, which is what [`accepted_throw`] carries.
    async fn save_heightmap(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 523: the request line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Save height maps request started"
        );
        // 530: `CheckStringParameters` for `filename`.
        let file = check_string_param(members, "filename")?;
        // 531: `CheckRegionParams`.
        check_region_params(members)?;
        // 533–534: `GetSceneFromRegionParams`; the region's name rides the
        // module's two log lines (415 and 425–426).
        let (region, frame) = self.region_for(members)?;
        // 538–539: the terrain line, before the write runs.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Terrain Saving: {file}"
        );
        // 541: `accepted` rides every throw from here. 546: `SaveToFile`
        // reads `m_channel` (406–427), whose Ferroan counterpart is the
        // frame's snapshot: the pin's module always holds a channel after
        // `AddRegion` (243–250), and a Ferroan region whose store holds no
        // terrain row answers the null reference the pin's gate (412) would
        // throw on a null channel; `docs/found/Q734.md` records both.
        let pending = frame.admin_heightmap_snapshot().map_err(|error| {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "the heightmap snapshot could not be read from the frame: {error}"
            );
            accepted_throw(SCENE_NOT_RUNNING)
        })?;
        let map = match pending.wait().await {
            Ok(Some(map)) => map,
            Ok(None) => return Err(accepted_throw(NULL_REFERENCE)),
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the heightmap snapshot could not be read from the frame: {error}"
                );
                return Err(accepted_throw(SCENE_NOT_RUNNING));
            }
        };
        // 546: the write. The writer answers the one exception the pin's
        // catch does not take (420) — `UnauthorizedAccessException`, a
        // `SystemException` — as its .NET text, which travels verbatim; every
        // caught `IOException`, the missing parent's `DirectoryNotFoundException`
        // included, is the `Io` arm's message.
        match terrain_formats::save_to_file(&file, &map) {
            Ok(terrain_formats::FileSave::Saved) => {
                // 415: the success line, after the write.
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "[TERRAIN]: Saved terrain from {} to {file}",
                    region.name
                );
            }
            Ok(terrain_formats::FileSave::Io(message)) => {
                // 420–423: the catch logs the write's own message...
                tracing::error!(
                    target: "ferroan::remote-admin",
                    "[TERRAIN]: Unable to save to {file}, {message}"
                );
                // ...and falls through to the failure line at 425–426.
                save_failure_line(&region.name, &file);
            }
            Ok(terrain_formats::FileSave::Unsupported) => {
                // 412: the extension the name carries has no writer in the
                // table, so the walk falls through to the failure line with
                // the pin's own extension list (426).
                save_failure_line(&region.name, &file);
            }
            Err(error) => {
                // The pin's throw text the catch does not take: the writer
                // answers it verbatim, `IoText` included (`error.rs`'s own
                // doc names this site).
                return Err(accepted_throw(error.to_string()));
            }
        }
        // 548 + 555: `success` rides the failure lines too — the pin's catch
        // swallows the write failure and the method ends at 548 either way.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Save height maps request complete"
        );
        Ok(vec![
            ("accepted".to_owned(), Value::Boolean(true)),
            ("success".to_owned(), Value::Boolean(true)),
        ])
    }

    /// `XmlRpcLoadXMLMethod` (1829–1881, Pin10 `7dbaf74dd6`), registered as
    /// `admin_load_xml` (151), P5.77a (Q734): the wrapper — the pin's request
    /// line (1831), its `m_requestLock` (1836) and its catch (1872–1877) —
    /// with the body itself in [`Self::load_xml_body`]. The completion line
    /// (1879) sits inside the `lock` block after the try/catch, so a rethrow
    /// skips it; the success-only shape follows.
    async fn load_xml(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 1831: the request line, before the lock — the one line the lock
        // does not cover.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Load XML Administrator Request"
        );
        // 1836: the pin's lock, which covers the checks, the source read, the
        // frame answer and the completion line below. This is the only one of
        // the four P5.77a bodies that takes one.
        let _lock = self.request_lock.lock().await;
        match self.load_xml_body(members).await {
            Ok(rows) => {
                // 1879: the completion line, inside the lock and on success
                // alone — the rethrow above it skips the line as the pin's
                // does.
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "Load XML Administrator Request complete"
                );
                Ok(rows)
            }
            Err(Throw {
                members: mut thrown,
                message,
            }) => {
                // 1872–1877: the catch writes both false and rethrows; the
                // members the body set before it threw stand.
                thrown.push(("loaded".to_owned(), Value::Boolean(false)));
                thrown.push(("switched".to_owned(), Value::Boolean(false)));
                Err(Throw {
                    members: thrown,
                    message,
                })
            }
        }
    }

    /// The load body (1840–1870): the two checks, the version switch, the
    /// source the serialiser's reader reaches, the whole-document charge and
    /// the frame's walk. The walk is answered within this request — unlike
    /// the heightmap install, the XML load holds no borrowed map, so the
    /// frame loop applies it before answering and the body answers the load's
    /// own verdict.
    async fn load_xml_body(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 1840: `CheckStringParameters` for `filename`.
        let filename = check_string_param(members, "filename")?;
        // 1841: `CheckRegionParams`.
        check_region_params(members)?;
        // 1843–1844: `GetSceneFromRegionParams`.
        let (_region, frame) = self.region_for(members)?;
        // 1846: the filename text, checked non-empty at 1840. 1848:
        // `switched` rides the success and the catch clears it.
        // 1850–1854: the version, the raw `(string)` cast.
        let version = xml_version(members)?;
        // 1856–1868: the switch — 1859 loads the original format, 1863 the
        // XML2 format, and 1867 the default arm answers the throw.
        let format = xml_format(&version)?;
        // The source, per version: v1's gate (`SceneXmlLoader.cs` 49) is a
        // case-sensitive `http:` prefix or a file that exists, and neither
        // answers the throw at 78; v2's reader (235–240) carries no gate and
        // opens the name with `XmlTextReader`, whose string constructor
        // resolves it as a URI: the `http` and `https` schemes are fetched, a
        // `file:` scheme loads the file it names, and every other name stands
        // as the path it is. Both fetches are [`crate::admin_fetch`]'s,
        // bounded where the pin bounds its headers only; the divergences are
        // recorded in `docs/found/Q734.md`. A fetch failure answers the plain
        // throw, not [`accepted_throw`]: this method never writes `accepted`,
        // which the two heightmap bodies set before their work (507 and 541),
        // and the wrapper's catch writes both members false on any throw.
        let document = match format {
            SceneXmlFormat::Original => {
                if filename.starts_with("http:") {
                    admin_fetch::fetch(&filename)
                        .await
                        .map_err(|error| Throw::new(error.to_string()))?
                } else if std::path::Path::new(&filename).is_file() {
                    read_xml_file(&filename)?
                } else {
                    // 78: neither source.
                    return Err(Throw::new(format!(
                        "Could not open file {filename} for reading"
                    )));
                }
            }
            SceneXmlFormat::Xml2 => {
                if admin_fetch::is_http_url(&filename) {
                    admin_fetch::fetch(&filename)
                        .await
                        .map_err(|error| Throw::new(error.to_string()))?
                } else {
                    read_xml_file(&xml2_source(&filename))?
                }
            }
        };
        // The charge: Ferroan's own bound (the pin parses with none), under
        // its own limit id, before the frame parses a node.
        if document.len() > MAX_SCENE_XML_BYTES {
            ferroan_diag::refuse(
                REMOTE_ADMIN_SCENE_XML_BYTES,
                Kind::Hard,
                MAX_SCENE_XML_BYTES as u64,
                document.len() as u64,
                "remote-admin",
            );
            return Err(Throw::new(format!(
                "the scene XML document is {} bytes, past the remote-admin.scene-xml-bytes bound",
                document.len()
            )));
        }
        // 1859/1863 → `SceneManager.cs` 236–240 and 261–265, thin
        // forwarders to the serialiser; the frame's walk is it.
        let pending = frame.admin_load_xml(document, format).map_err(|error| {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "the scene XML document could not be loaded through the frame: {error}"
            );
            Throw::new(SCENE_NOT_RUNNING)
        })?;
        match pending.wait().await {
            Ok(Ok(())) => Ok(vec![
                // 1848 + 1870.
                ("switched".to_owned(), Value::Boolean(true)),
                ("loaded".to_owned(), Value::Boolean(true)),
            ]),
            Ok(Err(SceneXmlLoadRefusal::NullNode)) => {
                // The v1 reset walk dereferences every node it reads
                // (`SceneXmlLoader.cs` 44–80, whose `newIDS` reset at 65 is
                // the pin's null crash); the v2 walk skips its nulls
                // (`SceneGraph.cs` 446–450), so only v1 answers this, and
                // the pin's runtime answers it as the null reference.
                Err(Throw::new(NULL_REFERENCE))
            }
            Ok(Err(SceneXmlLoadRefusal::Parse(text))) => {
                // The parser's text stands as the reply's error; the pin's
                // `XmlException` texts vary by reader, and cases 37 and 38
                // record the pin's prose beside Ferroan's parser's own as a
                // standing divergence pinned by label (`docs/found/Q734.md`
                // names both sides).
                Err(Throw::new(text))
            }
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the scene XML document could not be loaded through the frame: {error}"
                );
                Err(Throw::new(SCENE_NOT_RUNNING))
            }
        }
    }

    /// `XmlRpcSaveXMLMethod` (1883–1932, Pin10 `7dbaf74dd6`), registered as
    /// `admin_save_xml` (152), P5.77a (Q734): the wrapper — the pin's request
    /// line (1885), its catch (1924–1929) and its success-only completion
    /// line (1931) — with the body in [`Self::save_xml_body`]. The save takes
    /// no lock: the pin's `m_requestLock` covers the load method only (1836).
    async fn save_xml(&self, members: &[(String, Value)]) -> Result<Vec<(String, Value)>, Throw> {
        // 1885: the request line.
        tracing::info!(
            target: "ferroan::remote-admin",
            "Received Save XML Administrator Request"
        );
        match self.save_xml_body(members).await {
            Ok(rows) => {
                // 1931: the completion line, on success alone.
                tracing::info!(
                    target: "ferroan::remote-admin",
                    "Save XML Administrator Request complete"
                );
                Ok(rows)
            }
            Err(Throw {
                members: mut thrown,
                message,
            }) => {
                // 1924–1929: the catch writes both false and rethrows.
                thrown.push(("saved".to_owned(), Value::Boolean(false)));
                thrown.push(("switched".to_owned(), Value::Boolean(false)));
                Err(Throw {
                    members: thrown,
                    message,
                })
            }
        }
    }

    /// The save body (1890–1922): the two checks, the version switch, the
    /// frame's walk and the serialiser's own write of the document the walk
    /// answers.
    async fn save_xml_body(
        &self,
        members: &[(String, Value)],
    ) -> Result<Vec<(String, Value)>, Throw> {
        // 1890: `CheckStringParameters` for `filename`.
        let filename = check_string_param(members, "filename")?;
        // 1891: `CheckRegionParams`.
        check_region_params(members)?;
        // 1893–1896: `GetSceneFromRegionParams`. 1898: the filename text.
        // 1900: `switched` rides the success and the catch clears it.
        let (_region, frame) = self.region_for(members)?;
        // 1902–1906: the version, the same raw cast the load body carries.
        let version = xml_version(members)?;
        // 1908–1920: the switch — 1911 saves the original format, 1915 the
        // XML2 format, and 1919 the default arm answers the throw.
        let format = xml_format(&version)?;
        // 1911/1915 → `SceneManager.cs` 224–228 and 246–250, thin
        // forwarders to the serialiser; the frame's walk writes the
        // document's text.
        let pending = frame.admin_save_xml(format).map_err(|error| {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "the scene XML document could not be saved through the frame: {error}"
            );
            Throw::new(SCENE_NOT_RUNNING)
        })?;
        let document = match pending.wait().await {
            Ok(document) => document,
            Err(error) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the scene XML document could not be saved through the frame: {error}"
                );
                return Err(Throw::new(SCENE_NOT_RUNNING));
            }
        };
        // The serialiser's own write: `SavePrimsToXml` (82–101) and
        // `SavePrimListToXml2` (166–185), both a `FileStream(fileName,
        // FileMode.Create)` over the text. The open's two exception shapes
        // leave as .NET's own texts — the pin's bare catch (1924–1929) takes
        // both, where the heightmap save's catch (420) takes only
        // `IOException` — and every other errno is the bare strerror text;
        // the blocking write follows [`crate::create_region`]'s own
        // precedent.
        std::fs::write(&filename, document.as_bytes())
            .map_err(|error| Throw::new(xml_write_failure(&error, &filename)))?;
        // 1922: `saved`.
        Ok(vec![
            ("switched".to_owned(), Value::Boolean(true)),
            ("saved".to_owned(), Value::Boolean(true)),
        ])
    }

    /// `GetSceneFromRegionParams` (2475–2505): the region a `region_id` or a
    /// `region_name` names and the scene it holds, or the pin's throw text.
    ///
    /// The two come back together because the pin's `Scene` carries both: the
    /// identity answers the lookup and the `name`/`RegionID` members
    /// `XmlRpcGetAgentsMethod` reports (2164–2165), and the frame holds the
    /// presences (Q693). The count body (Q691) reads only the second.
    ///
    /// The pin walks every scene the simulator hosts through
    /// `SceneManager.TryGetScene` (363–371), a dictionary hit on the id or on
    /// the name, so the name comparison is ordinal, not case-insensitive. A
    /// Ferroan region process hosts one scene, so the walk resolves to this
    /// region's own identity or answers the not-found text. The manager holds
    /// loaded scenes only, so a region whose frame is `None` — before the
    /// scene loads, or after the frame stops — is not in the manager either,
    /// and answers the same text: the guard and the miss are one read here,
    /// and no state answers a frame the caller must re-check. A malformed
    /// `region_id` throws: `(UUID)(string)` at 2482 is OpenMetaverse's
    /// constructor, not `TryParse` — it reads the uuid head and ignores
    /// everything after it, so a trailing non-space is accepted and the head
    /// resolved, where [`try_parse_uuid`] would refuse the tail — and only
    /// the text the head itself refuses answers `Invalid UUID` rather than
    /// reading the nil uuid. `messages.json` records both faces at this call
    /// site: the throw's text, which the catch writes as the reply's `error`
    /// with no `accepted` and no region's text before it, and the three
    /// trailing-junk cases, which name the host or miss with the parsed
    /// head's canonical form.
    fn region_for(
        &self,
        members: &[(String, Value)],
    ) -> Result<(&AdminRegion, &Arc<TerrainFrame>), String> {
        // 2479–2488: `region_id` first, and only when the key is present and
        // not empty after the `(string)` cast. An empty value, a `<nil/>`
        // member and an absent key all fall through to the name.
        //
        // `stop.live()` is the manager's dictionary. The pin's two lookups read
        // `m_application.SceneManager`, and `SceneManager.CloseScene`
        // (`SceneManager.cs` 482–488) removes the scene from `m_localScenes` at
        // 485 before it calls `scene.Close()` at 487 — so a region whose stop has
        // run to its last step is no longer in the manager and every body that
        // resolves a region answers the not-found text for it, which is what
        // `regions.json`'s two twice-cases record at their second call. A stop
        // still running leaves the region in, so a crossing answers
        // [`crate::region_stop::StopAnswer::AlreadyClosing`] from the body rather
        // than a miss.
        if let Some(text) = optional_string(members, "region_id")? {
            let Some(id) = construct_uuid_option(&text) else {
                return Err("Invalid UUID".to_owned());
            };
            return match &self.region {
                Some(region) if region.id == id && region.stop.live() => region
                    .frame
                    .as_ref()
                    .map(|frame| (region, frame))
                    .ok_or_else(|| format!("Region ID {id} not found")),
                _ => Err(format!("Region ID {id} not found")),
            };
        }
        if let Some(text) = optional_string(members, "region_name")? {
            return match &self.region {
                Some(region) if region.name == text && region.stop.live() => region
                    .frame
                    .as_ref()
                    .map(|frame| (region, frame))
                    .ok_or_else(|| format!("Region {text} not found")),
                _ => Err(format!("Region {text} not found")),
            };
        }
        // 2499–2503: no parameter at all. Unreachable after
        // `CheckRegionParams` answered the same condition, which is why the
        // agent-count body folds it first; the arm answers the pin's own text
        // rather than panicking on an outside request.
        Err("no region_name or region_id given".to_owned())
    }

    /// The router a server of its own serves (`MainServer.cs` 387–399).
    ///
    /// A fresh `BaseHttpServer` carries the root handler and nothing else, so
    /// the root is the only path that answers anything. `HandleRequest` tests
    /// the path at 639 and never the method, so a GET at the root reaches the
    /// XML-RPC dispatch like a POST does; every other path finds no handler and
    /// falls out with no buffer, which is 200, no body and the default content
    /// type. `OPTIONS` is answered before the path is tested (622–637), on any
    /// path. `fixtures/remote-admin/http.json` records each of those.
    pub fn router(admin: Arc<RemoteAdmin>) -> Router {
        Router::new()
            .route("/", any(root))
            .fallback(unmatched)
            .with_state(admin)
    }

    /// The middleware the region's own HTTP server carries when `port` is zero.
    ///
    /// Applied to the whole app, it answers the root for every method except
    /// `OPTIONS` and passes everything else on, so the caps fallback keeps
    /// answering `/` for `OPTIONS` exactly as it does today and no other route
    /// changes.
    pub async fn middleware(
        State(admin): State<Arc<RemoteAdmin>>,
        request: BoxedRequest,
        next: axum::middleware::Next,
    ) -> Response {
        if request.method() == Method::OPTIONS || request.uri().path() != "/" {
            return next.run(request).await;
        }
        root_with(&admin, request).await
    }
}

/// `CheckRegionParams` (2460–2473): at least one usable region parameter, or the
/// one throw in this file whose failure carries a member into the reply. The
/// heightmap and scene-XML bodies (Q734) call here as well, so every body that
/// takes the pair shares one member and one message.
///
/// The fold is the one [`optional_string`] carries — an absent key, a `<nil/>`
/// member and an empty string alike fail
/// `!String.IsNullOrEmpty((string)requestData[…])` — and a member that is neither
/// text nor nil throws the cast fault from the condition itself, before the
/// `accepted` member exists. That throw carries nothing; this one carries
/// `accepted` false, set at 2470 before the throw at 2471, and the catch at
/// 232–239 does not clear it. `regions.json` records the pair at cases 29 and 30,
/// which answer `accepted`, `error` and `success` and no region member.
fn check_region_params(members: &[(String, Value)]) -> Result<(), Throw> {
    let has_id = optional_string(members, "region_id")?.is_some();
    let has_name = optional_string(members, "region_name")?.is_some();
    if has_id || has_name {
        return Ok(());
    }
    Err(Throw {
        members: vec![("accepted".to_owned(), Value::Boolean(false))],
        message: "no region_name or region_id given".to_owned(),
    })
}

/// The member's value when the request struct holds it and it is not null: the
/// pin's `Contains(name) && requestData[name] != null` guard (2274, 2276, 2283)
/// in one place. The null is the deserializer's — a `<nil/>` boxes as null, and
/// so does a member whose text is empty or all whitespace ([`uncaptured_text`]
/// records the rule); [`Value::parse`] carries the boxings and
/// `reset-land.json`'s empty and whitespace faces record the skip. A repeated
/// member name never reaches here — [`MethodCall::parse`] refuses the body the
/// way the pin's deserializer does — so the first hit is the only hit.
fn member_value<'a>(members: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
    members
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .filter(|value| !matches!(value, Value::Nil))
}

/// Whether a member's text fires no captured text node: empty, or made only
/// of the characters XML calls whitespace (#x20, #x9, #xD, #xA). The pinned
/// reader captures none for such content, so the deserializer boxes the
/// member as the null it still holds — the faces `reset-land.json` records —
/// while a non-breaking space is not a character XML calls whitespace, is
/// captured, and is a write of itself. The rule is the deserializer's and not
/// any one method's, so it reaches every member the body reads: `auth.json`
/// records the single-space password answering the empty member's message and
/// the non-breaking-space password answering `wrong password`, the pair that
/// separates this rule from keeping the text and from trimming by
/// [`char::is_whitespace`].
fn uncaptured_text(text: &str) -> bool {
    text.chars()
        .all(|character| matches!(character, ' ' | '\t' | '\r' | '\n'))
}

/// The pin's request line (2286-2289) rendered as the pin renders it: the
/// parsed group in `UUID.ToString()`'s canonical spelling, the music text as
/// the member carried it — cut through the `sample` prefix when it passes the
/// helper's bound, since the text is caller-controlled and this record is a
/// second materialisation of it (see the inline note) — the flags in decimal,
/// and `unchanged` for each field the request did not set. Ferroan's
/// remote-admin lines carry the pin's text without the `[RADMIN]: ` prefix, as
/// Q688's already do; `fixtures/remote-admin/reset-land.json` records the pin's
/// rendered lines and the unit test requires this function against them, prefix
/// stripped. The pin logs the music member whole; every recorded case carries
/// text far under the cut, so the recorded lines stay byte-identical.
fn reset_land_request_log(group: Option<Uuid>, music: Option<&str>, flags: Option<u32>) -> String {
    let group = group.map_or_else(|| "unchanged".to_owned(), |id| id.to_string());
    // The music text is caller-controlled and bounded only by the request-body
    // cap (`remote-admin.request-body`, 250 MiB), and this log record is a
    // second materialisation of it: cut it through the same `sample` prefix the
    // parse errors already use, so one authenticated reset cannot put a 250 MiB
    // record into the log. The cut bounds the length, not the content: `sample`
    // keeps a 160-byte prefix on a character boundary and appends the full
    // length, and leaves whatever control characters the text carries — a
    // newline, say — for the line to render as the pin's does, since the pin
    // logs the member whole and escapes nothing (2286-2289). The cut is a
    // formatting cap, not a bound that refuses or charges anything; the readout
    // is the appended length, and the recorded cases are far under it
    // (docs/found/Q696.md).
    let music = music.map(sample).unwrap_or_else(|| "unchanged".to_owned());
    let flags = flags.map_or_else(|| "unchanged".to_owned(), |value| value.to_string());
    format!("Received Reset Land Request group={group} musicURL={music} flags={flags}")
}

/// The names `AddXmlRPCHandler` would register for `enabled_methods`.
///
/// 176–177 adds [`CONSOLE_COMMAND_METHOD`] whenever the key is not empty, and
/// 181–194 then either registers every name in the table or only the named ones.
/// An empty key therefore registers everything except the console command. The
/// pin's comment at 172–175 says the name "won't be available If you just leave
/// the option out", but an absent key reads `all` at 170 and so registers it:
/// only a key present and empty leaves it out.
pub fn registered_names(enabled_methods: &str) -> Vec<String> {
    let mut names: Vec<String> = METHOD_NAMES.iter().map(|name| (*name).to_owned()).collect();
    if !enabled_methods.is_empty() {
        names.push(CONSOLE_COMMAND_METHOD.to_owned());
    }
    if enabled_methods.to_lowercase() == "all" || enabled_methods.is_empty() {
        names
    } else {
        enabled_methods.split('|').map(str::to_owned).collect()
    }
}

/// The registered set, or [`UnknownMethod`] for the first configured name that
/// is not in the table (TB242).
fn register(enabled_methods: &str) -> Result<HashSet<String>, UnknownMethod> {
    let known: HashSet<String> = METHOD_NAMES
        .iter()
        .copied()
        .chain([CONSOLE_COMMAND_METHOD])
        .map(|name| name.to_owned())
        .collect();
    let names = registered_names(enabled_methods);
    for name in &names {
        if !known.contains(name) {
            return Err(UnknownMethod(name.clone()));
        }
    }
    Ok(names.into_iter().collect())
}

fn refuse_body(observed: usize) {
    ferroan_diag::refuse(
        REMOTE_ADMIN_REQUEST_BODY,
        Kind::Hard,
        MAX_REQUEST_BODY as u64,
        observed as u64,
        "remote-admin",
    );
}

/// The request type an axum handler or middleware receives.
type BoxedRequest = axum::http::Request<Body>;

/// What the dispatch answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// 404 with no body and the connection closed (1137–1153, 1198–1199).
    NotFound,
    /// 413 with no body: a body past [`MAX_REQUEST_BODY`], the refusal
    /// `HttpRequest.cs` 327–328 answers for an oversized `Content-Length`.
    TooLarge,
    /// A serialized `methodResponse`, answered 200 with `text/xml` and the
    /// connection closed, because the plugin registers every handler with
    /// `keepAlive` false (185, 192).
    Xml { body: Vec<u8>, cors: bool },
}

/// The content type the pin's server leaves on a reply that carries no body of
/// its own (`OSHttpResponse`'s default, recorded in `http.json`).
const DEFAULT_MIME: &str = "text/html; charset=UTF-8";

impl Reply {
    /// The HTTP answer. `Connection: close` is what the pin's `KeepAlive = false`
    /// writes (1285), and the CORS header is the one 1260 adds only when a
    /// method was found.
    pub fn into_response(self) -> Response {
        match self {
            Self::NotFound => bare(StatusCode::NOT_FOUND),
            Self::TooLarge => bare(StatusCode::PAYLOAD_TOO_LARGE),
            Self::Xml { body, cors } => {
                let mut headers = HeaderMap::new();
                headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/xml"));
                if cors {
                    headers.insert(
                        header::ACCESS_CONTROL_ALLOW_ORIGIN,
                        HeaderValue::from_static("*"),
                    );
                }
                headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
                (StatusCode::OK, headers, Body::from(body)).into_response()
            }
        }
    }
}

fn bare(status: StatusCode) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_MIME));
    headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    (status, headers, Body::from(Vec::new())).into_response()
}

/// The root handler of a server of its own.
/// `BaseHttpServer.HandleRequest` 622–637: `OPTIONS` is answered before the
/// path is tested at 639, on any path, with these three headers, a 200, no body
/// and the connection left open.
fn cors_reply() -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, PUT, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type"),
    );
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_MIME));
    headers.insert(header::CONNECTION, HeaderValue::from_static("Keep-Alive"));
    (StatusCode::OK, headers, Body::from(Vec::new())).into_response()
}

async fn root(State(admin): State<Arc<RemoteAdmin>>, request: BoxedRequest) -> Response {
    if request.method() == Method::OPTIONS {
        return cors_reply();
    }
    root_with(&admin, request).await
}

/// A server of its own carries the root handler and nothing else, so every path
/// but `/` finds no handler and falls out of the dispatch with no buffer: 200,
/// no body, the default content type and the connection left open. The recorded
/// case is `fixtures/remote-admin/http.json`, "a path that is not the root".
async fn unmatched(request: BoxedRequest) -> Response {
    if request.method() == Method::OPTIONS {
        return cors_reply();
    }
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(DEFAULT_MIME));
    headers.insert(header::CONNECTION, HeaderValue::from_static("Keep-Alive"));
    (StatusCode::OK, headers, Body::from(Vec::new())).into_response()
}

/// Read the body, dispatch, and answer. The caller address is the connect info
/// the server was started with, which is what `remoteClient.Address` is.
async fn root_with(admin: &RemoteAdmin, request: BoxedRequest) -> Response {
    let gzip = is_gzip(request.headers());
    let caller = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.ip());
    let Some(caller) = caller else {
        // A server started without connect info has no address to check the
        // list against. Refusing is the only answer that is not a guess.
        tracing::error!(
            target: "ferroan::remote-admin",
            "A remote-admin request arrived with no connect info"
        );
        return Reply::NotFound.into_response();
    };
    // `BaseHttpServer.cs` 1219 builds the caller out of the request and not out
    // of the address alone, and the script marker is half of it.
    let caller = HttpCaller::of(request.headers(), caller);
    // HttpRequest.cs 327-328 refuses on the declared Content-Length before any
    // handler runs, so that is the check first; the frame loop below then covers
    // a body with no header at all, which a chunked request has. The declared
    // figure is kept because it is the whole of what the caller still owes a
    // refusal has to read: [`drain_refused`] reads the rest of a refused body
    // and this is how much of it there is.
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    if let Some(declared) = declared
        && declared > MAX_REQUEST_BODY as u64
    {
        refuse_body(declared as usize);
        return Reply::TooLarge.into_response();
    }
    // The body is read frame by frame rather than with `axum::body::to_bytes`,
    // which is `Limited::new(body, limit).collect()` (axum 0.8.9
    // `src/body/mod.rs` 48-54) and so reports the limit and every other failure
    // a body can have — a connection reset mid-body, a framing error — through
    // one error type. The two must not read alike: the limit is a refusal this
    // row charges to `remote-admin.request-body` with a size it actually read,
    // while anything else is a transport fault, which the pin answers as a
    // request whose body it could not read (404 with no body, the catch at
    // 1176-1189) and which this row logs instead of charging to a bound it did
    // not observe. The observed size below is the bytes read up to and including
    // the frame that crossed the bound, not the bound itself.
    //
    // [`Source`] is the reading, and it refuses a frame at a time: a body that
    // has passed the bound it is under ends here and the rest of it is never
    // *kept*, which is what puts the message cap on a grid call ahead of the
    // parameters instead of after the whole body. It is still read, and thrown
    // away, before the answer goes out — see [`drain_refused`].
    let mut body = request.into_body();
    let mut source = Source::new(gzip, Mount::Shared);
    loop {
        let next = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await;
        match next {
            None => break,
            Some(Err(error)) => {
                tracing::warn!(
                    target: "ferroan::remote-admin",
                    "the request body from {} could not be read: {error}",
                    caller.address
                );
                return Reply::NotFound.into_response();
            }
            Some(Ok(frame)) => {
                // A frame carrying trailers holds no data. `BodyDataStream`
                // skips those and so does this loop.
                let Ok(chunk) = frame.into_data() else {
                    continue;
                };
                if let Err(reply) = source.push(&chunk) {
                    // The refusal is decided; the caller's rest of the body is
                    // read and discarded before the answer goes out, so that a
                    // caller still writing reads an answer and not an abort.
                    // The drain is charged on what the listener consumed — the
                    // frame that crossed the cap included, which the source does
                    // not retain — so an exhausted raw budget owes it no wait.
                    let read = source.consumed_len();
                    drain_refused(body, Mount::Shared, read, declared).await;
                    return reply.into_response();
                }
            }
        }
    }
    let read = source.finish();
    if let Err(reply) = read {
        return reply.into_response();
    }
    admin.handle_read(&source, caller).await.into_response()
}

/// How long the rest of an already-refused body is read and discarded for.
///
/// The pin never refuses a body mid-read, so it has no budget for the rest of
/// one: a request is complete only once every byte it declared has arrived
/// (`HttpRequestParser.cs` 54-70, `m_bodyBytesLeft == 0`), the bytes are buffered
/// in a `MemoryStream` as they come (`HttpRequest.cs` 24 and 422-439, fed at
/// `HttpClientContext.cs` 161-164), and the request is rewound and dispatched
/// only then (`HttpClientContext.cs` 480-491), so
/// `BaseHttpServer.HandleXmlRpcRequests` 1133-1189 always runs on a whole
/// request and the caller has finished writing before an answer goes out.
/// Ferroan refuses at the cap a body crosses, and a caller still writing then
/// reads the close as an abort and loses the answer — `windows-latest` reports
/// that out of the send as `WSAECONNABORTED` (10053), which is how the 413 of
/// `a_gzip_body_past_the_bound_is_refused_while_it_inflates` was lost there
/// twice while Linux finished the write first and read it.
///
/// The pin's nearest figure is `TimeoutRequestReceived`, 30 000 ms of silence
/// over a request not yet received in full (`HttpClientContext.cs` 43, checked
/// at `ContextTimeoutManager.cs` 279-283). This is shorter because the refusal
/// the drain follows is Ferroan's and not the pin's, and a request already
/// refused need not hold its task for the pin's whole body budget.
const REFUSED_BODY_DRAIN: Duration = Duration::from_secs(5);

/// Read and discard the rest of a body the listener has already refused.
///
/// Called once a refusal has been decided and before its answer goes out, so the
/// caller's remaining bytes are read off the wire instead of being left for the
/// close to reset. It ends on the earliest of four things: the body ending, every
/// byte the request declared having been read, [`Mount::raw_cap`] leaving no
/// more room — which ends it at once and not after a wait, the listener having
/// consumed the frames that crossed the cap — or [`REFUSED_BODY_DRAIN`] running
/// out.
///
/// Nothing here is kept. The discard is a read and not a buffer, so the bound
/// the refusal crossed still bounds what the request retains and the drain adds
/// no retention of its own — [`Mount::raw_cap`] is the ceiling on what it reads,
/// less what the listener has already consumed.
///
/// `read` is [`Source::consumed_len`], the wire bytes the listener has consumed:
/// the frames [`Source`] holds plus the frames its raw bound refused before they
/// were copied, every byte counted exactly once. `declared` is what the request's
/// own header said, which is the whole of what the caller still owes when it is
/// there. A refusal decided on the declared `Content-Length` alone does not come
/// from here: the pin throws on that header before a body byte is read
/// (`HttpRequestParser.cs` 165-174, and `HttpRequest.cs` 327-328 for its 250 MiB)
/// and leaves the body where it is, so this is for the refusals a body can cross
/// *while* it is being read.
pub(crate) async fn drain_refused(
    mut body: Body,
    mount: Mount,
    read: usize,
    declared: Option<u64>,
) {
    let room = mount.raw_cap().saturating_sub(read);
    let target = declared
        .and_then(|declared| usize::try_from(declared).ok())
        .unwrap_or(room)
        .min(room);
    let mut discarded = 0_usize;
    let started = Instant::now();
    let stop = tokio::time::timeout(REFUSED_BODY_DRAIN, async {
        loop {
            if discarded >= target {
                return true;
            }
            let next = poll_fn(|context| Pin::new(&mut body).poll_frame(context)).await;
            match next {
                // The body ended, or the transport ended it. There is nothing
                // left to read either way, and a transport that has gone is not
                // this bound's doing.
                None | Some(Err(_)) => return false,
                Some(Ok(frame)) => {
                    // A frame carrying trailers holds no data, and the frames the
                    // read loop skips are skipped here as well.
                    let Ok(chunk) = frame.into_data() else {
                        continue;
                    };
                    discarded = discarded.saturating_add(chunk.len());
                }
            }
        }
    })
    .await;
    match stop {
        Err(_) => {
            let observed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let configured = u64::try_from(REFUSED_BODY_DRAIN.as_millis()).unwrap_or(u64::MAX);
            ferroan_diag::refuse(
                REMOTE_ADMIN_REFUSED_BODY_DRAIN,
                Kind::Hard,
                configured,
                observed,
                "remote-admin",
            );
        }
        // The cap left no room and the body was still open. Logged and not
        // charged: the cap is the body bound's own and is already charged for
        // the refusal that ended the read.
        Ok(true) if target >= room && discarded > 0 => {
            tracing::warn!(
                target: "ferroan::remote-admin",
                "a refused body held more than the {} bytes the cap left; {discarded} were \
                 discarded and the rest left unread",
                room
            );
        }
        // Every declared byte read, the body ended, or the transport did.
        Ok(_) => {}
    }
}

/// The gzip members' identification bytes.
///
/// What the frames hold past a member that ended decides what comes next, and the
/// two bytes RFC 1952 §2.3.1 puts at the head of every member are the whole of
/// the question: another member, or bytes the pin's stream leaves unread.
const GZ_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// The bytes one read of the stream takes at a time.
///
/// The reader is fed the frames as they arrive and read a chunk at a time, and
/// the chunk is what keeps the buffer the bytes come into from growing past the
/// cap by more than one read: a body is refused at the first byte past the cap
/// and not at the first chunk boundary past it.
const CHUNK: usize = 8 * 1024;

/// One bounded read of an XML-RPC request body.
///
/// `BaseHttpServer.HandleXmlRpcRequests` 1155-1189 reads the stream whole inside
/// the try whose catch answers 404, so the pin holds no state in which part of a
/// body has been read and the rest has not: a decode failure anywhere ends the
/// request and nothing read before it is dispatched. This is that reading, done
/// a frame at a time, with the two bounds Ferroan puts in front of it.
///
/// One reader serves the whole request and every frame is fed to it once. The pin
/// wraps the request stream at `BaseHttpServer.cs` 1161 and reads from the wrapper
/// at 1181, so where the transport cut the body is not a fact the decoder can
/// see; a reader that started over from a slice of the frames each time it ran
/// would read the end of the slice as the end of the stream and answer the pin's
/// 404 to a body the caller never sent.
///
/// The bound that holds while the body's method is not known is the message cap,
/// because the bound that holds after is chosen by that name and the name is the
/// last thing a body this size can be read for. [`xml::head`] reads it off the
/// body's first [`Mount::open_cap`] bytes and nothing more — the same reader
/// [`MethodCall::parse`] uses, over the same bytes, so a name it finds is a name
/// the parse finds — and a comment, a CDATA section or a declaration's internal
/// subset ahead of it is the reader's business and not a list of markers. A name
/// that ends past the border is not read at all, whatever the frames hold behind
/// it, and a frame that crosses the border is split at the border for the
/// question, so the answer does not depend on where the transport cut the body.
/// Once the name is known its own cap holds for the whole body: the message cap
/// for `grid_instant_message` and the admin cap for the rest.
///
/// Every error of the source ends the request at once with the pin's answer. A
/// gzip stream's checksum stands at the end of every member of it, so
/// [`Source::finish`] does not hand a body over until the last member's has been
/// checked, and only the real end of the body turns an unfinished stream into an
/// error: frames that have not arrived yet are a wait and not a truncation.
pub(crate) struct Source {
    /// The port the body arrived on, which fixes both bounds.
    mount: Mount,
    /// The request's own frames and the reader over them.
    frames: Frames,
    /// The bound the body is read under, and what the head has read of it.
    reading: Reading,
    /// The wire bytes the raw bound refused before they were copied: frames the
    /// listener consumed off the wire and the source does not retain. A frame
    /// that crosses [`Mount::raw_cap`] is counted here once, so
    /// [`Source::consumed_len`] is every wire byte the listener has consumed —
    /// retained frames and refused frames alike, each exactly once — while
    /// [`Source::raw_len`] remains what the source holds.
    refused: usize,
}

impl Source {
    /// A source for one request body. `gzip` is [`is_gzip`]'s answer on the
    /// request's headers, and `mount` is the port the body arrived on.
    pub(crate) fn new(gzip: bool, mount: Mount) -> Self {
        Self {
            mount,
            frames: if gzip {
                Frames::Gz(Box::new(Gz::new()))
            } else {
                Frames::Raw(Vec::new())
            },
            reading: Reading::new(mount),
            refused: 0,
        }
    }

    /// The bytes the body reads as: what the members decoded to for a gzip one
    /// and the frames themselves for a raw one, which are the same bytes.
    pub(crate) fn body(&self) -> &[u8] {
        match &self.frames {
            Frames::Raw(raw) => raw,
            Frames::Gz(gz) => gz.body(),
        }
    }

    /// What [`xml::head`] read of the body's first [`Mount::open_cap`] bytes.
    pub(crate) fn head(&self) -> &xml::Head {
        &self.reading.head
    }

    /// The frames' length, which is what the raw bound is charged on.
    pub(crate) fn raw_len(&self) -> usize {
        match &self.frames {
            Frames::Raw(raw) => raw.len(),
            Frames::Gz(gz) => gz.raw_len(),
        }
    }

    /// The wire bytes the listener has consumed: the frames the source holds,
    /// plus the frames the raw bound refused before they were copied. Every
    /// byte that arrived is counted here exactly once, whichever of the two it
    /// ended in, and this — and not [`Source::raw_len`] — is the figure a
    /// drain of a refused body is charged on: the frame that crossed the cap
    /// left the wire before the refusal was decided, and a budget computed
    /// from what is retained alone leaves room to wait for data that has
    /// already been read and refused.
    pub(crate) fn consumed_len(&self) -> usize {
        self.raw_len().saturating_add(self.refused)
    }

    /// Take one frame of the request body.
    ///
    /// `Err` ends the request with that reply and the rest of the body is never
    /// read: the bound is applied to the frame that crossed it and not to the
    /// body it belongs to, so a request that keeps sending past a bound is
    /// refused and not collected.
    ///
    /// The raw bound is charged before the frame is copied and not after, so the
    /// source never holds more than [`Mount::raw_cap`] for one request however
    /// large the frame that crosses it is. Charged after, the frame went into the
    /// frames first and the refusal came second, which bounds the buffer this
    /// struct keeps and not the allocation the request makes: a chunked body
    /// carries no declared `Content-Length` for the check ahead of the read to
    /// refuse on, and the size of one frame is the transport's to decide and not
    /// Ferroan's. The figure reported is the same either way, the bytes up to and
    /// including the frame that crossed.
    ///
    /// The frame is fed to the reader once and read as far as it goes, so a body
    /// whose name stands past the cap the reader is still under is named by the
    /// frame that completes the prefix and read on under the cap that risen, and
    /// one whose name stands past that cap too is refused for a name it never got
    /// to carry. The two orders are not the same reading: applied first, the open
    /// cap would charge a well-formed admin body that arrived whole in one frame
    /// to `im.grid-inbound-body`'s 1 MiB, while the same body split across frames
    /// was named and read under the admin's — and the pin reads either under
    /// `HttpRequest.cs` 15's 250 MiB and dispatches it.
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Result<(), Reply> {
        let observed = self.raw_len().saturating_add(chunk.len());
        if observed > self.mount.raw_cap() {
            // The frame left the wire and the listener consumed it, and the
            // source does not retain it: count it once here, so that the figure
            // a drain is charged on is every wire byte consumed — the refused
            // frame included — and the exhausted raw budget owes no wait.
            self.refused = self.refused.saturating_add(chunk.len());
            self.mount.raw_leg().refuse(observed);
            return Err(Reply::TooLarge);
        }
        let Source {
            mount,
            frames,
            reading,
            ..
        } = self;
        match frames {
            Frames::Raw(raw) => {
                raw.extend_from_slice(chunk);
                reading.look(*mount, raw, false);
                reading.apply(raw)
            }
            Frames::Gz(gz) => gz.push(chunk, *mount, reading),
        }
    }

    /// The body has ended. `Err` ends the request with that reply.
    ///
    /// 1140–1153: an unreadable or empty body is 404 with no body, and the check
    /// stands ahead of the stream's construction at 1155-1163, so an empty body
    /// is never decoded.
    ///
    /// This is also the only point at which an unfinished gzip stream or document
    /// is an error. Frames that have not arrived are a wait the reader answers by
    /// returning, and the body's real end is what tells a stream that stopped short
    /// from one that has not been read to yet.
    pub(crate) fn finish(&mut self) -> Result<(), Reply> {
        if self.raw_len() == 0 {
            return Err(Reply::NotFound);
        }
        let Source {
            mount,
            frames,
            reading,
            ..
        } = self;
        match frames {
            Frames::Raw(raw) => {
                reading.look(*mount, raw, true);
                reading.apply(raw)
            }
            Frames::Gz(gz) => gz.finish(*mount, reading),
        }
    }
}
/// The frames of one request body, in the order they arrived.
///
/// The gzip variant is boxed and the raw one is not. A [`GzDecoder`] is what
/// makes [`Gz`] 256 bytes against the 24 of a [`Vec`], so unboxed this enum was
/// 256 on every request however its body arrived, and a raw one paid for a
/// decoder it never built. Measured on this tree `size_of::<Frames>()` is 256
/// unboxed and 24 boxed, so the box takes no size at all; what it costs is one
/// allocation per gzip body, against a body this same reader already charges
/// twice — once on the frames under [`Mount::raw_cap`] and once on what they
/// read as under [`Reading::cap`].
///
/// `clippy::large_enum_variant` is right about the pair, and its first answer is
/// to stop carrying both, which is what `ferroan-scripting`'s `functions/rsa.rs`
/// did; here that is not available. [`Source::new`] picks a variant from the
/// request's headers before a body byte has arrived, so both arms stay reachable
/// from [`Source::push`], [`Source::finish`] and [`Source::body`], and of what is
/// left the box is the cheaper: `ferroan-scene`'s `EnvironmentCapsWrite` and
/// `ferroan-client`'s `AsyncJob` boxed for the same reason.
enum Frames {
    /// The frames are the body: no header said `gzip`, so what they hold is what
    /// the method is read off and what the cap is charged on.
    Raw(Vec<u8>),
    /// A header said `gzip` (1158) and the frames are a stream.
    Gz(Box<Gz>),
}

/// The frames a gzip decoder reads, and where it has read to.
///
/// A [`GzDecoder`] treats the end of its reader as the end of the stream, so a
/// reader that ran out of frames would close a stream that is only between frames
/// and hand the parse a document that is whole on the wire. `WouldBlock` is the
/// answer instead, and it is the one `flate2` supports for this: `GzDecoder::new`
/// holds `GzState::Header` on it rather than latching an error,
/// the gzip header parser keeps its byte count across calls and resumes from it,
/// and `zio::read` asks its reader for bytes before it runs the inflate, so
/// nothing is consumed twice and nothing is decoded twice. The alternative —
/// `Interrupted` — is mapped to `Ok(0)` by `read_into` and would spin the header
/// loop for ever.
#[derive(Default)]
struct Feed {
    /// Every frame, in the order they arrived.
    raw: Vec<u8>,
    /// How far the decoder has read.
    pos: usize,
    /// Whether the body has ended. The end of the frames is the end of the stream
    /// only once it has, and only that turns an unfinished stream into an error.
    ended: bool,
}

impl Feed {
    /// One frame, fed to the decoder once.
    fn push(&mut self, chunk: &[u8]) {
        self.raw.extend_from_slice(chunk);
    }

    /// The frames' length, which is what the raw bound is charged on.
    fn raw_len(&self) -> usize {
        self.raw.len()
    }
}

impl Read for Feed {
    /// Read the frames the decoder has not read to.
    ///
    /// `BufRead`'s own `read` is not used here: it answers `Ok(0)` when
    /// `fill_buf` errors, which would tell the decoder the stream had ended when
    /// all that is true is that no frame has arrived yet.
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if into.is_empty() {
            return Ok(0);
        }
        if self.pos >= self.raw.len() {
            return if self.ended {
                Ok(0)
            } else {
                Err(no_frame_yet())
            };
        }
        let taken = into.len().min(self.raw.len() - self.pos);
        into[..taken].copy_from_slice(&self.raw[self.pos..self.pos + taken]);
        self.pos += taken;
        Ok(taken)
    }
}

impl BufRead for Feed {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        if self.pos >= self.raw.len() {
            if self.ended {
                Ok(&[])
            } else {
                Err(no_frame_yet())
            }
        } else {
            Ok(&self.raw[self.pos..])
        }
    }

    fn consume(&mut self, amount: usize) {
        self.pos = (self.pos + amount).min(self.raw.len());
    }
}

/// The wait a decoder gets when no frame has arrived and the body has not ended.
fn no_frame_yet() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::WouldBlock,
        "no frame of the request body has arrived",
    )
}

/// Whether a gzip decoder is running over the frames.
enum Stream {
    /// The decoder is live and reading.
    Live(GzDecoder<Feed>),
    /// No member is being decoded, and the frames are kept because the raw bound
    /// is charged on the frames and not on what they decoded to. A member ended at
    /// the end of the frames and the body has not: the frames that arrive next
    /// begin another member or are bytes the pin's stream leaves unread.
    Parked(Feed),
}

/// A gzip request body: one decoder over the frames, and what it has produced.
struct Gz {
    /// The decoder, or the frames it would be reading.
    state: Stream,
    /// What the members decoded to, in order, under one cap on the total.
    plain: Vec<u8>,
    /// The bytes one read fills.
    scratch: Vec<u8>,
    /// Whether the stream has ended: every member decoded, and the bytes the
    /// frames hold past the last one are not gzip.
    complete: bool,
}

impl Gz {
    /// A reader for one gzip request body.
    fn new() -> Self {
        Self {
            state: Stream::Live(GzDecoder::new(Feed::default())),
            plain: Vec::new(),
            scratch: vec![0; CHUNK],
            complete: false,
        }
    }

    /// The bytes that came out of the members.
    fn body(&self) -> &[u8] {
        &self.plain
    }

    /// The frames' length, which is what the raw bound is charged on.
    fn raw_len(&self) -> usize {
        match &self.state {
            Stream::Live(decoder) => decoder.get_ref().raw_len(),
            Stream::Parked(feed) => feed.raw_len(),
        }
    }

    /// One frame, fed to the decoder once and read as far as it goes.
    fn push(&mut self, chunk: &[u8], mount: Mount, reading: &mut Reading) -> Result<(), Reply> {
        match &mut self.state {
            Stream::Live(decoder) => decoder.get_mut().push(chunk),
            Stream::Parked(feed) => feed.push(chunk),
        }
        self.drain(mount, reading, false)
    }

    /// The body has ended: the frames are the whole request and whatever the
    /// decoder has not read is not coming.
    fn finish(&mut self, mount: Mount, reading: &mut Reading) -> Result<(), Reply> {
        match &mut self.state {
            Stream::Live(decoder) => decoder.get_mut().ended = true,
            Stream::Parked(feed) => feed.ended = true,
        }
        // A member that ended at the end of the frames is the end of the stream
        // with it, and a member that did not is truncated. Which of the two it is
        // is only knowable now that the body has really ended, and only the second
        // is an error.
        self.drain(mount, reading, true)?;
        // The prefix is looked at once it is complete *or* the body has ended, and
        // a body shorter than the prefix is only complete at its end.
        reading.look(mount, &self.plain, true);
        reading.apply(&self.plain)
    }

    /// Read the frames into the body up to the cap the name chose and one byte
    /// past it, deciding what the frames hold past a member that ended as it goes.
    fn drain(&mut self, mount: Mount, reading: &mut Reading, ended: bool) -> Result<(), Reply> {
        loop {
            self.settle();
            if self.complete {
                return Ok(());
            }
            // The name is read off the body's prefix before the cap is applied to
            // the bytes past it and before another byte is decoded that the cap
            // would not have held: the cap the body is read under is chosen by the
            // name, and a body whose name stands past the cap it is still reading
            // under is then named by the prefix and read on under the cap that
            // risen. A body whose name stands past that one too is refused for a
            // name it never got to carry.
            reading.look(mount, &self.plain, ended);
            reading.apply(&self.plain)?;
            // One byte past the cap is what tells a body that crossed it from one
            // that did not, so the read that fills that byte is the body's last.
            let room = reading.cap + 1 - self.plain.len();
            let read = match &mut self.state {
                Stream::Live(decoder) => decoder.read(&mut self.scratch[..room.min(CHUNK)]),
                // A member ended at the end of the frames and no frame has arrived
                // to say what follows it. That is a wait and not a truncation.
                Stream::Parked(_) => return Ok(()),
            };
            match read {
                Ok(0) => {
                    // One member ended and its trailer was checked on the read that
                    // found its end: a damaged one answered `Err` and never reached
                    // here. The frames go back for `settle` to decide what they hold
                    // past the member, and the decoder that read them is dropped with
                    // its state, because a member's own end is the end of that
                    // member and not of the stream.
                    let state = std::mem::replace(&mut self.state, Stream::Parked(Feed::default()));
                    self.state = match state {
                        Stream::Live(decoder) => Stream::Parked(decoder.into_inner()),
                        parked => parked,
                    };
                }
                Ok(count) => self.plain.extend_from_slice(&self.scratch[..count]),
                // No more bytes in the frames so far: wait for the next frame.
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
                Err(error) => {
                    // 1155–1163 wraps the stream when either header says gzip, and
                    // the catch at 1164–1173 covers only that construction, which
                    // reads nothing. The decode itself happens inside the
                    // deserialize block at 1176–1189, whose catch logs and leaves
                    // the request null, so the answer is the 404 set at 1137 and not
                    // a 400. `http.json` records both halves: a gzip body runs the
                    // method, and a body that is not gzip answers 404 with no body.
                    // The reason here is flate2's and not .NET's, which the pin logs
                    // instead. An unfinished stream at the real end of the body is
                    // the same answer and for the same reason: `flate2` answers
                    // `UnexpectedEof` when it ran out of input and `InvalidInput`
                    // when the input was corrupt, and both end the request.
                    tracing::warn!(
                        target: "ferroan::remote-admin",
                        "Fail to decode XMLRPC request: {error}"
                    );
                    return Err(Reply::NotFound);
                }
            }
        }
    }

    /// Decide what the frames hold past the member that ended.
    ///
    /// Bytes after the last member that are not gzip are left unread, which is
    /// what the pin's stream does with them: measured on .NET 10 `GZipStream`, two
    /// members followed by bytes that are not gzip decode to the two members and
    /// answer no error, and a partial second header decodes the first member alone.
    /// A member whose header is only partly here is not decided yet and waits for
    /// the frames that complete it.
    ///
    /// One remainder is kept pending rather than decided: a lone `0x1f`, the first
    /// of the two bytes RFC 1952 §2.3.1 puts at the head of every member, with
    /// nothing of the pair behind it and the body still open. The second byte may
    /// be in the frame that has not arrived, and a frame can end between them
    /// because the transport cuts where it likes — the pin never faces the cut,
    /// `BaseHttpServer.cs` 1161 wrapping the request stream once and 1181 reading
    /// from the wrapper. Deciding it there ends the stream for a member that was
    /// only beginning, and `Gz::drain` then answers at its `complete` arm for
    /// every frame behind it, so the member is dropped whole and unread: the case
    /// `a_frame_ending_on_a_lone_header_byte_reads_the_member_behind_it` builds,
    /// with the method name in the member that is dropped, and the same cut over a
    /// damaged second trailer reporting success over a member whose checksum was
    /// never reached.
    ///
    /// At the real end of the body the pending byte is decided as every other
    /// remainder is, and that is what .NET answers: measured on 10.0.14 and on
    /// 10.0.15 alike, a member followed by a lone `0x1f` decodes to the member with
    /// no error and a whole document followed by one decodes to the whole document,
    /// so the stream ends with the member in front of the byte and the byte is left
    /// unread with it. The measured run is `.scratch/gzprobe4/probe.cs`, built once
    /// and run under `dotnet exec --fx-version` against both runtimes, whose eleven
    /// rows are identical apart from the version line
    /// (`.scratch/log/gzprobe4-10.0.14.txt`, `.scratch/log/gzprobe4-10.0.15.txt`).
    fn settle(&mut self) {
        let Stream::Parked(feed) = &mut self.state else {
            return;
        };
        if feed.pos < feed.raw.len() {
            let rest = &feed.raw[feed.pos..];
            let another = rest.starts_with(&GZ_MAGIC);
            // The one remainder that is not a decision: the pair's first byte and
            // nothing of it behind, with frames still to come.
            let pending = !another && rest.len() == 1 && rest[0] == GZ_MAGIC[0] && !feed.ended;
            if another {
                // Another member follows, and the decoder reads it from where the
                // last one ended: the frames are the same whatever the framing was.
                let feed = std::mem::take(feed);
                self.state = Stream::Live(GzDecoder::new(feed));
            } else if !pending {
                self.complete = true;
            }
            return;
        }
        if feed.ended {
            // The body ended at the end of a member: the stream ended with it and
            // there is no member behind. A lone header byte left at the real end of
            // the body is decided in the block above and not here, `pending` having
            // gone false with `ended`, and lands on the same answer.
            self.complete = true;
        }
    }
}

/// The bound a body is read under, and what the head has read of it.
struct Reading {
    /// The cap on the bytes the body reads as.
    cap: usize,
    /// The leg [`Self::cap`] reports a crossing under.
    leg: Leg,
    /// What [`xml::head`] read of the body's prefix.
    head: xml::Head,
    /// Whether the prefix has been looked at. It is looked at exactly once, and
    /// only once it is complete or the body has ended, whatever the frames do.
    examined: bool,
}

impl Reading {
    fn new(mount: Mount) -> Self {
        Self {
            cap: mount.open_cap(),
            leg: Leg::Inbound,
            head: xml::Head::Open,
            examined: false,
        }
    }

    /// Read the method name off the body's prefix and take the cap it chooses.
    ///
    /// The prefix is the body's first [`Mount::open_cap`] bytes and it is looked at
    /// exactly once, so a body whose name ends past the border is read under the
    /// message cap whatever the frames behind the border hold, and a body whose
    /// name ends inside it is read under the cap the name chose whatever the frames
    /// are. A frame that crosses the border is split at the border for this
    /// question, which is what makes the framings of one body answer alike.
    fn look(&mut self, mount: Mount, body: &[u8], ended: bool) {
        if self.examined {
            return;
        }
        let prefix = body.len().min(mount.open_cap());
        if !ended && prefix < mount.open_cap() {
            // The prefix is not complete and the body has not ended: looking at what
            // is here would read a name that is not yet the whole of one.
            return;
        }
        self.examined = true;
        let read = xml::head(&body[..prefix]);
        if let xml::Head::Method { text, .. } = &read {
            let (cap, leg) = mount.named_cap(text == crate::grid_instant_message::METHOD);
            self.cap = cap;
            self.leg = leg;
        }
        self.head = read;
    }

    /// Refuse a body that holds more than the cap the name chose.
    fn apply(&self, body: &[u8]) -> Result<(), Reply> {
        let observed = body.len();
        if observed > self.cap {
            self.leg.refuse(observed);
            return Err(Reply::TooLarge);
        }
        Ok(())
    }
}

/// `HandleXmlRpcRequests` 1158: either header saying `gzip` selects the
/// decompressing stream. The comparison is the pin's own, `== "gzip"` on the
/// header value, which is ordinal and case-sensitive: `GZIP` does not select
/// the stream there and is refused by the deserializer, so it does not here.
/// A header name is not case-sensitive and `HeaderMap` folds it.
pub(crate) fn is_gzip(headers: &axum::http::HeaderMap) -> bool {
    ["content-encoding", "x-content-encoding"]
        .iter()
        .any(|name| {
            headers
                .get(*name)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value == "gzip")
        })
}

/// The caller an XML-RPC handler is to see: `ScriptRequestEndPoint.Of`
/// (`ScriptRequestEndPoint.cs` 47-53), which wraps `request.RemoteIPEndPoint`
/// in a `ScriptRequestEndPoint` when the request carries the script HTTP marker
/// and leaves it alone when it does not. `BaseHttpServer.cs` 1219 and 1358
/// build it for every method they dispatch and hand it over as Param[1], so a
/// handler that asks whether a caller is trusted is asking about the marker and
/// not only about the address.
///
/// The marker is what a script's `llHTTPRequest` to this host's own public
/// address leaves behind: an address the host may trust, from a caller the host
/// must not trust with a privileged dialog. `ControlPlaneAccess.IsTrustedCaller`
/// 216-219 says so — `remote is not ScriptRequestEndPoint` ahead of
/// `IsTrustedAddress` — and `AuthorizePrivilegedInstantMessage` 221-227 is the
/// one method that asks, for dialogs 250 and 25. The same marker is refused
/// outright on a control-plane endpoint (`ControlPlaneAccess.Authorize`
/// 100-107), which is a different door and not this value's business.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpCaller {
    /// `request.RemoteIPEndPoint.Address`: what the published set and loopback
    /// are compared against.
    pub address: IpAddr,
    /// The request carried `ScriptRequestEndPoint.MarkerHeader` 40.
    pub script: bool,
}

impl HttpCaller {
    /// `ScriptRequestEndPoint.Of` for the two halves an HTTP boundary has. A
    /// header name is not case-sensitive and `HeaderMap` folds it, as it does
    /// for [`is_gzip`]; the value is the pin's test too, present or not and
    /// never what it says.
    pub fn of(headers: &axum::http::HeaderMap, address: IpAddr) -> Self {
        Self {
            address,
            script: headers.contains_key("x-secondlife-shard"),
        }
    }
}

impl From<IpAddr> for HttpCaller {
    /// A caller with no marker, which is every caller but a script's
    /// `llHTTPRequest` to this host's own address.
    fn from(address: IpAddr) -> Self {
        Self {
            address,
            script: false,
        }
    }
}

/// One parsed `methodCall`.
pub(crate) struct MethodCall {
    pub(crate) method: String,
    pub(crate) params: Vec<Value>,
}

impl MethodCall {
    /// `Nwc.XmlRpc.XmlRpcRequestDeserializer`, which `HandleXmlRpcRequests`
    /// runs over the body (1178–1181).
    pub(crate) fn parse(body: &[u8]) -> Result<Self, String> {
        let document = xml::parse_document(body).map_err(|error| error.to_string())?;
        if document.name != "methodCall" {
            return Err(format!("the root element is {}", sample(&document.name)));
        }
        let method = document
            .child("methodName")
            .map(|element| element.text())
            .unwrap_or_default();
        let mut params = Vec::new();
        if let Some(parameters) = document.child("params") {
            for param in parameters.elements() {
                if param.name != "param" {
                    continue;
                }
                for value in param.elements() {
                    if value.name == "value" {
                        params.push(Value::parse(value)?);
                    }
                }
            }
        }
        if params.iter().any(repeats_a_member) {
            return Err("a member name appears twice in one struct".to_owned());
        }
        Ok(Self { method, params })
    }
}

/// Whether a repeated member name makes this value undecodable.
///
/// The pin's own deserializer does: `XmlRpcDeserializer.DeserializeNode` builds a
/// struct through `Hashtable.Insert` in add mode, which throws
/// `ArgumentException: Item has already been added. Key in dictionary:
/// 'password'`, and the catch at 1176–1189 takes it, so the request stays null
/// and the answer is the 404 already set at 1137. `http.json` records both orders
/// of a repeated `password` as 404 with an empty body, and neither reaches
/// `InvokeXmlRpcMethod`, so a struct is checked here rather than a first-match
/// scan deciding which of two `password` members the auth reads. A first-match
/// scan would accept the order the pin refuses, which is the one an auth bypass
/// is built from. The walk is over the parsed tree, which `xml::parse_document`
/// has already bounded at 256 levels, so it cannot recurse further than the
/// reader did.
fn repeats_a_member(value: &Value) -> bool {
    match value {
        Value::Struct(members) => {
            let mut seen = HashSet::with_capacity(members.len());
            members
                .iter()
                .any(|(name, member)| !seen.insert(name.as_str()) || repeats_a_member(member))
        }
        Value::Array(items) => items.iter().any(repeats_a_member),
        _ => false,
    }
}

/// One XML-RPC value. The types are the ones `XmlRpcRequestDeserializer` boxes
/// them as, because the auth casts the first parameter to a `Hashtable` and the
/// password to a `String`, and a value of another type is a failure the pin
/// records (`fixtures/remote-admin/auth.json`).
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Double(f64),
    Boolean(bool),
    DateTime(String),
    Base64(Vec<u8>),
    Nil,
    Array(Vec<Value>),
    Struct(Vec<(String, Value)>),
    /// The `IPEndPoint` `HandleXmlRpcRequests` appends as `Params[1]` (1219–1220).
    /// It is `Params[0]` when the request carries no `<params>` at all, which is
    /// the case `auth.json` records for "the request carries no parameter at
    /// all".
    Endpoint,
}

/// The `<base64>` decode engine: the standard alphabet, padding required and
/// non-zero trailing bits ignored — the rules the pinned deserializer applies,
/// each recorded in `fixtures/remote-admin/http.json`: a member that is not
/// base64 answers 404, a member with no padding answers 404, and a member
/// whose trailing bits are not zero decodes exactly as a canonical one does.
/// `Convert.FromBase64String` on the pinned runtime answers all three inputs
/// the same way the recording does.
const REMOTE_ADMIN_BASE64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::general_purpose::GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true),
    );

impl Value {
    /// The .NET type name the pinned deserializer boxes this value as, which is
    /// what its cast exception names. The create body ([`crate::create_region`])
    /// names the same types in its recorded cast faults.
    pub(crate) fn clr_type(&self) -> &'static str {
        match self {
            Self::String(_) => "System.String",
            Self::Integer(_) => "System.Int32",
            Self::Double(_) => "System.Double",
            Self::Boolean(_) => "System.Boolean",
            Self::DateTime(_) => "System.DateTime",
            Self::Base64(_) => "System.Byte[]",
            Self::Nil => "System.Object",
            Self::Array(_) => "System.Collections.ArrayList",
            Self::Struct(_) => "System.Collections.Hashtable",
            Self::Endpoint => "System.Net.IPEndPoint",
        }
    }

    /// What the value's `.ToString()` returns, the text `XmlRpcResetLand`
    /// parses and stores (2274-2284). The two culture-shaped arms delegate to
    /// [`XmlValue::clr_string`], whose `double_text` and `date_text` are the
    /// recorded .NET 10 en-US spellings (`fixtures/login/reply-doubles.xml`
    /// behind them); the rest are the fixed texts a boxed type prints. A `Nil`
    /// never reaches this: the pin's `!= null` guard (2274, 2276, 2283) skips
    /// it before any stringification, and [`member_value`] applies the same
    /// guard. An `Endpoint` is never a member either — `HandleXmlRpcRequests`
    /// appends it beside the parameters (1220), not inside them — and
    /// answers the empty text `clr_string` gives the case that cannot occur.
    fn display_text(&self) -> String {
        match self {
            Self::String(text) => text.clone(),
            Self::Integer(number) => number.to_string(),
            Self::Double(number) => XmlValue::Real(*number).clr_string(),
            Self::Boolean(flag) => {
                if *flag {
                    "True".to_owned()
                } else {
                    "False".to_owned()
                }
            }
            Self::DateTime(text) => XmlValue::Date(text.clone()).clr_string(),
            Self::Base64(_) => "System.Byte[]".to_owned(),
            Self::Nil => String::new(),
            Self::Array(_) => "System.Collections.ArrayList".to_owned(),
            Self::Struct(_) => "System.Collections.Hashtable".to_owned(),
            Self::Endpoint => String::new(),
        }
    }

    fn parse(element: &Element) -> Result<Self, String> {
        // A bare `<value>text</value>` is a string, as the spec and the
        // deserializer both read it. The pinned deserializer's rule is
        // narrower than "no child element, so a string", though: its `_text`
        // is reset at every `<value>` start and set only by a text node, and
        // `</value>` assigns it while `_value` is still null — so a value
        // whose text is empty boxes as null, `<value></value>` and
        // `<value><string></string></value>` alike, and the bodies read that
        // null the way they read `<nil/>`. The rule runs further than the
        // empty text: one whose text is all whitespace boxes as null too,
        // the pinned reader capturing no text for either and the
        // deserializer's `</value>` arm assigning the null `_text` still
        // holds (`Library/xmlrpc.dll`, `XmlRpcDeserializer.DeserializeNode`;
        // `reset-land.json` records both faces). The fixtures record the
        // face:
        // `auth.json`'s "the password is empty" and `messages.json`'s
        // empty-`message` cases all send `<string></string>`, and the pin
        // answers the null path for each — the dialog's TB395 skip among
        // them, which an empty text boxed as a string would deliver instead.
        let Some(kind) = element.elements().next() else {
            let text = element.text();
            return Ok(if uncaptured_text(&text) {
                Self::Nil
            } else {
                Self::String(text)
            });
        };
        Ok(match kind.name.as_str() {
            // The same null for `<string></string>` and for a `<string>`
            // whose text is all whitespace: no text is captured for either,
            // the member boxes as null, and the pin's `!= null` guard skips
            // it. `reset-land.json` records the empty, single-space and
            // whitespace-only bare faces as unchanged requests, the
            // non-breaking-space face as a write of that character (XML does
            // not call it whitespace, so the reader captures it) and the
            // space-padded face as a verbatim write; `auth.json` records "the
            // password is empty" against the null the password check reads,
            // and — the rule being the deserializer's and not the method's,
            // so every member shares it — the single-space password against
            // that same message and the non-breaking-space password against
            // `wrong password`. Those two faces are what tell this rule apart
            // from keeping the member's text, which answers `wrong password`
            // for the first, and from trimming by Rust's `char::is_whitespace`,
            // which calls U+00A0 whitespace and would answer the empty
            // member's message for the second.
            "string" if uncaptured_text(&kind.text()) => Self::Nil,
            "string" => Self::String(kind.text()),
            // Int32 is the pinned width: `http.json` records the member past
            // it answering 404, and the whitespace, `+` and leading-zero
            // spellings the pinned reader takes are the ones a trim plus this
            // parse takes.
            "i4" | "int" => Self::Integer(
                kind.text()
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("'{}' is not an integer", sample(&kind.text())))
                    .map(i64::from)?,
            ),
            // The pinned deserializer converts the text by Int16 rules and
            // boxes only 0 and 1 as Booleans; every other integer stays the
            // raw text the caller wrote, spaces and all — `auth.json` records
            // that text passing a comparison against a configured password of
            // " 2 " — and what the converter refuses, the word `true` among
            // it, refuses the body: `http.json` records 404 for `yes` and
            // `true` and the cast fault for `1`, `0` and `2`.
            "boolean" => match kind.text().trim().parse::<i16>() {
                Ok(0) => Self::Boolean(false),
                Ok(1) => Self::Boolean(true),
                Ok(_) => Self::String(kind.text().to_owned()),
                Err(_) => return Err(format!("'{}' is not a boolean", sample(&kind.text()))),
            },
            // Overflow saturates to infinity on both sides, which `http.json`
            // records (`1e999` answers the cast fault, not a 404), the pinned
            // reader takes the signed words `NaN` and `Infinity` in any case
            // while throwing on the abbreviation `inf` a Rust float reader
            // would take, and the commas of a grouped integer part are
            // stripped by [`double_number`], whose three faces `http.json`
            // records.
            "double" => {
                let text = kind.text();
                let value = match text.trim().to_ascii_lowercase().as_str() {
                    "nan" => f64::NAN,
                    "infinity" | "+infinity" => f64::INFINITY,
                    "-infinity" => f64::NEG_INFINITY,
                    "inf" | "+inf" | "-inf" => {
                        return Err(format!("'{}' is not a number", sample(&text)));
                    }
                    _ => double_number(text.trim())
                        .map_err(|_| format!("'{}' is not a number", sample(&text)))?,
                };
                Self::Double(value)
            }
            // The pinned deserializer parses this member's text with
            // `DateTime.ParseExact(text, "yyyyMMdd\THH\:mm\:ss", ...)`, the
            // format literal carried in `Library/xmlrpc.dll` itself: the
            // spec's example compact date under ParseExact's strictness, and
            // nothing else boxes. [`iso8601_exact`] validates the text and a
            // member the pin's parse refuses refuses the body too — the throw
            // lands in the deserialize block at 1176–1189 and the answer is
            // the 404 `http.json` records for a deserializer throw.
            // `ini.json`'s `dateTime_probes` record the boundary from the
            // deserializer, and the unit test compares every probed text
            // against that capture through this arm.
            "dateTime.iso8601" => {
                let text = kind.text();
                iso8601_exact(&text)
                    .map_err(|_| format!("'{}' is not an ISO 8601 date and time", sample(&text)))?;
                Self::DateTime(text)
            }
            // The deserializer hands the plugin decoded bytes and not the
            // text, so the member is decoded here: `auth.json` records the
            // cast fault the bytes make at 2440, and a member the pin's
            // decoder refuses refuses the body too — the throw lands in the
            // deserialize block at 1176–1189 and the answer is the 404
            // `http.json` records for it. Whitespace is stripped first,
            // which the decoder ignores anyway.
            "base64" => Self::Base64(
                REMOTE_ADMIN_BASE64
                    .decode(
                        kind.text()
                            .chars()
                            .filter(|character| !character.is_whitespace())
                            .collect::<String>()
                            .as_bytes(),
                    )
                    .map_err(|_| format!("'{}' is not base64", sample(&kind.text())))?,
            ),
            "nil" => Self::Nil,
            "array" => {
                let mut items = Vec::new();
                if let Some(data) = kind.child("data") {
                    for value in data.elements() {
                        if value.name == "value" {
                            items.push(Self::parse(value)?);
                        }
                    }
                }
                Self::Array(items)
            }
            "struct" => {
                let mut members = Vec::new();
                for member in kind.elements() {
                    if member.name != "member" {
                        continue;
                    }
                    let name = member
                        .child("name")
                        .map(|element| element.text())
                        .unwrap_or_default();
                    let value = match member.child("value") {
                        Some(element) => Self::parse(element)?,
                        None => Self::Nil,
                    };
                    members.push((name, value));
                }
                Self::Struct(members)
            }
            other => return Err(format!("the value element is {}", sample(other))),
        })
    }
}

/// The prefix of an offending text that a parse error quotes. The offending
/// text is the caller's own and may be as large as `remote-admin.request-body`
/// allows, and the error reaches two records: `ferroan_diag`'s ring line,
/// which the crate's own caps bound, and `dispatch`'s warning, which carries
/// no cap. The prefix keeps the warning bounded and appends the text's full
/// length, so the size of the request stays observable without its bytes in
/// the record.
pub(crate) fn sample(text: &str) -> String {
    const LIMIT: usize = 160;
    if text.len() <= LIMIT {
        return text.to_owned();
    }
    let mut end = LIMIT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… ({} bytes)", &text[..end], text.len())
}

/// One `<double>` member's text, measured against the pinned deserializer in
/// `Library/xmlrpc.dll`: a comma may sit only inside the integer part, where
/// every one is stripped — `1,000`, `1,,000`, `12,34,567`, `1,000,` and
/// `1,000e2` all convert — while a leading comma, a comma after the sign, a
/// comma beside a space and any comma after the decimal point refuse, and
/// `http.json` records three of those faces. The decimal point is the
/// member's own and stays where it sits: `7.5`, `0.5`, `1.5`, `1.000`, `.5`,
/// `5.`, `1.e2`, `1.5e2`, `-.5`, `+7.5` and `1,000.5` convert to the values
/// the dll boxes — 7.5, 0.5, 1.5, 1, 0.5, 5, 100, 150, -0.5, 7.5 and 1000.5
/// — which `ini.json`'s `double_probes` record from the deserializer itself
/// and the unit test compares against, because a Double password member's
/// cast fault names the type and never the value, so the reply cannot show
/// it. The integer members take no comma at all and their parses refuse one.
fn double_number(trimmed: &str) -> Result<f64, ()> {
    let (integer, rest) = match trimmed.split_once('.') {
        Some((head, tail)) => (head, Some(tail)),
        None => (trimmed, None),
    };
    if integer.starts_with(',') {
        return Err(());
    }
    let unsigned = integer.strip_prefix(['+', '-']).unwrap_or(integer);
    if unsigned.starts_with(',') {
        return Err(());
    }
    if rest.is_some_and(|tail| tail.contains(',')) {
        return Err(());
    }
    let integer = integer.replace(',', "");
    match rest {
        Some(tail) => format!("{integer}.{tail}").parse::<f64>().map_err(|_| ()),
        None => integer.parse::<f64>().map_err(|_| ()),
    }
}

/// The exact acceptance boundary of a `<dateTime.iso8601>` member text in the
/// pinned deserializer: `DateTime.ParseExact(text, "yyyyMMdd\THH\:mm\:ss",
/// CultureInfo.InvariantCulture)`, the format literal lifted out of
/// `Library/xmlrpc.dll`. The spec's example compact date under ParseExact's
/// strictness: exactly 17 bytes, a literal `T`, coloned time, every field
/// ASCII digits, and a real calendar moment from year 1 up — .NET's `DateTime`
/// starts at year 1, validates month and day against a Gregorian calendar with
/// the century leap exception, and refuses hour 24, minute 60 and second 60.
/// `ini.json`'s `dateTime_probes` record the boundary from the deserializer
/// itself, four of the probes placing one non-conforming character at each
/// position that decides acceptance.
fn iso8601_exact(text: &str) -> Result<(), ()> {
    let bytes = text.as_bytes();
    if bytes.len() != 17 {
        return Err(());
    }
    let field = |range: std::ops::Range<usize>| -> Result<u32, ()> {
        let mut value = 0u32;
        for byte in &bytes[range] {
            if !byte.is_ascii_digit() {
                return Err(());
            }
            value = value * 10 + u32::from(*byte - b'0');
        }
        Ok(value)
    };
    let year = field(0..4)?;
    let month = field(4..6)?;
    let day = field(6..8)?;
    let hour = field(9..11)?;
    let minute = field(12..14)?;
    let second = field(15..17)?;
    if bytes[8] != b'T' || bytes[11] != b':' || bytes[14] != b':' {
        return Err(());
    }
    if year == 0 || !(1..=12).contains(&month) {
        return Err(());
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day < 1 || day as usize > days[(month - 1) as usize] {
        return Err(());
    }
    if hour > 23 || minute > 59 || second > 59 {
        return Err(());
    }
    Ok(())
}

/// A `methodResponse` carrying one struct.
///
/// Members go out in ordinal key order, for the reason the module doc gives.
pub(crate) fn response(members: &[(String, Value)]) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value><struct>",
    );
    for (name, value) in members {
        out.push_str("<member><name>");
        rpc_escape(name, &mut out);
        out.push_str("</name>");
        write_element(&mut out, value);
        out.push_str("</member>");
    }
    out.push_str("</struct></value></param></params></methodResponse>");
    out.into_bytes()
}

/// One `<value>` element, in the spelling the pin's reply serializer writes.
///
/// `XmlRpcResponseSerializer` writes through an `XmlTextWriter` with
/// `Formatting.None`, and that writer self-closes an element with no content.
/// Two spellings follow from it and `fixtures/remote-admin/regions.json` records
/// both: a member whose value is the null a body put there
/// (`responseData["error"] = null` at `RemoteAdminPlugin.cs` 1953, the query's
/// caught miss) is `<value />`, and a member whose value is a type the serializer
/// has no XML-RPC mapping for is `<value />` too — `region_id`, which 986, 1038
/// and 1121 assign as `scene.RegionInfo.RegionID`, an OpenMetaverse `UUID` struct
/// rather than a string. `crates/ferroan-http/src/xmlrpc.rs` 331–351 holds the
/// same rule for the login replies and names the writer; the `<nil/>` the request
/// fixtures carry is the deserializer's input grammar and not this writer's
/// output.
fn write_element(out: &mut String, value: &Value) {
    if matches!(value, Value::Nil) {
        out.push_str("<value />");
        return;
    }
    out.push_str("<value>");
    write_value(out, value);
    out.push_str("</value>");
}

/// `value.ToString()` at 2222–2223, which renders whatever the deserializer
/// boxed in its own spelling and throws the null-reference text on a `<nil/>`
/// member. [`Value::display_text`] is the renderer this file already holds for
/// that operation — Q696's reset body reads the same `ToString()` at
/// 2274–2284 — and the two call sites differ in one arm only: the reset's
/// `!= null` guard (2274, 2276, 2283) skips a nil before it stringifies, while
/// 2222 casts nothing and lets the runtime throw, so the nil leg is answered
/// here and the rest is that one renderer.
fn dotnet_to_string(value: &Value) -> Result<String, String> {
    match value {
        Value::Nil => Err(NULL_REFERENCE.to_owned()),
        other => Ok(other.display_text()),
    }
}

/// `bool.TryParse` (2153): `True` or `False` in any case, with white space
/// around it, and nothing else. The white space is the runtime's own and not
/// the deserializer's, and both halves are measured rather than read. On the
/// .NET 10.0.15 runtime every oracle under `tools/` builds against, the
/// one-argument `bool.TryParse` answers true for `" true "`, `"true "`,
/// `" true"`, a tab and a line feed, and a pair of U+00A0, and false for `""`,
/// `" "`, `"yes"`, `"1"` and `"0"`. And the pinned `Nwc.XmlRpc` 1.10.0.4 does
/// not trim: one methodCall whose `password`, `region_name` and
/// `include_children` members are all padded comes back out of
/// `XmlRpcRequestDeserializer.Deserialize` at the padded lengths — 13, 16 and 6
/// — so no other member the pin reads is trimmed and none of Ferroan's should
/// be. docs/found/Q693.md records both probes. A refusal writes false to the
/// out parameter, so the caller's default stands rather than the call failing,
/// and `agents.json`'s four cases that answer false record the rule beside the
/// one that answers true from a padded member — "the region with a child and
/// include_children is surrounded by white space" — which is the case the
/// reading of the styles alone predicts the other way.
fn dotnet_bool_parse(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.eq_ignore_ascii_case("true")
}

/// `bool.ToString()`, which is `True` or `False` with a capital first letter —
/// not the lowercase `true` XML-RPC's own boolean members carry, and not the
/// `0` and `1` the reply's `<boolean>` writes (2196–2198).
fn dotnet_bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

/// `float.ToString()` (2182–2194 reads nine of them off a `Vector3`), the
/// invariant-culture shortest round trip the scripting crate's probe-verified
/// formatter holds. Not the GridUser wire spelling, which writes U+221E for an
/// infinity: a `Single` writes `Infinity`.
fn float_text(value: f32) -> String {
    ferroan_scripting::format_f32(value)
}

/// `ParseFloat` (2413–2429): the member as text when the key is present, the
/// caller's default when it is not, and a throw rather than a default when the
/// text does not parse. The message quotes the parameter name and the caller's
/// own text, so a `<nil/>` member reads with an empty one and the two spaces
/// between the name and `is not` stand.
fn parse_float(members: &[(String, Value)], key: &str, default: f32) -> Result<f32, String> {
    let Some(value) = find(members, key) else {
        return Ok(default);
    };
    let raw = cast_string(value)?;
    // The one-argument `float.TryParse` at 2420 carries
    // `NumberStyles.Float | NumberStyles.AllowThousands` and reads the group and
    // the decimal separator off the current culture, so a grouped text parses:
    // `agents.json`'s "lookat_y is a grouped double" records `1,024` reaching
    // `EntityTransferModule.Teleport` as 1024, under the culture its own
    // `culture` member names. The region-info parser this row reuses skips a
    // comma inside the integer part and only after a digit, and a `float.TryParse`
    // probe on the runtime the oracles build against reads `1,00`, `1,0000` and
    // `12,34` as 100, 10000 and 1234 under that same culture, so the two agree
    // on every group the probe reached and neither enforces a group size. They
    // do differ on the culture's symbol words, which docs/found/Q693.md records:
    // `float.TryParse` takes the ASCII words `Infinity` and `-Infinity` in any
    // case and refuses U+221E, where the coercion parser takes U+221E and
    // refuses the words, so this function throws on a text the pin reads as an
    // infinite coordinate and would read one the pin refuses.
    match parse_double_en_us(raw) {
        // `float.TryParse` parses to a `Single` where the region-info writer
        // parses to a `Double`, and for a text that parses that width is the
        // whole of it: the recording's nine position and look members carry
        // exponents far below either formatter's threshold, so the probe is the
        // authority there. The width is not the whole of it for a text that does
        // not parse — the symbol words diverge, as the paragraph above says and
        // docs/found/Q693.md records, and this arm's `None` is where that
        // divergence answers.
        Some(parsed) => Ok(parsed as f32),
        None => Err(format!("{key} {raw} is not a valid float")),
    }
}

/// `PresenceType.ToString()` (`PresenceType.cs` 32–36): the two members and
/// their own spelling, which is what the reply's `type` member carries (2178).
fn presence_type_text(kind: ferroan_scene::npc::PresenceType) -> &'static str {
    match kind {
        ferroan_scene::npc::PresenceType::User => "User",
        ferroan_scene::npc::PresenceType::Npc => "Npc",
    }
}

/// Sort a struct's members into ordinal key order, recursively (Q693).
///
/// A reply's member order is the per-process hash order of a C# `Hashtable`, so
/// the pin's own order is not reproducible between runs and
/// `fixtures/remote-admin` records every reply re-ordered into ordinal key
/// order. [`RemoteAdmin::invoke`] sorts the top level; a nested struct needs the
/// same rule at its own level, because the agent list is a struct inside an
/// array inside a struct and each of those `Hashtable`s enumerates in its own
/// random order. Arrays keep their order — the pin writes an `ArrayList` as
/// written — but their struct elements are sorted, so a caller builds them in
/// whatever order it likes.
fn ordinal(mut members: Vec<(String, Value)>) -> Vec<(String, Value)> {
    for (_, value) in &mut members {
        ordinal_value(value);
    }
    members.sort_by(|left, right| left.0.cmp(&right.0));
    members
}

/// [`ordinal`] applied to one value: a struct's own members sorted and each of
/// them in turn, an array's elements in place, and every other member as it is.
fn ordinal_value(value: &mut Value) {
    match value {
        Value::Struct(nested) => *nested = ordinal(std::mem::take(nested)),
        Value::Array(items) => {
            for item in items {
                ordinal_value(item);
            }
        }
        _ => {}
    }
}

/// A body's throw: the exception message the pin's catch at 232–239 records,
/// plus the reply members the body set **before** it threw.
///
/// Most throws carry no members: the pin's catch writes `success` false and
/// `error` over a reply nothing else set. `CheckRegionParams` (2460–2473) is
/// the exception in this row — it sets `accepted` false at 2470 before it
/// throws, and the catch does not clear it, so the reply keeps that member.
/// `GetSceneFromRegionParams` (2475–2505) sets `error` before it throws too,
/// but throws the same text the catch writes back over it, so an empty member
/// list and the message read alike there.
pub(crate) struct Throw {
    members: Vec<(String, Value)>,
    message: String,
}

impl Throw {
    fn new(message: impl Into<String>) -> Self {
        Self {
            members: Vec::new(),
            message: message.into(),
        }
    }
}

impl From<String> for Throw {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

/// One write into the reply table, replacing a key that already stands.
///
/// The pin's `responseData` is a `Hashtable` (`RemoteAdminPlugin.cs` 219) and
/// every write in it is a dictionary assignment, so a key never stands twice:
/// 237–238 overwrite whatever the method left under `success` and `error`, and
/// 291's `accepted` overwrites `CheckRegionParams`' `accepted` false at 2470.
/// Assembled by appending, a body that carries one of those keys into its throw
/// would answer two members of one name.
fn overwrite(data: &mut Vec<(String, Value)>, name: &str, value: Value) {
    match data
        .iter_mut()
        .find(|(known, _)| known == name)
        .map(|(_, held)| held)
    {
        Some(held) => *held = value,
        None => data.push((name.to_owned(), value)),
    }
}

/// One member of a request struct, by key. A repeated member name never reaches
/// here: [`MethodCall::parse`] refuses the whole request first, as the pin's
/// deserializer does.
fn find<'a>(members: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    members
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// `Unable to cast object of type '{0}' to type '{1}'.` (2440 and every
/// `(string)` the bodies make), with the type the pinned deserializer boxed the
/// value as.
fn cast_fault(value: &Value, target: &str) -> String {
    format!(
        "Unable to cast object of type '{0}' to type '{1}'.",
        value.clr_type(),
        target
    )
}

/// `(string)value`: the member as text, or the cast fault. A `<nil/>` member
/// casts to null and reads as the empty text here; what the pinned runtime
/// does with the null itself — `UUID.TryParse(null, …)` at 413,
/// `StringToBytes256(null)` at 3189 — is what `messages.json` records.
fn cast_string(value: &Value) -> Result<&str, String> {
    match value {
        Value::String(text) => Ok(text),
        Value::Nil => Ok(""),
        other => Err(cast_fault(other, "System.String")),
    }
}

/// The `(string)requestData[key]` read at 408–409, 441 and 466–467: the
/// member's text, the cast fault for a value that is neither text nor
/// `<nil/>`, and the empty text for a key the request does not carry.
///
/// The absent key does not throw: the deserializer builds a
/// `System.Collections.Hashtable`, whose indexer answers null for a key it
/// does not hold, and `(string)null` reads. `messages.json` records what each
/// of the three bodies then does with the null — the empty parse text for
/// `agent_id` (413 refuses it and answers `Invalid agent_id` with the flag
/// already set), an empty delivery for `message` (the send runs and
/// succeeds), and nothing at all for `from` (whose implementation never
/// reads it). The password the checks read is the one key the pin guards
/// with `Contains` first (2435), which is why [`RemoteAdmin::check`] answers
/// `missing string parameter password` instead.
fn required_string(members: &[(String, Value)], key: &str) -> Result<String, Throw> {
    match find(members, key) {
        None => Ok(String::new()),
        Some(value) => Ok(cast_string(value)?.to_owned()),
    }
}

/// The `(string)` cast at 2463–2464, 2479–2480 and 2489–2490, and in
/// [`RemoteAdmin::check`]'s own password read, folded with the `Contains` and `IsNullOrEmpty` test around
/// it: `None` for an absent key, a `<nil/>` member and an empty string alike,
/// because every one of the three fails the pin's
/// `!String.IsNullOrEmpty((string)…)`.
fn optional_string(members: &[(String, Value)], key: &str) -> Result<Option<String>, String> {
    match find(members, key) {
        None => Ok(None),
        Some(value) => match cast_string(value)? {
            "" => Ok(None),
            text => Ok(Some(text.to_owned())),
        },
    }
}

/// The members the pin's shutdown reply carries when it throws: `accepted` true
/// and nothing else, which the catch at 232–239 answers with `success` false and
/// `error`.
///
/// 565 sets the flag and 566 re-assigns `response.Value` to the table it already
/// held, so the two together are one member and the re-assignment is inert.
/// Every read that can fault in this body is after 565 — 560 logs, 563 takes the
/// reply table and 564 the request table, neither of which throws — so a throw
/// here always carries this member, and unlike Q690's four bodies no shutdown
/// throw can answer `accepted` false.
fn shutdown_members() -> Vec<(String, Value)> {
    vec![("accepted".to_owned(), Value::Boolean(true))]
}

/// `XmlRpcShutdownMethod` 568–584: the wait the request names, and the message
/// the pin announces with it.
///
/// The wait is the raw `Int32` in the request's own unit and not a
/// [`std::time::Duration`], because 578's division quotes its truncated seconds
/// and the timer at 614 refuses a non-positive one; the conversion to a duration
/// is the caller's, after the notices have gone out.
///
/// 571–573 are one `&&` chain and every link is a dictionary test, so the three
/// faces of "not delayed" differ in what they read: an absent `shutdown` fails
/// 571 and 575 is never reached, a `<nil/>` member passes 571 and casts to the
/// empty text and so fails 572's `== "delayed"`, and a value that is neither
/// text nor nil throws the cast fault at 572 itself. 573's `ContainsKey` is the
/// same test a third time, and it is the one that admits a null `milliseconds`
/// into 575's `.ToString()` — which is [`member_value`]'s guard turned the other
/// way, since `ContainsKey` asks the dictionary and not the value.
///
/// 578's `(int)` cast over `timeout / 1000` is inert: `timeout` is already an
/// `Int32`, so the division is C#'s and truncates toward zero, which Rust's
/// `i32 / i32` does too. A negative wait therefore announces a negative or zero
/// number of seconds, and the message at 577–579 is built before it is refused.
fn shutdown_wait(members: &[(String, Value)]) -> Result<(i32, String), String> {
    // 568: the wait the pin starts with, in milliseconds.
    let delayed = match find(members, "shutdown") {
        None => false,
        Some(value) => cast_string(value)? == "delayed",
    };
    // 573: `ContainsKey`, which admits a null value into the parse at 575.
    let timeout = if delayed {
        match find(members, "milliseconds") {
            None => None,
            Some(value) => Some(int32_member(value)?),
        }
    } else {
        None
    };
    match timeout {
        None => Ok((SHUTDOWN_WAIT_MS, SHUTDOWN_NOW.to_owned())),
        Some(timeout) => {
            // 578: `timeout / 1000`, C#'s integer division, which truncates
            // toward zero and so answers a negative wait with a negative or zero
            // count of seconds. The divisor is 578's thousand, not 568's 2000.
            let seconds = timeout / 1000;
            Ok((
                timeout,
                format!(
                    "Region is going down in {seconds} second(s). Please save what you are doing and log out."
                ),
            ))
        }
    }
}

/// 586–611's test, folded: which of the pin's two walks the request asks for, or
/// neither.
///
/// 586–587 are `ContainsKey("noticetype")` and the `== "dialog"` test, and the
/// else branch at 598 inverts the same key at 600–601: `!ContainsKey` or
/// `!= "none"` asks for the general alert. A `<nil/>` member reads the empty text
/// through [`cast_string`], fails both tests and reaches the alert, and a value
/// that is neither text nor nil throws the cast fault at 587 or 601. The three answers
/// are therefore `dialog`, neither, and the alert, with the alert also carrying
/// every face the two tests leave in — the empty text, `"none"`'s siblings and
/// any other word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShutdownNotice {
    /// 593–595: `IDialogModule.SendNotificationToUsersInRegion(UUID.Zero,
    /// "System", message)`, whose two from-fields the implementation never
    /// reads (Q691's `admin_dialog` records it).
    Dialog,
    /// 606–608: `IDialogModule.SendGeneralAlert(message)`, which is Q691's
    /// `admin_broadcast`.
    Alert,
}

fn shutdown_notice(members: &[(String, Value)]) -> Result<Option<ShutdownNotice>, String> {
    let noticetype = match find(members, "noticetype") {
        // 600: `!ContainsKey` is the alert's own arm, so an absent key never
        // reaches a cast.
        None => return Ok(Some(ShutdownNotice::Alert)),
        Some(value) => cast_string(value)?,
    };
    if noticetype == "dialog" {
        return Ok(Some(ShutdownNotice::Dialog));
    }
    if noticetype == "none" {
        return Ok(None);
    }
    Ok(Some(ShutdownNotice::Alert))
}

/// `XmlRpcRestartMethod` 290–292's three flags, in the order the pin sets them.
///
/// The reply is re-ordered into ordinal key order at the dispatch, so the order
/// here is the pin's and not the answer's. The catch at 390–396 logs, sets
/// `rebooting` false and rethrows, so a throw after 292 answers `success` false,
/// `accepted` true and `rebooting` false. The two throws before it — 283's
/// `CheckRegionParams` and 285's `GetSceneFromRegionParams` — answer that flag
/// too, the catch sitting around them as well, over only the members those two
/// reads themselves pushed; the body adds the flag at their call sites, because
/// the fold is shared with bodies whose pin-side catch never sets it.
fn restart_rows(success: bool, rebooting: bool) -> Vec<(String, Value)> {
    vec![
        ("success".to_owned(), Value::Boolean(success)),
        ("accepted".to_owned(), Value::Boolean(true)),
        ("rebooting".to_owned(), Value::Boolean(rebooting)),
    ]
}

/// `XmlRpcRestartMethod` 294–329: the wait the request names, or the cancel.
///
/// 297's `ContainsKey("alerts")` wins over 316's `ContainsKey("milliseconds")`,
/// so a request carrying both reads only the first. 299 splits on
/// `Util.SplitCommaArray` — the one-character `','` array (`Util.cs`), which is
/// Rust's `split(',')` including its empty-entry rule, so an empty member is one
/// entry and not none.
///
/// 300's cancel test needs the split to be exactly one entry **and** that entry
/// to read as `-1`, so `"-1"` cancels and `"-1,30"` sums to 29. 307–310 then set
/// the total to zero and add every entry to it, which is where
/// [`remote-admin.alert-count`](../../../docs/limits/remote-admin.alert-count.md)
/// bites: the pin sums a list of any length its body bound admits, and Ferroan
/// counts the entries and refuses past sixty-four before it splits the text or
/// converts any entry, so a crossing costs one count of the separators and not
/// one split, one allocation or one parse per entry. Under that bound the
/// running total cannot overflow an `i64` —
/// sixty-four entries of [`i32::MAX`] is well inside it — so the additions are
/// plain and the count the pin's `int` wraps at is not a face here.
///
/// 318 and 319 are the `milliseconds` arm: `-1` cancels and anything else is
/// divided by 1000 with C#'s truncating division, so a wait of 1500 ms is one
/// second and a wait of 999 ms is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RestartWait {
    /// 302 or 321: the cancel, which 331–337 answers and returns from.
    Cancel,
    /// 294, 307 or 326: the wait in seconds, which may be negative.
    Seconds(i64),
}

fn restart_wait(members: &[(String, Value)]) -> Result<RestartWait, String> {
    if let Some(alerts) = find(members, "alerts") {
        let text = member_text(alerts)?;
        // The bound, counted before the split and before any entry is converted.
        // The count comes from the separators and not from the split's own
        // length: `split` builds one fat pointer per entry, so on a member the
        // body bound admits it would allocate on the order of a gigabyte before
        // the bound could refuse it, and a bound that costs more than the work
        // it bounds is not a bound. Counting the commas scans the text and
        // allocates nothing, and reports the count the list really held.
        let entries = text.matches(',').count() + 1;
        if entries > ALERT_COUNT_LIMIT as usize {
            ferroan_diag::refuse(
                REMOTE_ADMIN_ALERT_COUNT,
                Kind::Hard,
                ALERT_COUNT_LIMIT,
                entries as u64,
                "remote-admin",
            );
            return Err(ALERT_COUNT_EXCEEDED.to_owned());
        }
        let times: Vec<&str> = text.split(',').collect();
        // 300: the cancel test, whose entry is read with `Convert.ToInt32`
        // and which an empty member splits into one empty entry that reads the
        // format fault rather than zero.
        if times.len() == 1 && crate::create_region::parse_int32_text(times[0])? == -1 {
            return Ok(RestartWait::Cancel);
        }
        // 305–311: the total, which the pin starts at zero and adds every entry
        // to. An empty entry reads the format fault here too, so the sum never
        // sees one.
        let mut seconds = 0_i64;
        for entry in &times {
            seconds += i64::from(crate::create_region::parse_int32_text(entry)?);
        }
        return Ok(RestartWait::Seconds(seconds));
    }
    if let Some(milliseconds) = find(members, "milliseconds") {
        let milliseconds = int32_member(milliseconds)?;
        if milliseconds == -1 {
            return Ok(RestartWait::Cancel);
        }
        // 326: `milliseconds / 1000`, C#'s integer division; 320 logs the cancel.
        return Ok(RestartWait::Seconds(i64::from(milliseconds / 1000)));
    }
    // 294: the wait the pin starts with.
    Ok(RestartWait::Seconds(i64::from(RESTART_WAIT_SECONDS)))
}

/// The `.ToString()` at 299 and 318, on the boxed value the deserializer holds:
/// the text for a string, the .NET spelling for the rest, and the null
/// reference for a `<nil/>` member, whose `.ToString()` dereferences nothing.
///
/// [`member_value`] filters a null out and [`cast_string`] reads it as the empty
/// text; neither is the pin's rule here, because 299 and 318 call `.ToString()`
/// on the boxed object and not a `(string)` cast. A `<nil/>` member therefore
/// throws the null reference at 299 and 318 exactly as it does at 575.
fn member_text(value: &Value) -> Result<String, String> {
    if matches!(value, Value::Nil) {
        return Err(NULL_REFERENCE.to_owned());
    }
    Ok(value.display_text())
}

/// `Int32.Parse(requestData["milliseconds"].ToString())` at 318 and 575: the
/// member as the pin's own parse reads it, with the null reference first.
///
/// The parse is [`crate::create_region::parse_int32_text`]'s and not a
/// `str::parse`, because the two disagree on the faces the wire can carry — a
/// leading plus, surrounding whitespace, a trailing null, and the overflow text
/// — and the pin's messages for those are recorded rather than derived.
fn int32_member(value: &Value) -> Result<i32, String> {
    let text = member_text(value)?;
    crate::create_region::parse_int32_text(&text)
}

/// `CheckStringParameters` 2431–2446 for one name: the key present, and its
/// value neither null nor empty, as text.
///
/// The pin runs the whole array in one call, so a request missing both names
/// throws on the first; [`RemoteAdmin::user_exists`] calls this once per name,
/// in the array's order, and gets the same. Both failures set `accepted` false
/// before they throw (2437 and 2442), and that member rides the [`Throw`] into
/// the reply the way [`RemoteAdmin::check`]'s password failures do — but this
/// one belongs to a body rather than to the checks in front of it, so it carries
/// the member itself.
///
/// A value that is neither text nor `<nil/>` is the cast fault at 2440 and not
/// "is empty": `String.IsNullOrEmpty` takes its argument from a `(string)` cast
/// that throws first, and no `accepted` member goes with it. A `<nil/>` member,
/// on the other hand, is a key the `Hashtable` holds with a null value, so
/// `Contains` at 2435 is true and `(string)null` reads; that and an empty
/// `<string></string>` — which the deserializer boxes as the null, as
/// [`RemoteAdmin::check`] records for the password — both reach 2440 and answer
/// "is empty". [`required_string`] is the pin's bare `(string)requestData[key]`
/// read with neither test around it, which is what a body reads a member it has
/// already guarded.
fn check_string_param(members: &[(String, Value)], key: &str) -> Result<String, Throw> {
    /// `accepted` false (2437, 2442) with the message the pin throws.
    fn refused(message: String) -> Throw {
        Throw {
            members: vec![("accepted".to_owned(), Value::Boolean(false))],
            message,
        }
    }
    match find(members, key) {
        None => Err(refused(format!("missing string parameter {key}"))),
        Some(Value::Nil) => Err(refused(format!("parameter {key} is empty"))),
        Some(Value::String(text)) if text.is_empty() => {
            Err(refused(format!("parameter {key} is empty")))
        }
        Some(Value::String(text)) => Ok(text.clone()),
        Some(other) => Err(Throw::new(cast_fault(other, "System.String"))),
    }
}

/// The `accepted` true a heightmap body sets before the work that can throw
/// (507 and 541). The pin carries no catch in either method, so an uncaught
/// loader exception propagates to `InvokeXmlRpcMethod`'s catch (232–239) with
/// `accepted` already set; the [`Throw`] carries the member the same way.
fn accepted_throw(message: impl Into<String>) -> Throw {
    Throw {
        members: vec![("accepted".to_owned(), Value::Boolean(true))],
        message: message.into(),
    }
}

/// The `(string)requestData["xml_version"]` read (1850–1854 and 1902–1906):
/// the default `"1"` for an absent key, the empty text for a `<nil/>` member
/// — what null reads as in the `String.Format` at 1867 and 1919 — the text
/// as it stands, and the cast fault for a value neither text nor `<nil/>`.
/// This is not [`check_string_param`]: an empty member is not "is empty"
/// here, it rides to the switch's default arm.
fn xml_version(members: &[(String, Value)]) -> Result<String, Throw> {
    match find(members, "xml_version") {
        None => Ok("1".to_owned()),
        Some(Value::Nil) => Ok(String::new()),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(other) => Err(Throw::new(cast_fault(other, "System.String"))),
    }
}

/// The version switch (1856–1868 and 1908–1920): `"1"` is the original XML
/// walk, `"2"` the XML2 walk, and anything else the default arm's text with
/// the version interpolated — the empty read formats as "unknown Xml format".
fn xml_format(version: &str) -> Result<SceneXmlFormat, Throw> {
    match version {
        "1" => Ok(SceneXmlFormat::Original),
        "2" => Ok(SceneXmlFormat::Xml2),
        other => Err(Throw::new(format!("unknown Xml{other} format"))),
    }
}

/// A decode refusal as the pin's throw, with the log lines the terrain module
/// writes beside it. `stream` picks the path's own texts: the file path
/// (`TerrainModule.LoadFromFile` 355–400) catches `NotImplementedException`
/// at 377–381 and `FileNotFoundException` at 382–386 and wraps both, and its
/// image row answers the `IOException` the pin's `LoadFile` throws
/// (`GenericSystemDrawing.cs` 66–67) with no log at all; the stream path
/// (`LoadFromStream` 450–478) catches only the first (465–469), and its image
/// row answers the `IOException` the pin's `LoadStream` throws at 106–107.
/// `IoText` is the caught text the pin interpolates verbatim (390, and
/// `error.rs`'s own doc names this site); the variants no pin text was
/// established for answer Ferroan's own Display, the pin's loaders answering
/// `IOException` texts that vary by loader. `docs/found/Q734.md` records the
/// owed comparisons.
fn decode_error(error: TerrainError, file: &str, stream: bool) -> Throw {
    match error {
        TerrainError::FileMissing => {
            // 384's log and 385's throw — the throw text is the pin's own
            // unterminated one, missing its closing parenthesis at 385.
            tracing::error!(
                target: "ferroan::remote-admin",
                "[TERRAIN]: Unable to load heightmap, file not found. (A directory permissions error may also cause this)"
            );
            accepted_throw(format!(
                "unable to load heightmap: file {file} not found (or permissions do not allow access"
            ))
        }
        TerrainError::NoLoader => {
            // 398 and 399 on the file path, 476 and 477 on the stream path —
            // the same two lines both.
            tracing::error!(
                target: "ferroan::remote-admin",
                "[TERRAIN]: Unable to load heightmap, no file loader available for that format."
            );
            accepted_throw(format!(
                "unable to load heightmap from file {file}: no loader available for that format"
            ))
        }
        TerrainError::ParserUnsupported(loader) => {
            // 379 and 380 on the file path, 467 and 468 on the stream path —
            // the same two lines both.
            tracing::error!(
                target: "ferroan::remote-admin",
                "[TERRAIN]: Unable to load heightmap, the {loader} parser does not support file loading. (May be save only)"
            );
            accepted_throw(format!(
                "unable to load heightmap: parser {loader} does not support loading"
            ))
        }
        TerrainError::ImageDecode => {
            // The pin's `IOException` the loaders throw with no log and no
            // wrap: the file row's text names the file, the stream row's does
            // not.
            if stream {
                accepted_throw("Failed to decode image from stream")
            } else {
                accepted_throw(format!("Failed to load image from {file}"))
            }
        }
        // `IoText` is the pin's own text verbatim; the rest answer Ferroan's
        // own Display above (docs/found/Q734.md).
        other => accepted_throw(other.to_string()),
    }
}

/// The gate's verdict as the pin's throw: `LoadFromFile`'s size refusal
/// (366–371) logged at 389 and wrapped at 387–391, and the merge's null
/// channel (462) as the null-reference the pin's runtime throws. The merge
/// path never answers `WrongSize` — 462 carries no gate — and the file path
/// never answers `NoChannel`, its gate naming the region's own target; each
/// arm answers the other's text so neither variant is unhandled.
fn install_refusal(refusal: HeightmapInstallRefusal) -> Throw {
    match refusal {
        HeightmapInstallRefusal::WrongSize { width, height } => {
            let message = format!("wrong size, use a file with size {width} x {height}");
            tracing::error!(
                target: "ferroan::remote-admin",
                "[TERRAIN]: Unable to load heightmap: {message}"
            );
            accepted_throw(format!("Unable to load heightmap: {message}"))
        }
        HeightmapInstallRefusal::NoChannel => accepted_throw(NULL_REFERENCE),
    }
}

/// The name [`read_xml_file`] opens for the v2 reader when the name is not an
/// `http` or `https` URL: `XmlTextReader`'s string constructor (237) resolves
/// the name as a URI, so a `file:` scheme names the file behind it — percent
/// decoded through the URL grammar, which is what turns `file:///a%20b` into
/// `/a b` — and every other name stands as the path it is. A `file:` name the
/// grammar will not map to a path (a host that is not localhost, a
/// non-hierarchical shape, and on Windows a host-less name that carries no
/// drive letter, whose mapping that grammar reserves for `file:///C:/a%20b`)
/// stands as the path it is too, and answers the reader's own not-found text
/// rather than a parse of its parts. The mapping is the host's own: the test
/// in `p577a_rules` carries one arm per host for that reason.
fn xml2_source(filename: &str) -> String {
    reqwest::Url::parse(filename)
        .ok()
        .filter(|url| url.scheme() == "file")
        .and_then(|url| url.to_file_path().ok())
        .and_then(|path| path.to_str().map(str::to_owned))
        .unwrap_or_else(|| filename.to_owned())
}

/// The XML file read behind v1's gate's second source (`SceneXmlLoader.cs`
/// 49) and v2's ungated reader (235–240): the bytes, or the failure text
/// [`xml_read_failure`] maps. The read stops one byte past
/// `remote-admin.scene-xml-bytes`, so the body's charge guards an allocation
/// and not only a parse: v2 carries no `is_file()` gate, and a name that
/// opens but never ends would otherwise be read until the process dies. The
/// charge then answers the refusal, with the cut's length in its text.
fn read_xml_file(filename: &str) -> Result<Vec<u8>, Throw> {
    let mut file = std::fs::File::open(filename)
        .map_err(|error| Throw::new(xml_read_failure(&error, filename)))?;
    let mut document = Vec::new();
    file.by_ref()
        .take((MAX_SCENE_XML_BYTES + 1) as u64)
        .read_to_end(&mut document)
        .map_err(|error| Throw::new(xml_read_failure(&error, filename)))?;
    Ok(document)
}

/// The XML read failure's text: `XmlTextReader` over a name that resolves to
/// no file answers `FileNotFoundException`'s "Could not find file '{0}'.", a
/// permission the open refuses answers `UnauthorizedAccessException`'s
/// "Access to the path '{0}' is denied.", and every other errno the caught
/// `IOException`'s bare strerror text. The not-found text is the pin's own,
/// measured at the pin: case 30 of
/// `fixtures/remote-admin/xml-heightmap.json` records it and the replay
/// requires it byte for byte; the permission text is read off .NET's message.
fn xml_read_failure(error: &std::io::Error, filename: &str) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => format!("Could not find file '{filename}'."),
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::IsADirectory => {
            format!("Access to the path '{filename}' is denied.")
        }
        _ => strerror_text(error),
    }
}

/// The XML write failure's text: the serialiser's `FileStream(fileName,
/// FileMode.Create)` open (`SceneXmlLoader.cs` 82–101 and 166–185) answers
/// the `UnauthorizedAccessException` of "Access to the path '{filename}' is
/// denied." and the `DirectoryNotFoundException` of "Could not find a part
/// of the path '{filename}'.", and every other errno the bare strerror text.
/// Unlike the heightmap save's module catch (420), which takes only
/// `IOException`, the method's bare catch (1924–1929) takes both and the
/// dispatcher reports the message verbatim as the `error` member.
fn xml_write_failure(error: &std::io::Error, filename: &str) -> String {
    match error.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::IsADirectory => {
            format!("Access to the path '{filename}' is denied.")
        }
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => {
            format!("Could not find a part of the path '{filename}'.")
        }
        _ => strerror_text(error),
    }
}

/// The `strerror` text of an `io::Error` with Rust's " (os error N)" suffix
/// cut, because the pin interpolates .NET's message — the bare strerror text
/// — and never the number. (`terrain_formats`' private `io_message` is the
/// same cut; the region crate cannot reach it.)
fn strerror_text(error: &std::io::Error) -> String {
    let text = error.to_string();
    match text.rfind(" (os error ") {
        Some(at) => text[..at].to_owned(),
        None => text,
    }
}

/// The heightmap save's failure line (425–426): the module's fall-through
/// after the caught write failure (420–423) and the no-writer arm of its
/// loader walk (412), naming the valid extensions the writer table holds.
fn save_failure_line(region_name: &str, file: &str) {
    tracing::error!(
        target: "ferroan::remote-admin",
        "[TERRAIN]: Could not save terrain from {region_name} to {file}. Valid file extensions are {}",
        terrain_formats::supported_file_extensions()
    );
}

/// Ferroan's own message for a frame the body could not reach after its guard
/// matched one (a scene that stopped between the two reads), carried through
/// the pin's catch shape. The pin has no state this answers: its manager holds
/// the scene or the lookup misses. docs/found/Q691.md records it.
const SCENE_NOT_RUNNING: &str = "the region's scene is not running";

/// `VersionInfo.SimulationServiceVersionSupportedMin` and `…Max`
/// (VersionInfo.cs 78–79), the two floats `ServerBase.GetVersionText`
/// (ServerBase.cs 766–769) writes into the version text. `0.3f` and `0.8f`
/// write as `0.3` and `0.8` in the invariant culture, which is the only
/// culture a float formats identically in on both sides.
const SIM_VERSION_MIN: &str = "0.3";
const SIM_VERSION_MAX: &str = "0.8";

/// The `version` member [`RemoteAdmin::version`] answers: the pin's layout
/// (`Version: {m_version} (SIM-0.3/0.8)`, ServerBase.cs 766–769) around
/// Ferroan's own build text, the `Ferroan <version>` spelling Q435's answer 5
/// and `docs/found/Q460.md`'s recording convention hold. The pin's middle is
/// `VersionInfo.Version` padded to 48 characters with a `.version` or git
/// suffix appended (`EnhanceVersionInformation`, ServerBase.cs 735–764); the
/// padding and the suffix are the pin's build environment, not its behavior,
/// and docs/found/Q691.md records their absence as the row's one divergence
/// in this text.
fn opensim_version_text() -> String {
    format!(
        "Version: {} (SIM-{SIM_VERSION_MIN}/{SIM_VERSION_MAX})",
        concat!("Ferroan ", env!("CARGO_PKG_VERSION"))
    )
}

/// The caller's message cut to one recipient's bound, on the rule the feed
/// builders re-apply (Q691).
///
/// The pin passes `message` by reference to every recipient's
/// `SendAlertMessage`/`SendAgentAlertMessage`, and each call runs
/// `Util.StringToBytes256` (Util.cs 2880–2883 → `Utils.StringToBytes(str,
/// 255)`): the field is the text up to its first NUL, cut whole at 254 bytes,
/// plus a terminator — `crates/ferroan-client/src/arrival.rs`'s
/// `string_to_bytes`, whose 255-maximal rule the packet builders own. Ferroan
/// clones the text once per recipient at the door, so the body cuts it here,
/// at `floor_char_boundary(min(len, 254))` — the builder's own cut point
/// before it appends the terminator. The builder re-applies the whole rule to
/// the cut and answers the same bytes it would answer for the caller's whole
/// text (the NUL stop and the terminator are idempotent over the cut, and the
/// "/" the agent-alert builder prepends shifts both readings by the same one
/// byte), while the per-recipient clones stay bounded where
/// [`MAX_REQUEST_BODY`]'s 250 MB does not.
fn bounded_message(message: &str) -> String {
    let mut end = message.len().min(254);
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message[..end].to_owned()
}

/// A `methodResponse` carrying a fault, in the layout `http.json` records for
/// "a method nobody registered": `faultCode` as an `i4` and `faultString` as a
/// string, members in ordinal order.
pub(crate) fn fault(code: i32, message: &str) -> Vec<u8> {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><fault><value><struct>",
    );
    out.push_str("<member><name>faultCode</name><value><i4>");
    out.push_str(&code.to_string());
    out.push_str("</i4></value></member><member><name>faultString</name><value><string>");
    rpc_escape(message, &mut out);
    out.push_str("</string></value></member></struct></value></fault></methodResponse>");
    out.into_bytes()
}

/// Escape text for an XML-RPC reply the way the pinned writer escapes it.
///
/// `XmlRpcResponseSerializer` writes through `XmlTextWriter`
/// (`tools/remote-admin-oracle/Program.cs`, `Serialize`), which escapes `&`, `<`
/// and `>` in element text and leaves `"`, `'`, tab and line feed alone: the
/// recorded fault string for a method name carrying all five is byte-exact only
/// under those three. That is not [`xml::escape`], which writes all five
/// predefined entities, and the difference shows in a reply a caller can shape,
/// because `HandleXmlRpcRequests` 1262-1269 writes the requested method name
/// back into the fault.
///
/// A character XML 1.0 forbids cannot reach here: the request is parsed as XML
/// first, and the pin's reader refuses one and answers 404.
fn rpc_escape(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(character),
        }
    }
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::String(text) if text.is_empty() => {
            // The writer self-closes an element with no content, so the query's
            // `message` — `String.Empty` at `RemoteAdminPlugin.cs` 1939, which
            // 1959 assigns and `Scene.GetHealth` 6058 never reassigns — goes out
            // as `<string />` and not as an empty pair. `regions.json` records
            // the six of them.
            out.push_str("<string />");
        }
        Value::String(text) => {
            out.push_str("<string>");
            rpc_escape(text, out);
            out.push_str("</string>");
        }
        Value::Integer(number) => {
            out.push_str("<i4>");
            out.push_str(&number.to_string());
            out.push_str("</i4>");
        }
        Value::Double(number) => {
            out.push_str("<double>");
            out.push_str(&number.to_string());
            out.push_str("</double>");
        }
        Value::Boolean(flag) => {
            out.push_str("<boolean>");
            out.push_str(if *flag { "1" } else { "0" });
            out.push_str("</boolean>");
        }
        Value::DateTime(text) => {
            out.push_str("<dateTime.iso8601>");
            rpc_escape(text, out);
            out.push_str("</dateTime.iso8601>");
        }
        Value::Base64(bytes) => {
            out.push_str("<base64>");
            out.push_str(&base64::engine::general_purpose::STANDARD.encode(bytes));
            out.push_str("</base64>");
        }
        // Unreachable: [`write_element`] self-closes a null and returns before it
        // gets here. The arm keeps the match exhaustive, as the same writer's arm
        // does in `crates/ferroan-http/src/xmlrpc.rs` 386–388.
        Value::Nil => {}
        Value::Array(items) => {
            out.push_str("<array><data>");
            for item in items {
                write_element(out, item);
            }
            out.push_str("</data></array>");
        }
        Value::Struct(members) if members.is_empty() => {
            // The same rule as the `<string />` arm above, measured against the
            // pinned `xmlrpc.dll` through the serializer and `XmlTextWriter` the
            // oracle drives: an element with nothing written inside it
            // self-closes. `acl.json` records the two of them, both from
            // `admin_acl_list`'s `users`, which is an empty `Hashtable` on every
            // estate nobody has granted yet.
            out.push_str("<struct />");
        }
        Value::Struct(members) => {
            out.push_str("<struct>");
            for (name, item) in members {
                out.push_str("<member><name>");
                rpc_escape(name, out);
                out.push_str("</name>");
                write_element(out, item);
                out.push_str("</member>");
            }
            out.push_str("</struct>");
        }
        Value::Endpoint => out.push_str("<nil/>"),
    }
}

/// A thread-local sink subscriber, held by a test that dispatches a request.
///
/// The callsite this used to protect is this file's own
/// `Method {name} failed.` `tracing::error!` at 576, which every thrown or
/// refused body reaches. `tracing-core` cached each callsite's `Interest` and
/// recomputed it when a dispatch registered, so a callsite two tests shared
/// could be answered from a registration made on a thread holding none, and a
/// capture test then lost its line. That race is fixed once, in
/// `ferroan_testkit::log_capture` (Q817), which registers two always-interested
/// dispatchers for the life of the process. This guard is the thread-local sink
/// Q693 landed in front of the race; what it costs now is the formatting of the
/// dispatching tests' own lines, which no assertion reads.
///
/// It stays thread-local and installs no process-wide default. A global one
/// collides with `ferroan_log::install`'s `try_init`, which answers
/// `AlreadyInstalled` once any global default stands and the two cannot share
/// one test binary: `cargo xtask check` reddened on
/// `status::tests::the_monitor_report_command_answers_through_the_console_router`
/// when one was installed, at 912 passed and 1 failed. docs/found/Q693.md
/// records that measurement, and it is why Q817's helper registers dispatchers
/// instead of a default.
#[cfg(test)]
fn sink_guard() -> tracing::subscriber::DefaultGuard {
    ferroan_testkit::log_capture::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(std::io::sink)
            .finish(),
    )
}

#[cfg(test)]
mod tests {
    use super::{MethodCall, Mount, Reply, Value, double_number, reset_land_request_log, sample};

    /// The head reads the name a document carries and not the body's every byte,
    /// which is what [`super::Source`] routes on. Every row is a body the pin's
    /// lookup at 1201-1213 answers on its *parsed* name, so the head has to agree
    /// with that and not with a byte string: the first three rows are the grid
    /// call the routing exists for, and the rest carry
    /// `<methodName>grid_instant_message</methodName>` without naming the method
    /// — escaped in a parameter, as a raw element inside one, in a CDATA section,
    /// in a comment, in a declaration's internal subset — or name a method of
    /// their own. A row routed that the pin would have answered itself hands that
    /// body to a handler that does not know it.
    ///
    /// The fourth row is the one the byte scan this replaced got wrong: a comment
    /// ahead of the name is markup the document holds bytes in, and the reader
    /// skips it as it skips every other, so the name behind it is read.
    #[test]
    fn the_head_reads_the_name_a_document_carries() {
        let element = "<methodName>grid_instant_message</methodName>";
        let cases: [(&str, bool); 11] = [
            (
                "<methodCall><methodName>grid_instant_message</methodName><params><param>",
                true,
            ),
            (
                // A real grid call whose parameter text carries a comment: the
                // name is the root's own child and the comment stands inside a
                // parameter, so neither is in the way.
                "<methodCall><methodName>grid_instant_message</methodName><params><param><value><string><!-- c -->",
                true,
            ),
            (
                // A comment, a CDATA section and a declaration's internal subset
                // all ahead of the name.
                &format!(
                    "<!DOCTYPE methodCall [<!ENTITY e \"{element}\">]><!-- c --><methodCall><![CDATA[{element}]]><!-- c --><methodName>grid_instant_message</methodName>"
                ),
                true,
            ),
            (
                "<methodCall><methodName> grid_instant_message </methodName><params>",
                false,
            ),
            (
                "<methodCall><methodName>admin_broadcast</methodName><params><param><value><struct><member><name>message</name><value><string>",
                false,
            ),
            (
                // The element escaped inside a parameter.
                "<methodCall><methodName>admin_broadcast</methodName><params><param><value><string>&lt;methodName&gt;grid_instant_message&lt;/methodName&gt;",
                false,
            ),
            (
                // The element as a raw element inside a parameter, which is
                // well-formed XML and no valid XML-RPC value. The head takes the
                // root's first `methodName` child and this one is not it.
                "<methodCall><methodName>admin_broadcast</methodName><params><param><value><struct><member><name>x</name><value><methodName>grid_instant_message</methodName>",
                false,
            ),
            (
                // The same bytes unescaped, in a CDATA section inside a parameter.
                &format!(
                    "<methodCall><methodName>admin_broadcast</methodName><params><param><value><string><![CDATA[{element}]]></string>"
                ),
                false,
            ),
            (
                // The element in a comment ahead of the parameters.
                &format!(
                    "<methodCall><methodName>admin_broadcast</methodName><!-- {element} --><params>"
                ),
                false,
            ),
            (
                // The element in a CDATA section and nowhere else: the root
                // carries no `methodName` child at all, which is the pin's blank
                // name at 1201-1203 and the parse's answer.
                &format!("<methodCall><![CDATA[{element}]]></methodCall>"),
                false,
            ),
            (
                // The element as an entity's value in a declaration's internal
                // subset, and the name the root carries is another one.
                &format!(
                    "<!DOCTYPE methodCall [<!ENTITY e \"{element}\">]><methodCall><methodName>admin_broadcast</methodName>"
                ),
                false,
            ),
        ];
        for (body, routed) in cases {
            let source = read(Mount::Shared, false, &[body.as_bytes()])
                .unwrap_or_else(|reply| panic!("{body} answered {reply:?}"));
            assert_eq!(
                super::names_the_grid_method(source.head()),
                routed,
                "{body}"
            );
        }
    }

    /// A body that has not named its method by the message cap is refused under
    /// that cap and not under the admin one, on either kind of body. The name
    /// stands past the padding in both, so neither the comment nor the CDATA row
    /// above reaches it: the cap is applied to what has arrived and not to the
    /// document as a whole.
    #[test]
    fn a_body_that_has_not_named_its_method_is_refused_at_the_message_cap() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        let tail = "<methodName>grid_instant_message</methodName><params/>";
        for prefix in [
            // The name behind a comment, which the old scan refused outright.
            "<methodCall><!-- c -->",
            // The name behind a CDATA section holding a name that is not one.
            "<methodCall><![CDATA[<methodName>admin_broadcast</methodName>]]>",
        ] {
            // The body with the name where it belongs is read and routed.
            let named = format!("{prefix}{tail}");
            let source = read(Mount::Shared, false, &[named.as_bytes()])
                .unwrap_or_else(|reply| panic!("{prefix} named: {reply:?}"));
            assert!(super::names_the_grid_method(source.head()));
            assert_eq!(source.body().len(), named.len());
            // The same bytes with a message's worth of padding ahead of the name.
            // The name is still in the body and the head would still read it, but
            // the cap holds while the name is not known, so the frame that crosses
            // the cap ends the request and the name behind it is never reached.
            let past = format!("{prefix}{}{tail}", "x".repeat(inbound));
            let refused = read(Mount::Shared, false, &[past.as_bytes()]).err();
            assert_eq!(refused, Some(Reply::TooLarge), "{prefix} unnamed");
            // The bytes read are the frame that crossed the cap and not the whole
            // body, which is 1 MiB and the tail longer.
            assert!(
                past.len() > inbound + tail.len(),
                "the body must be past the cap for the row to mean anything"
            );
        }
    }

    /// A raw body is refused at the message cap while its name is not known, and
    /// not at the admin cap after the whole body has been collected. This is the
    /// frame the old collect loop spent: it read up to 250 MiB before any bound
    /// the name chose was applied.
    #[test]
    fn a_raw_body_is_refused_frame_by_frame_at_the_message_cap() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        let head = b"<methodCall><params><param><value><string>".to_vec();
        let mut source = super::Source::new(false, Mount::Shared);
        // 4 KiB frames, so the refusal lands several frames inside the body and
        // not on the first one.
        let frame = vec![b'x'; 4096];
        let mut pushed = 0;
        let refused = loop {
            if pushed == 0 {
                if let Err(reply) = source.push(&head) {
                    break reply;
                }
            } else if let Err(reply) = source.push(&frame) {
                break reply;
            }
            pushed += 1;
            if pushed > 4 * inbound / frame.len() + 8 {
                panic!("the body was never refused");
            }
        };
        assert_eq!(refused, Reply::TooLarge);
        // The frames read are the ones up to and including the frame that crossed
        // the cap, and no more: a body that keeps sending past a bound is refused
        // and not collected.
        assert!(source.body().len() <= inbound + frame.len());
        assert!(source.body().len() > inbound.saturating_sub(frame.len()));
    }

    /// A frame larger than the mount's raw bound is refused before it is copied,
    /// so the source holds none of it and the request allocates no more than the
    /// bound says. A chunked body carries no declared `Content-Length` for the
    /// check ahead of the read to refuse on, and the size of one frame is the
    /// transport's to decide, so charging after the copy bounds the buffer and
    /// not the allocation.
    ///
    /// The inbound mount is the one tried here: its raw bound is a megabyte,
    /// where the shared mount's is 250 MiB and a frame past it is not a frame a
    /// test should hold. [`Source::push`] charges the two alike.
    #[test]
    fn a_frame_past_the_raw_bound_is_refused_before_it_is_copied() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        let frame = vec![b'x'; inbound * 2];
        let mut source = super::Source::new(false, Mount::Inbound);
        assert_eq!(source.push(&frame), Err(Reply::TooLarge));
        assert!(
            source.body().is_empty(),
            "the frame went into the source before the bound refused it"
        );
        // The drain is charged on what the listener consumed and not on what
        // the source holds: the refused frame left the wire and is counted once,
        // so the raw budget it crossed is the budget the drain finds exhausted.
        assert_eq!(source.raw_len(), 0);
        assert_eq!(source.consumed_len(), frame.len());
        // A frame that fits is taken, and the frame that crosses after it is
        // refused whole: what the source holds is the frames already taken and
        // not the one that ended the request.
        let mut source = super::Source::new(false, Mount::Inbound);
        assert_eq!(source.push(&frame[..inbound / 2]), Ok(()));
        assert_eq!(source.body().len(), inbound / 2);
        assert_eq!(source.push(&frame), Err(Reply::TooLarge));
        assert_eq!(
            source.body().len(),
            inbound / 2,
            "the frame that crossed the bound was copied into the source anyway"
        );
        assert_eq!(source.raw_len(), inbound / 2);
        assert_eq!(source.consumed_len(), inbound / 2 + frame.len());
    }

    /// A gzip body's checksum stands at the end of the stream, so a document that
    /// is whole behind a damaged trailer is refused and not dispatched. The pin
    /// reads the stream inside the deserialize block at 1176-1189, whose catch
    /// leaves the request null and answers the 404 set at 1137.
    #[test]
    fn a_damaged_checksum_behind_a_complete_document_is_refused() {
        let body = grid_call(&spanning_message());
        let stream = stream_of(&body);
        // The trailer is the last eight bytes: CRC32 then the input size. One bit
        // flipped in either is the damage, and both are tried because a decoder
        // is entitled to notice one and not the other.
        for at in [stream.len() - 8, stream.len() - 1] {
            let mut damaged = stream.clone();
            damaged[at] ^= 0x01;
            assert_eq!(
                read(Mount::Shared, true, &[&damaged]).err(),
                Some(Reply::NotFound),
                "a bit flipped at {at}"
            );
            assert_eq!(
                read(Mount::Inbound, true, &[&damaged]).err(),
                Some(Reply::NotFound),
                "a bit flipped at {at}, on the region's port"
            );
        }
        // The same body undamaged is read, and its checksum is sound.
        let source = read(Mount::Shared, true, &[&stream]).unwrap();
        assert_eq!(source.body(), body.as_bytes());
        assert!(super::names_the_grid_method(source.head()));
    }

    /// Once the name is known its own cap holds for the whole body: the message
    /// cap for the grid one and the admin cap for the rest. A gzip body past the
    /// message cap is refused under the bound its name chose, which is the leg
    /// that says which of the two it was.
    #[test]
    fn a_named_body_is_read_under_the_cap_its_name_chose() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        let padding = "x".repeat(inbound + 4096);
        for (name, grid) in [
            (crate::grid_instant_message::METHOD, true),
            ("admin_broadcast", false),
        ] {
            let body = format!(
                "<methodCall><methodName>{name}</methodName><params><param><value><string>{padding}</string>"
            );
            let stream = stream_of(&body);
            let read = read(Mount::Shared, true, &[&stream]);
            if grid {
                // The grid call keeps the message cap, so the padding past it is
                // refused and the leg is the message one.
                assert_eq!(read.err(), Some(Reply::TooLarge), "{name}");
            } else {
                // The admin call is read whole under the admin cap, and the head
                // routes it to the parse and not to the handler.
                let source = read.unwrap_or_else(|reply| panic!("{name}: {reply:?}"));
                assert_eq!(source.body().len(), body.len());
                assert!(!super::names_the_grid_method(source.head()));
            }
        }
        // The region's port caps its frames at the message cap and holds there,
        // so an admin body past it is refused on either mount's gzip leg.
        let body = format!(
            "<methodCall><methodName>admin_broadcast</methodName><params><param><value><string>{padding}</string>"
        );
        let stream = stream_of(&body);
        assert_eq!(
            read(Mount::Inbound, true, &[&stream]).err(),
            Some(Reply::TooLarge)
        );
    }

    /// A raw body's frames *are* the body, so its cap is charged on every frame
    /// — and the head is read off the frame that crossed before that frame is
    /// charged, on this encoding as on the compressed one. A well-formed admin
    /// body arriving whole in one frame is named by that frame and read under the
    /// admin's bound; charged first, the open cap refused it, and the very same
    /// body split across frames was named at the first probe and read, so the
    /// two framings of one body answered differently. The pin reads either under
    /// `HttpRequest.cs` 15's 250 MiB and dispatches it.
    #[test]
    fn a_raw_admin_body_whole_in_one_frame_is_named_before_it_is_charged() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        let body = format!(
            "<methodCall><methodName>admin_broadcast</methodName><params><param><value><string>\
             {}</string></value></param></params></methodCall>",
            "x".repeat(inbound + 4096)
        );
        assert!(
            body.len() > inbound,
            "the body must be past the message cap for the row to mean anything"
        );
        let source = read(Mount::Shared, false, &[body.as_bytes()])
            .unwrap_or_else(|reply| panic!("the whole body in one frame: {reply:?}"));
        assert_eq!(source.body().len(), body.len(), "the body is read whole");
        assert!(
            !super::names_the_grid_method(source.head()),
            "the head routed it to the admin's own dispatch"
        );
        // The same body in two frames, which the open cap named at the first
        // probe: the two framings answer alike, and that is the claim.
        let split = body.len() / 2;
        let two = read(
            Mount::Shared,
            false,
            &[&body.as_bytes()[..split], &body.as_bytes()[split..]],
        )
        .unwrap_or_else(|reply| panic!("the same body in two frames: {reply:?}"));
        assert_eq!(two.body().len(), body.len());
        // A body past the cap that names no method is still refused under the
        // message cap: the name is what chooses the cap, and the absence of one
        // leaves the open cap holding.
        let unnamed = format!(
            "<methodCall><params><param><value><string>{}</string></value></param></params></methodCall>",
            "x".repeat(inbound + 4096)
        );
        assert_eq!(
            read(Mount::Shared, false, &[unnamed.as_bytes()]).err(),
            Some(Reply::TooLarge)
        );
    }

    /// An empty body is the pin's 1140-1153 and not a decode, so it is never
    /// handed to a stream: a gzip one that holds nothing answers 404 without
    /// flate2 being asked about it.
    #[test]
    fn an_empty_body_is_refused_before_the_stream_is_built() {
        for gzip in [false, true] {
            assert_eq!(
                read(Mount::Shared, gzip, &[b""]).err(),
                Some(Reply::NotFound)
            );
            assert_eq!(
                read(Mount::Inbound, gzip, &[b""]).err(),
                Some(Reply::NotFound)
            );
        }
    }

    /// A gzip request that spans frames is read whole, and answers the same in
    /// every framing. The reader this replaced started over from a slice of the
    /// frames each time it ran, so the first frame shorter than the stream
    /// itself ended the request: the slice holds no trailer, the end of the slice
    /// reads as the end of the stream, and the 404 that answers is the pin's
    /// answer to a body the caller never sent. The pin wraps the request stream
    /// once (`BaseHttpServer.cs` 1161) and reads from the wrapper at 1181, so
    /// where the transport cut the body is not a fact the decoder can see.
    #[test]
    fn a_gzip_request_reads_whatever_the_frames_are() {
        let body = grid_call(&spanning_message());
        let stream = stream_of(&body);
        assert!(
            stream.len() > 256,
            "the stream must be longer than a frame for the framings to cut it"
        );
        for frames in framings(&stream, 0) {
            let source = read_frames(Mount::Shared, true, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body(), body.as_bytes());
            assert!(
                super::names_the_grid_method(source.head()),
                "in {} frames",
                frames.len()
            );
        }
        // The region's port runs the same reader over the same body.
        for frames in framings(&stream, 0) {
            let source = read_frames(Mount::Inbound, true, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body(), body.as_bytes());
        }
    }

    /// A gzip stream is a sequence of members and the pin's stream reads all of
    /// them, so a document a caller split across two members is one document.
    /// The reader this replaced returned the end of the first member as the end
    /// of the stream and handed the parse the first half of it.
    ///
    /// The framings are the whole stream's *and* the member boundary's, because
    /// the two ask different questions: a framing that cuts inside a member tests
    /// that the decoder survives the transport, and a framing that cuts at the
    /// boundary tests what happens to the member behind it. `0` as the border
    /// gives only the first, which is why this test's earlier run passed while a
    /// frame ending on the lone `0x1f` of the next member's header dropped that
    /// member whole.
    #[test]
    fn a_call_split_over_two_gzip_members_is_read_whole() {
        let body = grid_call(&spanning_message());
        let split = body.len() / 2;
        let stream = members_of(&[&body[..split], &body[split..]]);
        let boundary = stream_of(&body[..split]).len();
        for frames in member_framings(&stream, boundary) {
            let source = read_frames(Mount::Shared, true, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body(), body.as_bytes());
            assert!(
                super::names_the_grid_method(source.head()),
                "in {} frames",
                frames.len()
            );
        }
    }

    /// The second member's trailer stands where the first one's stood, and a
    /// damaged one refuses the body: the pin's stream checks each member's CRC as
    /// it closes it, and the reader this replaced never reached the second member
    /// to check it at all. The measured run is `.scratch/gzprobe3` — .NET 10's
    /// `GZipStream` over two members with the second one's trailer damaged
    /// answers `InvalidDataException`, while bytes after the last member that are
    /// not gzip answer no error at all. `.scratch/gzprobe4` damages the byte this
    /// test damages and not one near it, `Length - 8` flipped with `0x01`, and
    /// answers the same on both runtimes it was run against.
    #[test]
    fn a_damaged_second_member_trailer_is_refused() {
        let body = grid_call(&spanning_message());
        let split = body.len() / 2;
        let mut second = stream_of(&body[split..]);
        // The trailer is the last eight bytes: CRC32 then the input size.
        let at = second.len() - 8;
        second[at] ^= 0x01;
        let first = stream_of(&body[..split]);
        let boundary = first.len();
        let mut damaged = first.clone();
        damaged.extend_from_slice(&second);
        for frames in member_framings(&damaged, boundary) {
            assert_eq!(
                read_frames(Mount::Shared, true, &frames).err(),
                Some(Reply::NotFound),
                "in {} frames",
                frames.len()
            );
            assert_eq!(
                read_frames(Mount::Inbound, true, &frames).err(),
                Some(Reply::NotFound),
                "a bit flipped in the second trailer, on the region's port, in {} frames",
                frames.len()
            );
        }
        // The same two members undamaged are read, so it is the damage that
        // refuses and not the second member.
        let sound = members_of(&[&body[..split], &body[split..]]);
        let source = read_frames(Mount::Shared, true, &[sound])
            .unwrap_or_else(|reply| panic!("the same members undamaged: {reply:?}"));
        assert_eq!(source.body(), body.as_bytes());
    }

    /// Two members whose first is the document's opening tag alone, so the method
    /// name stands in the member behind a cut at the boundary and the head is a
    /// witness of the drop and not only of a length that came out short.
    ///
    /// Returns the stream and the offset the second member starts at. RFC 1952
    /// §2.3.1 puts `0x1f 0x8b` at the head of every member and a frame can end
    /// between them, so a frame's last byte can be a lone `0x1f` — the whole of
    /// what is there to decide on until the next frame arrives or the body ends.
    /// The pin never faces the cut: `BaseHttpServer.cs` 1161 wraps the request
    /// stream once and 1181 reads from the wrapper, so where the transport cut the
    /// body is not a fact the decoder can see. The measured run is
    /// `.scratch/gzprobe4/probe.cs` over this host's dotnet 10.0.14 and 10.0.15,
    /// its output at `.scratch/log/gzprobe4-10.0.14.txt` and
    /// `.scratch/log/gzprobe4-10.0.15.txt`.
    fn members_under_a_lone_header_byte(body: &str) -> (Vec<u8>, usize) {
        let head = "<methodCall>";
        assert!(
            body.starts_with(head),
            "the document must open with the tag the first member carries"
        );
        let first = stream_of(head);
        let second = stream_of(&body[head.len()..]);
        let boundary = first.len();
        let mut stream = first;
        stream.extend_from_slice(&second);
        assert!(
            stream.len() > 2 * 256,
            "the stream must be longer than two frames for the cut to fall inside one"
        );
        (stream, boundary)
    }

    /// A frame that ends on the lone `0x1f` of the next member's header reads the
    /// member behind it.
    ///
    /// The member this drops carries the method name, so the witness is the head
    /// reading no name and the body being half a document. The cut is stated as
    /// bytes and not only as an offset: the first frame carries a whole member and
    /// the lone byte that begins the next one's header, and the framing three
    /// frames long puts that byte in a frame of its own.
    #[test]
    fn a_frame_ending_on_a_lone_header_byte_reads_the_member_behind_it() {
        let body = grid_call(&spanning_message());
        let (stream, boundary) = members_under_a_lone_header_byte(&body);
        let cut_at = boundary + 1;
        let mut frames = framings(&stream, 0);
        frames.extend(framings(&stream, boundary));
        // The cut itself, two frames and then three, the first of each ending on
        // the lone byte.
        frames.push(vec![stream[..cut_at].to_vec(), stream[cut_at..].to_vec()]);
        frames.push(vec![
            stream[..boundary].to_vec(),
            vec![stream[boundary]],
            stream[boundary + 1..].to_vec(),
        ]);
        for framing in &frames {
            let count = framing.len();
            let source = read_frames(Mount::Shared, true, framing)
                .unwrap_or_else(|reply| panic!("{reply:?} in {count} frames"));
            assert_eq!(source.body(), body.as_bytes(), "in {count} frames");
            assert!(
                super::names_the_grid_method(source.head()),
                "in {count} frames"
            );
            let inbound = read_frames(Mount::Inbound, true, framing)
                .unwrap_or_else(|reply| panic!("{reply:?} in {count} frames"));
            assert_eq!(inbound.body(), body.as_bytes(), "in {count} frames");
        }
    }

    /// The same cut with the second member's trailer damaged still refuses the
    /// body: the member behind a lone header byte is read to its own end and its
    /// checksum checked there, and a reader that stopped at the cut reported
    /// success over a member it never decoded.
    #[test]
    fn a_frame_ending_on_a_lone_header_byte_still_checks_the_member_behind_it() {
        let body = grid_call(&spanning_message());
        let head = "<methodCall>";
        let first = stream_of(head);
        let boundary = first.len();
        let mut second = stream_of(&body[head.len()..]);
        // The trailer is the last eight bytes: CRC32 then the input size.
        let at = second.len() - 8;
        second[at] ^= 0x01;
        let mut damaged = first.clone();
        damaged.extend_from_slice(&second);
        let cut_at = boundary + 1;
        let frames = vec![
            vec![damaged[..cut_at].to_vec(), damaged[cut_at..].to_vec()],
            vec![first.clone(), vec![second[0]], second[1..].to_vec()],
        ];
        for framing in &frames {
            let count = framing.len();
            assert_eq!(
                read_frames(Mount::Shared, true, framing).err(),
                Some(Reply::NotFound),
                "in {count} frames"
            );
            assert_eq!(
                read_frames(Mount::Inbound, true, framing).err(),
                Some(Reply::NotFound),
                "a bit flipped in the second trailer, on the region's port, in {count} frames"
            );
        }
        // The same two members undamaged are read, so it is the damage that
        // refuses and not the cut.
        let mut sound = first;
        sound.extend_from_slice(&stream_of(&body[head.len()..]));
        let source = read_frames(Mount::Shared, true, &[sound])
            .unwrap_or_else(|reply| panic!("the same members undamaged: {reply:?}"));
        assert_eq!(source.body(), body.as_bytes());
    }

    /// Bytes after the last member that are not gzip are left unread, which is
    /// what the pin's stream does with them. The measured run is `.scratch/gzprobe3`
    /// over .NET 10's `GZipStream`, and every row below is one of its rows: two
    /// members followed by bytes that are not gzip decode to the two members and
    /// answer no error, one member followed by them answers the one, and bytes that
    /// are not gzip ahead of a gzip header stop the stream at the first of the two.
    #[test]
    fn bytes_past_the_last_member_are_left_unread() {
        // The member in front of the garbage names an admin method and the one
        // behind it names the grid one, so the head reading the first and not the
        // second is the witness that the stream stopped where the pin's stops and
        // not merely that the body came out the same length.
        let first = format!(
            "<methodCall><methodName>admin_broadcast</methodName><params><param><value><string>{}</string>",
            spanning_message(),
        );
        let one = stream_of(&first);
        let garbage = b"not gzip at all".to_vec();
        // The pin's stream stops at bytes that are not gzip, so a second member
        // behind them is never reached.
        let mut stopped = one.clone();
        stopped.extend_from_slice(&garbage);
        stopped.extend_from_slice(&stream_of(&grid_call("hidden")));
        for frames in framings(&stopped, 0) {
            let source = read_frames(Mount::Shared, true, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body(), first.as_bytes());
            assert!(
                !super::names_the_grid_method(source.head()),
                "in {} frames",
                frames.len()
            );
        }
        // The same bytes with the garbage behind the last member rather than ahead
        // of another one: the member is read and the garbage is not.
        let mut trailing = one.clone();
        trailing.extend_from_slice(&garbage);
        for frames in framings(&trailing, 0) {
            let source = read_frames(Mount::Shared, true, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body(), first.as_bytes());
        }
        // A member whose header is only partly here is a member that never
        // finished, and at the real end of the body an unfinished stream is an
        // error. .NET is lenient about it and answers the member behind it with no
        // error; the pin answers 404 either way, because the leniency hands the
        // deserializer a partial document whose catch logs and leaves the request
        // null. The two differ only where a complete member's bytes are a whole
        // document behind a truncated member, which `docs/found/Q868.md` records.
        let mut partial = one.clone();
        partial.extend_from_slice(&one[..4]);
        assert_eq!(
            read(Mount::Shared, true, &[&partial]).err(),
            Some(Reply::NotFound),
            "a member that never finished"
        );
    }

    /// The method-name border is the first 1 MiB of the body and it is looked at
    /// exactly once, whatever the frames are. A name that ends past it does not
    /// choose the admin cap: the reader this replaced ran the head over everything
    /// the frames held, so one frame carrying a name past the border was read
    /// under the admin's 250 MiB and the same body in 256-byte frames was refused
    /// at the message cap, and which of the two a caller got was a fact about the
    /// transport's frame size and not about the body.
    #[test]
    fn a_name_past_the_method_border_does_not_choose_the_admin_cap() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        // A comment a megabyte and a bit long, and the name behind it.
        let body = format!(
            "<methodCall><!--{}--><methodName>admin_broadcast</methodName><params><param><value><string>{}</string>",
            "x".repeat(inbound + 4096),
            "y".repeat(4096),
        );
        let end = body
            .find("<methodName>")
            .unwrap_or_else(|| panic!("{body}"));
        assert!(
            end + "<methodName>admin_broadcast</methodName>".len() > inbound,
            "the name must end past the border for the row to mean anything"
        );
        assert!(body.len() > inbound);
        for frames in framings(body.as_bytes(), inbound) {
            assert_eq!(
                read_frames(Mount::Shared, false, &frames).err(),
                Some(Reply::TooLarge),
                "in {} frames",
                frames.len()
            );
        }
    }

    /// The same border read the other way: a name that ends inside the first MiB
    /// chooses the admin cap whatever the frames are. The reader this replaced
    /// read the head only at a geometric schedule of raw lengths, so a frame that
    /// crossed the message cap between two of them was refused at the message cap
    /// with the name already inside the body and never read.
    #[test]
    fn a_name_inside_the_method_border_is_read_whatever_the_frames_are() {
        let inbound = crate::grid_instant_message::MAX_REQUEST_BODY;
        let body = format!(
            "<methodCall><!--{}--><methodName>admin_broadcast</methodName><params><param><value><string>{}</string>",
            "x".repeat(inbound - 4096),
            "y".repeat(4096),
        );
        let end = body
            .find("<methodName>")
            .unwrap_or_else(|| panic!("{body}"));
        assert!(
            end + "<methodName>admin_broadcast</methodName>".len() < inbound,
            "the name must end inside the border for the row to mean anything"
        );
        assert!(
            body.len() > inbound,
            "the body must be past the border for the row to mean anything"
        );
        for frames in framings(body.as_bytes(), inbound) {
            let source = read_frames(Mount::Shared, false, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body().len(), body.len());
            assert!(
                !super::names_the_grid_method(source.head()),
                "in {} frames",
                frames.len()
            );
        }
        // The framing the schedule skipped: a first frame short of the name, and a
        // second that carries the body past the cap before the next probe.
        let short = inbound - 8192;
        let source = read(
            Mount::Shared,
            false,
            &[&body.as_bytes()[..short], &body.as_bytes()[short..]],
        )
        .unwrap_or_else(|reply| panic!("{short} bytes then the rest: {reply:?}"));
        assert_eq!(source.body().len(), body.len());
        // The same body on the compressed encoding, whose border is counted over
        // the bytes that came out and not over the frames.
        let stream = stream_of(&body);
        for frames in framings(&stream, inbound) {
            let source = read_frames(Mount::Shared, true, &frames)
                .unwrap_or_else(|reply| panic!("{reply:?} in {} frames", frames.len()));
            assert_eq!(source.body().len(), body.len());
        }
    }

    /// Read a whole body through a [`super::Source`], one frame per slice.
    fn read(mount: Mount, gzip: bool, frames: &[&[u8]]) -> Result<super::Source, Reply> {
        let mut source = super::Source::new(gzip, mount);
        for frame in frames {
            source.push(frame)?;
        }
        source.finish()?;
        Ok(source)
    }

    /// The same, over frames that are owned slices rather than borrowed ones.
    fn read_frames(mount: Mount, gzip: bool, frames: &[Vec<u8>]) -> Result<super::Source, Reply> {
        let slices: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
        read(mount, gzip, &slices)
    }

    /// One body through the framings a reader must answer alike: the whole body
    /// in one frame, the body in frames of 256 bytes, and the body split at
    /// `border` one byte before it, at it and one byte after it.
    fn framings(body: &[u8], border: usize) -> Vec<Vec<Vec<u8>>> {
        let border = border.min(body.len());
        let mut out = vec![vec![body.to_vec()]];
        out.push(body.chunks(256).map(<[u8]>::to_vec).collect());
        for at in [border.saturating_sub(1), border, border + 1] {
            if (1..body.len()).contains(&at) {
                out.push(vec![body[..at].to_vec(), body[at..].to_vec()]);
            }
        }
        out
    }

    /// The framings of a stream of two or more members: every framing [`framings`]
    /// gives for the whole stream, and the same three cuts taken at the member
    /// boundary instead of at the border it was given.
    ///
    /// A stream's own framings cut inside members and test that the decoder
    /// survives the transport; the boundary's cut tests what happens to the member
    /// behind it, and `border = 0` never produces it because a member's header
    /// stands at the stream's head and not at its border.
    fn member_framings(stream: &[u8], boundary: usize) -> Vec<Vec<Vec<u8>>> {
        let mut out = framings(stream, 0);
        out.extend(framings(stream, boundary));
        out
    }

    /// Two or more gzip members joined end to end, which is what a caller that
    /// compresses in pieces puts on the wire.
    fn members_of(parts: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            out.extend_from_slice(&stream_of(part));
        }
        out
    }

    /// A message that does not compress away: a thousand counter values in hex.
    ///
    /// A real grid call carries a struct of short members and gzips to under 256
    /// bytes, which no framing of 256 can cut, so every framing a small body is
    /// given collapses to the one it already answers with and the rows below pass
    /// without testing anything. A stream that spans frames is the case they are
    /// about, so the stream has to be longer than a frame.
    fn spanning_message() -> String {
        let mut out = String::new();
        for value in 0..1024_u32 {
            out.push_str(&format!("{value:08x}"));
        }
        out
    }

    /// `flate2::write::GzEncoder` over `body` at the default level, which is what
    /// a .NET `GZipStream` and a viewer's `Content-Encoding: gzip` produce.
    fn stream_of(body: &str) -> Vec<u8> {
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder
            .write_all(body.as_bytes())
            .expect("a buffer takes what it is given");
        encoder.finish().expect("the encoder closes over a buffer")
    }

    /// A grid call of the shape `fixtures/` posts: one parameter struct with the
    /// members the pin's cast at 267-383 reads.
    fn grid_call(message: &str) -> String {
        format!(
            "<methodCall><methodName>grid_instant_message</methodName><params><param><value><struct>\
             <member><name>from_agent_id</name><value><string>00000000-0000-0000-0000-000000000001</string></value></member>\
             <member><name>to_agent_id</name><value><string>00000000-0000-0000-0000-000000000002</string></value></member>\
             <member><name>im_session_id</name><value><integer>1</integer></value></member>\
             <member><name>message</name><value><string>{message}</string></value></member>\
             </struct></value></param></params></methodCall>"
        )
    }

    /// Every `<double>` text the oracle probes, compared against the value the
    /// pinned deserializer boxes for it: `ini.json`'s `double_probes` carry
    /// the capture, and the conversion is compared to that capture rather than
    /// to literals written beside the code. A Double password member's cast
    /// fault names the type and never the value, so the reply is not where the
    /// number can show, and the deserializer's own boxing is.
    #[test]
    fn the_double_member_converts_to_the_value_the_dll_boxes() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/remote-admin/ini.json"))
                .expect("the ini fixture");
        let probes = fixtures["double_probes"]
            .as_array()
            .expect("the double probes");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(probes.len(), 26, "the fixture carries 26 double probes");
        for probe in probes {
            let text = probe["text"].as_str().expect("a probe text");
            if let Some(throw) = probe.get("throw").and_then(serde_json::Value::as_str) {
                assert!(
                    double_number(text).is_err(),
                    "the pin refuses {text:?} with {throw} and the conversion must refuse it too"
                );
                continue;
            }
            let boxed = probe["boxed"].as_str().expect("a boxed value");
            let inner = boxed
                .strip_prefix("Double = [")
                .and_then(|rest| rest.strip_suffix(']'))
                .unwrap_or_else(|| {
                    panic!("the probe records {boxed:?}, which is not a boxed Double")
                });
            let expected = match inner {
                "Infinity" => f64::INFINITY,
                "-Infinity" => f64::NEG_INFINITY,
                "NaN" => f64::NAN,
                other => other
                    .parse::<f64>()
                    .unwrap_or_else(|_| panic!("the recorded value {other:?} is not a number")),
            };
            let converted =
                double_number(text).unwrap_or_else(|()| panic!("{text:?} must convert"));
            if expected.is_nan() {
                assert!(converted.is_nan(), "{text:?} must convert to NaN");
            } else {
                assert_eq!(converted, expected, "the text {text:?}");
            }
        }
    }

    /// Every `<dateTime.iso8601>` text the oracle probes, through
    /// `MethodCall::parse` — the same call `dispatch` makes — compared against
    /// what the pinned deserializer boxes for it: `ini.json`'s
    /// `dateTime_probes` carry the capture. Driving the arm rather than the
    /// validator alone is the point: a change that unwires the validation
    /// fails here as a change that guts the validator does, and the accepted
    /// text's own spelling is required to survive the arm unchanged.
    #[test]
    fn the_date_time_member_accepts_exactly_what_the_dll_parses() {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/remote-admin/ini.json"))
                .expect("the ini fixture");
        let probes = fixtures["dateTime_probes"]
            .as_array()
            .expect("the dateTime probes");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(probes.len(), 28, "the fixture carries 28 dateTime probes");
        for probe in probes {
            let text = probe["text"].as_str().expect("a probe text");
            let body = format!(
                "<methodCall><methodName>m</methodName><params><param><value><struct>\
                 <member><name>password</name><value><dateTime.iso8601>{text}\
                 </dateTime.iso8601></value></member>\
                 </struct></value></param></params></methodCall>"
            );
            if let Some(throw) = probe.get("throw").and_then(serde_json::Value::as_str) {
                assert!(
                    MethodCall::parse(body.as_bytes()).is_err(),
                    "the pin refuses {text:?} with {throw} and the arm must refuse it too"
                );
                continue;
            }
            let boxed = probe["boxed"].as_str().expect("a boxed value");
            assert!(
                boxed.starts_with("DateTime = ["),
                "the probe records {boxed:?}, which is not a boxed DateTime"
            );
            let request = MethodCall::parse(body.as_bytes())
                .unwrap_or_else(|error| panic!("the pin boxes {boxed:?} for {text:?}: {error}"));
            let Value::Struct(members) = request.params.first().expect("the parameter") else {
                panic!("the first parameter is not a struct");
            };
            let (_, member) = members
                .iter()
                .find(|(name, _)| name == "password")
                .expect("the password member");
            assert!(
                matches!(member, Value::DateTime(kept) if kept.as_str() == text),
                "the arm keeps the caller's own text: {member:?}"
            );
        }
    }

    /// A parse error quotes a fixed prefix of the caller's text, cut on a
    /// character boundary, with the text's full length: the warning line
    /// carries no cap of its own and the offending text is the caller's own.
    #[test]
    fn a_long_offending_text_is_cut_on_a_character_boundary() {
        let long = "a".repeat(4000);
        let cut = sample(&long);
        assert!(cut.starts_with(&long[..160]));
        assert!(cut.ends_with("(4000 bytes)"));
        assert!(cut.len() <= 160 + "… (4000 bytes)".len());

        // A cut inside a multi-byte character would panic the slice; this
        // text puts byte 160 in the middle of one.
        let split = format!("{}é{}", "a".repeat(159), "b".repeat(200));
        let cut = sample(&split);
        assert!(cut.starts_with(&"a".repeat(159)));
        assert!(!cut.contains('é'));

        assert_eq!(sample(&"a".repeat(160)).len(), 160);
        assert_eq!(sample("password"), "password");
    }

    /// The reset-land request line is the third record carrying the caller's own
    /// text: a recorded-case-short music URL passes through whole, so
    /// `reset-land.json`'s recorded log comparison holds, and a long one is cut
    /// on a character boundary with its full length appended, so one
    /// authenticated reset cannot put a request-body-cap-sized record into the
    /// log. The cut bounds the length, not the content: a text under the bound
    /// that carries a newline reaches the line as the pin's does, the pin
    /// logging the member whole and escaping nothing.
    #[test]
    fn the_reset_land_request_line_cuts_a_long_music_text() {
        // The fixture's longest recorded musicURL is 28 bytes, far under the cut,
        // so a recorded-case text passes through whole and the log comparison
        // against `reset-land.json` is unaffected.
        let short = "http://example.test/song.mp3";
        let line = reset_land_request_log(None, Some(short), None);
        assert!(line.contains(&format!("musicURL={short}")), "{line}");
        assert!(line.starts_with("Received Reset Land Request group=unchanged "));
        assert!(line.ends_with(" flags=unchanged"));
        // A caller-controlled long text is cut and bounded: the record carries a
        // 160-byte prefix and the full length, never the caller's whole text.
        let long = "a".repeat(4000);
        let line = reset_land_request_log(None, Some(&long), None);
        assert!(
            line.contains("… (4000 bytes)"),
            "the cut appends the full length"
        );
        assert!(
            line.contains(&long[..160]),
            "the cut keeps the 160-byte prefix"
        );
        assert!(
            line.len() < long.len(),
            "the record is cut, not the caller's whole text"
        );
        // The cut bounds the length, not the content: a text under the bound
        // that carries a newline is not made single-line by it. The pin logs the
        // member whole and escapes nothing (2286-2289), so Ferroan's record
        // carries the newline as it arrived; this pins that, against a later
        // edit that would escape it and diverge from the pin.
        let multiline = "http://example.test/a\nb";
        let line = reset_land_request_log(None, Some(multiline), None);
        assert!(
            line.contains("musicURL=http://example.test/a\nb"),
            "a newline under the bound passes through, not escaped: {line:?}"
        );
        assert_eq!(
            line.matches('\n').count(),
            1,
            "the record carries the text's own newline and no other: {line:?}"
        );
    }

    /// Every `UUID.TryParse` spelling the oracle probes, against the port the
    /// reset body reads the `group` member through:
    /// `fixtures/remote-admin/reset-land.json`'s `uuid_probes`, recorded from
    /// the pinned OpenMetaverse itself. The spellings are the reset cases' own
    /// faces plus the constructor's looser ones, so the port cannot pass by
    /// meeting the cases alone.
    #[test]
    fn the_group_spellings_parse_as_the_pin_parses_them() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/remote-admin/reset-land.json"
        ))
        .expect("the reset-land fixture");
        let probes = fixtures["uuid_probes"].as_array().expect("the uuid probes");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(probes.len(), 18, "the fixture carries 18 uuid probes");
        for probe in probes {
            let text = probe["text"].as_str().expect("a probe text");
            let parsed = probe["parsed"].as_bool().expect("a parsed flag");
            let ported = crate::xmlrpc::try_parse_uuid(text);
            if !parsed {
                assert!(
                    ported.is_none(),
                    "the pin refuses {text:?} and the port must refuse it too"
                );
                continue;
            }
            let value = probe["value"].as_str().expect("a parsed value");
            assert_eq!(
                ported.map(|id| id.to_string()).as_deref(),
                Some(value),
                "the pin parses {text:?} to {value}"
            );
        }
    }

    /// Every `UInt32.TryParse` spelling the oracle probes, against the port
    /// the reset body reads the `flags` member through:
    /// `fixtures/remote-admin/reset-land.json`'s `u32_probes`, recorded under
    /// the fixture's fixed en-US culture. The NUL, Unicode-digit and NBSP
    /// faces are the ones the shared rule carries and the ones a plain Rust
    /// parse gets wrong, so they are probed by name here rather than left to
    /// the cases' own spellings.
    #[test]
    fn the_flags_spellings_parse_as_the_pin_parses_them() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/remote-admin/reset-land.json"
        ))
        .expect("the reset-land fixture");
        let probes = fixtures["u32_probes"].as_array().expect("the u32 probes");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(probes.len(), 31, "the fixture carries 31 u32 probes");
        for probe in probes {
            let text = probe["text"].as_str().expect("a probe text");
            let parsed = probe["parsed"].as_bool().expect("a parsed flag");
            let ported = ferroan_services::parse_u32(text);
            if !parsed {
                assert!(
                    ported.is_none(),
                    "the pin refuses {text:?} and the port must refuse it too"
                );
                continue;
            }
            let value = probe["value"].as_u64().expect("a parsed value");
            assert_eq!(
                ported.map(u64::from),
                Some(value),
                "the pin parses {text:?} to {value}"
            );
        }
    }

    /// The fmt lines a captured run writes, under a lock, as
    /// `tests/reset_land.rs` carries them: the registering thread's default
    /// decides what the shared callsites register, so the subscriber must be
    /// set before the request runs.
    #[derive(Clone)]
    struct CapturedLines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl std::io::Write for CapturedLines {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLines {
        type Writer = CapturedLines;

        fn make_writer(&'a self) -> CapturedLines {
            self.clone()
        }
    }

    /// The frame-gone refusal (Q696's self-review): the pin never emits this
    /// reply — its method runs beside the scene it writes — so the branch that
    /// answers the pin's throw shape (232-239) for a reset that cannot reach
    /// its parcels is Ferroan's own, and this pins it by capture rather than by
    /// reading: the recorded case's own request driven through the real
    /// dispatch with the door's send replaced by the refusal a stopped frame's
    /// door gives (`TerrainError::Stopped` — the door half is pinned by
    /// `ferroan-scene`'s `the_reset_door_refuses_a_stopped_frame`), answering
    /// the throw-shape reply bytes and the pin's request line followed by
    /// Ferroan's error line at the error level, and no completion line
    /// (docs/found/Q696.md records the decision).
    #[tokio::test]
    async fn a_frame_gone_reset_answers_the_pins_throw_shape() {
        let recorded: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/remote-admin/reset-land.json"
        ))
        .expect("the reset-land fixture");
        let cases = recorded["cases"].as_array().expect("the cases");
        // An empty or short section would satisfy every assert below while
        // comparing nothing, so the count is asserted first.
        assert_eq!(cases.len(), 49, "the fixture carries 49 reset cases");
        let case = &cases[0];
        let label = case["label"].as_str().expect("a label");
        let request = case["request"].as_str().expect("a request");
        // The pin's own request line for the recorded case, the prefix
        // stripped the way Q688's convention has it: the body logs it before
        // it opens the door, so the refusal run carries it too.
        let pin_request_line = case["logs"][0]
            .as_str()
            .expect("a log line")
            .strip_prefix("[RADMIN]: ")
            .unwrap_or_else(|| panic!("{label}: the recorded line carries the pin's prefix"))
            .to_owned();
        let lines = std::sync::Arc::new(std::sync::Mutex::new(Vec::<u8>::new()));
        let _guard = ferroan_testkit::log_capture::set_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_writer(CapturedLines(std::sync::Arc::clone(&lines)))
                .finish(),
        );
        let frame = std::sync::Arc::new(
            ferroan_scene::TerrainFrame::start_without_map().expect("the frame starts"),
        );
        let settings = crate::config::RemoteAdminSettings {
            enabled: true,
            port: 0,
            bind_ip_address: String::new(),
            access_password: "s3cret-pass".to_owned(),
            access_ip_addresses: Vec::new(),
            enabled_methods: "all".to_owned(),
            region_limit: None,
            create_region_enable_voice: None,
            create_region_public: None,
            region_file_template: None,
        };
        let mut admin = super::RemoteAdmin::new(&settings)
            .expect("the listener")
            .with_region(super::AdminRegion {
                id: uuid::Uuid::nil(),
                name: String::new(),
                frame: Some(frame),
                stop: std::sync::Arc::new(super::StopSlot::new()),
            });
        // The seam: the door's send answers what a stopped frame's door
        // answers. The frame's own thread is untouched; the admin's drop
        // stops it with the test.
        admin.door_refused = true;
        let reply = admin
            .handle(
                request.as_bytes(),
                "127.0.0.1".parse().expect("the recorded caller"),
                false,
            )
            .await;
        let super::Reply::Xml { body, cors: true } = reply else {
            panic!("{label}: a found method answers the XML reply with the CORS header 1260 adds")
        };
        // The reply bytes: the pin's throw shape (232-239) — `error` then
        // `success` false in sorted key order — carrying Ferroan's own message
        // for the frame that is gone, which the pin never writes. One literal
        // and not a `concat!`, which clippy's useless-concat refuses for a
        // single part; the test below is the proof the bytes are the reply's.
        let expected = "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value><struct><member><name>error</name><value><string>terrain frame stopped</string></value></member><member><name>success</name><value><boolean>0</boolean></value></member></struct></value></param></params></methodResponse>";
        assert_eq!(
            body,
            expected.as_bytes(),
            "{label}: the throw-shape reply bytes"
        );
        // The run's lines at the target: the pin's request line, then
        // Ferroan's error line — and not the completion line the pin writes
        // after its loop, which the refusal never reaches.
        let raw = {
            let buffer = lines.lock().unwrap_or_else(|poison| poison.into_inner());
            String::from_utf8_lossy(&buffer).into_owned()
        };
        let captured: Vec<&str> = raw
            .lines()
            .filter_map(|line| {
                line.split_once("ferroan::remote-admin: ")
                    .map(|(_, message)| message)
            })
            .collect();
        assert_eq!(
            captured,
            vec![
                pin_request_line.as_str(),
                "Method admin_reset_land failed.  Exception terrain frame stopped",
            ],
            "{label}: the pin's request line then Ferroan's error line, and no completion line"
        );
        let error_line = raw
            .lines()
            .find(|line| line.contains("Method admin_reset_land failed."))
            .unwrap_or_else(|| panic!("{label}: the error line is missing: {raw}"));
        assert!(
            error_line.contains("ERROR"),
            "{label}: the refusal logs at the error level: {error_line}"
        );
    }
}

/// The P5.75b bodies' own rules (Q691), checked without the oracle.
///
/// The recording is `fixtures/remote-admin/messages.json`, written by
/// `tools/remote-admin-oracle` from real pinned scenes and verified against
/// the pin by `cargo xtask remote-admin verify`; the tests that replay it sit
/// in `crates/ferroan-region/tests/remote_admin.rs`. What these carry is what
/// does not need a seated scene — the version text, the read orders that
/// decide whether `accepted` stands, `CheckRegionParams`' fold and the
/// bounded message — plus one frame-backed path, because the wiring from
/// `handle` to the door to the `Scene` is the part a unit test can kill that
/// the fixture tests cannot: a body that reads the wrong frame answers the
/// count of another region, and only a seated presence shows it.
#[cfg(test)]
mod p575b_rules {
    use super::*;
    use ferroan_scene::{AvatarLook, DeleteRights, Presence, ViewerLink};
    use std::sync::atomic::AtomicBool;

    const REGION_ID: &str = "00000691-0000-4000-8000-000000000001";
    const REGION_NAME: &str = "Ferroan Messages";

    pub(crate) fn listener() -> RemoteAdmin {
        RemoteAdmin::new(&RemoteAdminSettings {
            enabled: true,
            port: 0,
            bind_ip_address: String::new(),
            access_password: "s3cret-pass".to_owned(),
            access_ip_addresses: Vec::new(),
            enabled_methods: "all".to_owned(),
            region_limit: None,
            create_region_enable_voice: None,
            create_region_public: None,
            region_file_template: None,
        })
        .expect("a listener")
    }

    fn region(frame: Option<Arc<TerrainFrame>>) -> AdminRegion {
        AdminRegion {
            id: Uuid::parse_str(REGION_ID).expect("an id"),
            name: REGION_NAME.to_owned(),
            frame,
            stop: Arc::new(StopSlot::new()),
        }
    }

    /// One `admin_request` body: the password the checks admit, then the
    /// caller's own members, spelled the way `messages.json` records requests.
    pub(crate) fn admin_request(method: &str, extra: &str) -> Vec<u8> {
        format!(
            "<methodCall><methodName>{method}</methodName><params><param><value>\
             <struct><member><name>password</name><value><string>s3cret-pass\
             </string></value></member>{extra}</struct></value></param></params>\
             </methodCall>"
        )
        .into_bytes()
    }

    pub(crate) fn string_member(name: &str, text: &str) -> String {
        format!("<member><name>{name}</name><value><string>{text}</string></value></member>")
    }

    pub(crate) async fn call(admin: &RemoteAdmin, body: &[u8]) -> String {
        // Every request through this helper is dispatched, and a throw or a
        // refusal reaches the callsite the reset capture in `tests` reads, so the
        // test holds a dispatcher for the duration of the call.
        let _sink = sink_guard();
        let Reply::Xml { body, .. } = admin
            .handle(body, "127.0.0.1".parse().expect("a caller"), false)
            .await
        else {
            panic!("a reply body");
        };
        String::from_utf8(body).expect("utf-8")
    }

    /// `ServerBase.GetVersionText` (766–769)'s layout around Ferroan's own
    /// build text: `Version: Ferroan <crate version> (SIM-0.3/0.8)`, the two
    /// SIM constants being `VersionInfo.cs` 78–79's `0.3f` and `0.8f`. The
    /// reply carries no `accepted`: the pin never sets it in this body (2365–
    /// 2375), and the version member is the text itself, not a hash of it.
    #[tokio::test]
    async fn the_version_text_is_the_pin_s_layout_around_ferroan_s_own() {
        let middle = concat!("Ferroan ", env!("CARGO_PKG_VERSION"));
        let layout = format!("Version: {middle} (SIM-0.3/0.8)");
        assert_eq!(opensim_version_text(), layout);
        let reply = call(&listener(), &admin_request("admin_get_opensim_version", "")).await;
        assert!(
            reply.contains(&format!(
                "<name>version</name><value><string>{layout}</string>"
            )),
            "{reply}"
        );
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        assert!(!reply.contains("accepted"), "{reply}");
    }

    /// `CheckRegionParams` (2460–2473): no usable parameter throws with
    /// `accepted` false already set — the one pre-throw member the catch at
    /// 232–239 does not clear. A member that is neither text nor `<nil/>`
    /// throws the cast fault from the condition itself, before `accepted`
    /// exists, and a `<nil/>` member folds with the absent key and the empty
    /// string into the same throw.
    #[tokio::test]
    async fn the_count_fold_answers_accepted_false_only_for_the_absent_case() {
        let admin = listener().with_region(region(None));

        let none = call(&admin, &admin_request("admin_get_agent_count", "")).await;
        assert!(
            none.contains("<name>accepted</name><value><boolean>0</boolean>"),
            "{none}"
        );
        assert!(
            none.contains("<string>no region_name or region_id given</string>"),
            "{none}"
        );
        assert!(
            none.contains("<name>success</name><value><boolean>0</boolean>"),
            "{none}"
        );

        // An empty and a nil member both fold to the absent key.
        let empty = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &format!(
                    "{}{}",
                    string_member("region_id", ""),
                    "<member><name>region_name</name><value><nil/></value></member>"
                ),
            ),
        )
        .await;
        assert!(empty.contains("<name>accepted</name>"), "{empty}");
        assert!(
            empty.contains("<string>no region_name or region_id given</string>"),
            "{empty}"
        );

        // A member that is neither text nor nil throws from the condition at
        // 2463–2464, before the flag: no `accepted` in the reply.
        let integer = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                "<member><name>region_id</name><value><i4>5</i4></value></member>",
            ),
        )
        .await;
        assert!(
            integer.contains(
                "<string>Unable to cast object of type 'System.Int32' to type 'System.String'."
            ),
            "{integer}"
        );
        assert!(!integer.contains("accepted"), "{integer}");
    }

    /// `GetSceneFromRegionParams` (2475–2505) through the count body: the id
    /// first and only when present and not empty, then the name, each a
    /// dictionary miss that sets `error` and throws the same text. A malformed
    /// id throws before the lookup — `(UUID)(string)` at 2482 answers
    /// `Invalid UUID` on refused text, and `messages.json` records the face —
    /// and the name comparison is ordinal, so a case difference misses. None
    /// of these faces carries `accepted`: the pin sets it only on
    /// `CheckRegionParams`' failure.
    #[tokio::test]
    async fn the_region_lookup_answers_the_pins_three_miss_texts() {
        let admin = listener().with_region(region(None));

        let far = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &string_member("region_id", &Uuid::max().to_string()),
            ),
        )
        .await;
        assert!(
            far.contains(&format!(
                "<string>Region ID {} not found</string>",
                Uuid::max()
            )),
            "{far}"
        );
        assert!(!far.contains("accepted"), "{far}");

        let malformed = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &string_member("region_id", "not-a-uuid"),
            ),
        )
        .await;
        // `(UUID)(string)` at 2482 throws on text the parse refuses, and the
        // catch writes the throw's text: `messages.json` records exactly
        // this face for "the region id is not a uuid".
        assert!(
            malformed.contains("<string>Invalid UUID</string>"),
            "{malformed}"
        );
        assert!(!malformed.contains("accepted"), "{malformed}");

        // The region's own id, but the region's frame has not loaded: the
        // pin's manager holds loaded scenes only, so this reads as a miss
        // rather than as an answer about a scene that is not there.
        let unloaded = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &string_member("region_id", REGION_ID),
            ),
        )
        .await;
        assert!(
            unloaded.contains(&format!("<string>Region ID {REGION_ID} not found</string>")),
            "{unloaded}"
        );

        let named = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &string_member("region_name", REGION_NAME),
            ),
        )
        .await;
        assert!(
            named.contains(&format!("<string>Region {REGION_NAME} not found</string>")),
            "{named}"
        );
        let case = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &string_member("region_name", "ferroan messages"),
            ),
        )
        .await;
        assert!(
            case.contains("<string>Region ferroan messages not found</string>"),
            "{case}"
        );

        // An empty id falls through to the name rather than answering a miss.
        let empty_then_name = call(
            &admin,
            &admin_request(
                "admin_get_agent_count",
                &format!(
                    "{}{}",
                    string_member("region_id", ""),
                    string_member("region_name", REGION_NAME)
                ),
            ),
        )
        .await;
        assert!(
            empty_then_name.contains(&format!("<string>Region {REGION_NAME} not found</string>")),
            "{empty_then_name}"
        );
    }

    /// The read orders at 408–409, 441 and 466–467, as `messages.json`
    /// records them: a value that is neither text nor `<nil/>` throws the
    /// cast fault into the catch with no `accepted`, while an absent key
    /// reads the `Hashtable` indexer's null and goes on — the empty parse
    /// text answers `Invalid agent_id` with the flag set, and the two walks
    /// carry the empty text and still answer both flags. The named cases in
    /// the recording are "the agent_id key is missing", "the message member
    /// is an integer" and "the from key is missing".
    #[tokio::test]
    async fn an_absent_key_reads_the_null_and_a_wrong_type_throws() {
        let admin = listener();

        let no_agent = call(
            &admin,
            &admin_request("admin_alert_user", &string_member("message", "hello")),
        )
        .await;
        assert!(
            no_agent.contains("<string>Invalid agent_id</string>"),
            "{no_agent}"
        );
        assert!(
            no_agent.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{no_agent}"
        );
        assert!(
            no_agent.contains("<name>success</name><value><boolean>0</boolean>"),
            "{no_agent}"
        );

        let no_message = call(
            &admin,
            &admin_request("admin_alert_user", &string_member("agent_id", REGION_ID)),
        )
        .await;
        // No region on this listener, so the empty message still reaches the
        // lookup, and the lookup's miss text is the answer.
        assert!(
            no_message.contains("<string>User not found or not online</string>"),
            "{no_message}"
        );

        let cast = call(
            &admin,
            &admin_request(
                "admin_alert_user",
                &format!(
                    "{}<member><name>message</name><value><i4>7</i4></value></member>",
                    string_member("agent_id", REGION_ID)
                ),
            ),
        )
        .await;
        assert!(
            cast.contains(
                "<string>Unable to cast object of type 'System.Int32' to type 'System.String'."
            ),
            "{cast}"
        );
        assert!(!cast.contains("accepted"), "{cast}");

        let no_dialog_from = call(
            &admin,
            &admin_request("admin_dialog", &string_member("message", "hello")),
        )
        .await;
        assert!(
            no_dialog_from.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{no_dialog_from}"
        );
        assert!(
            no_dialog_from.contains("<name>success</name><value><boolean>1</boolean>"),
            "{no_dialog_from}"
        );
        assert!(
            !no_dialog_from.contains("<name>error</name>"),
            "{no_dialog_from}"
        );
    }

    /// The three walk bodies and the version body answer with no scene at
    /// all: the two walks reach nobody and still answer `accepted` and
    /// `success` true (the pin's `ForEachScene` over an empty manager), and a
    /// `<nil/>` message reads as the empty text, which the walks carry like
    /// any other.
    #[tokio::test]
    async fn the_walks_answer_without_a_scene() {
        let admin = listener();
        for (method, extra) in [
            ("admin_broadcast", string_member("message", "to nobody")),
            (
                "admin_dialog",
                format!(
                    "{}{}",
                    string_member("message", "to nobody"),
                    string_member("from", "00000691-0000-4000-8000-0000000000ff")
                ),
            ),
        ] {
            let reply = call(&admin, &admin_request(method, &extra)).await;
            assert!(
                reply.contains("<name>accepted</name><value><boolean>1</boolean>"),
                "{method}: {reply}"
            );
            assert!(
                reply.contains("<name>success</name><value><boolean>1</boolean>"),
                "{method}: {reply}"
            );
            assert!(!reply.contains("<name>error</name>"), "{method}: {reply}");
        }

        // The nil message: cast to the empty text, carried, no error.
        let nil = call(
            &admin,
            &admin_request(
                "admin_broadcast",
                "<member><name>message</name><value><nil/></value></member>",
            ),
        )
        .await;
        assert!(
            nil.contains("<name>success</name><value><boolean>1</boolean>"),
            "{nil}"
        );
    }

    #[test]
    fn the_bounded_message_is_the_builder_s_own_cut() {
        assert_eq!(bounded_message("short"), "short");
        assert_eq!(bounded_message(""), "");
        assert_eq!(bounded_message("ab\0cd"), "ab\0cd");
        assert_eq!(bounded_message(&"a".repeat(300)).len(), 254);
        // The straddling cut drops the whole character, as the builder's walk
        // does: 253 x's then é (bytes 253–254) cuts at 253, not 254.
        let straddle = format!("{}é{}", "x".repeat(253), "y".repeat(50));
        assert_eq!(bounded_message(&straddle), "x".repeat(253));
        // 254 x's then é: byte 254 is a boundary, so the é drops whole.
        let boundary = format!("{}é", "x".repeat(254));
        assert_eq!(bounded_message(&boundary), "x".repeat(254));

        // The composition claim, run through the client's real packet
        // builders and not a copy of their rule: for texts that reach the
        // walk, cutting first and building second answers the same wire
        // field as building the caller's whole text. `alert_message` is
        // `SendAlertMessage`'s field itself (LLClientView.cs 3186–3192, the
        // `StringToBytes256` call at 3189), and `agent_alert_message`
        // prepends its "/" before the same builder (3232–3244), so the
        // agent-alert reading's one extra byte is in the comparison too.
        let agent = Uuid::from_u128(691);
        for text in [
            String::new(),
            "one".to_owned(),
            "ab\0cd".to_owned(),
            "x".repeat(253),
            "x".repeat(254),
            "x".repeat(255),
            "x".repeat(300),
            format!("{}é{}", "x".repeat(253), "y".repeat(50)),
            format!("{}é", "x".repeat(254)),
            format!("{}é{}", "x".repeat(255), "y".repeat(50)),
            format!("tail\0{}", "x".repeat(300)),
            format!("{}é\0{}", "x".repeat(250), "y".repeat(30)),
        ] {
            assert_eq!(
                ferroan_client::alert_message(&bounded_message(&text))
                    .alert_data
                    .message,
                ferroan_client::alert_message(&text).alert_data.message,
                "the cut changes the wire field for {text:?}"
            );
        }
        for text in [
            "x".repeat(253),
            "x".repeat(254),
            "x".repeat(300),
            format!("{}é{}", "x".repeat(253), "y".repeat(50)),
        ] {
            assert_eq!(
                ferroan_client::agent_alert_message(agent, &bounded_message(&text))
                    .alert_data
                    .message,
                ferroan_client::agent_alert_message(agent, &text)
                    .alert_data
                    .message,
                "the cut changes the agent-alert wire field for {text:?}"
            );
        }
    }

    pub(crate) fn pose(position: [f32; 3]) -> Presence {
        Presence {
            position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            velocity: [0.0, 0.0, 0.0],
            control_flags: 0,
            draw_distance: 255.0,
        }
    }

    pub(crate) fn look(first_name: &str) -> Arc<AvatarLook> {
        Arc::new(AvatarLook {
            outfit: Default::default(),
            first_name: first_name.to_owned(),
            last_name: "Resident".to_owned(),
            title: String::new(),
            visual_params: vec![1, 2, 3],
            texture: vec![4, 5],
            height: 1.9,
            hover: 0.0,
        })
    }

    /// The wiring from `handle` to the door to the `Scene`: a listener
    /// attached to a started frame answers the count of that frame's roots and
    /// finds that frame's presences, and a viewer seated as a child is missed
    /// by the lookup and uncounted, exactly as the frame's own tests hold.
    /// The frame carries the identity the request names, so a body that read
    /// another region — or none — answers a miss here.
    #[tokio::test]
    async fn the_region_reads_the_frame_it_is_attached_to() {
        let frame = TerrainFrame::start_without_map().expect("a frame");
        let root = Uuid::from_u128(69101);
        let child = Uuid::from_u128(69102);
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(true)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look(&root.as_u128().to_string()),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(root, link)
            .expect("the attach posts")
            .wait()
            .await
            .expect("the attach answers");
        frame
            .arrive(root, pose([128.0, 128.0, 25.0]), [0.0; 3])
            .expect("the arrive posts")
            .wait()
            .await
            .expect("the arrive answers");
        frame
            .seat_view_child(child, pose([130.0, 130.0, 25.0]), root)
            .expect("the seat posts")
            .wait()
            .await
            .expect("the seat answers");

        let admin = listener().with_region(region(Some(Arc::new(frame))));

        // The count body, both parameter faces: the root counts, the child
        // does not, and the reply carries no `accepted` (2389–2397).
        for face in [
            string_member("region_id", REGION_ID),
            string_member("region_name", REGION_NAME),
        ] {
            let reply = call(&admin, &admin_request("admin_get_agent_count", &face)).await;
            assert!(
                reply.contains("<name>count</name><value><i4>1</i4>"),
                "{face}: {reply}"
            );
            assert!(
                reply.contains("<name>success</name><value><boolean>1</boolean>"),
                "{face}: {reply}"
            );
            assert!(!reply.contains("accepted"), "{face}: {reply}");
        }

        // The single-agent lookup finds the root and misses the child, the
        // child being one `TryGetRootScenePresence` refuses (469–481).
        let found = call(
            &admin,
            &admin_request(
                "admin_alert_user",
                &format!(
                    "{}{}",
                    string_member("agent_id", &root.to_string()),
                    string_member("message", "one")
                ),
            ),
        )
        .await;
        assert!(
            found.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{found}"
        );
        assert!(
            found.contains("<name>success</name><value><boolean>1</boolean>"),
            "{found}"
        );
        assert!(!found.contains("<name>error</name>"), "{found}");

        let missed = call(
            &admin,
            &admin_request(
                "admin_alert_user",
                &format!(
                    "{}{}",
                    string_member("agent_id", &child.to_string()),
                    string_member("message", "none")
                ),
            ),
        )
        .await;
        assert!(
            missed.contains("<string>User not found or not online</string>"),
            "{missed}"
        );
        assert!(
            missed.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{missed}"
        );

        // An invalid id answers the parse's face, not the lookup's: the flag
        // stands and `success` is false (413–419).
        let invalid = call(
            &admin,
            &admin_request(
                "admin_alert_user",
                &format!(
                    "{}{}",
                    string_member("agent_id", "not-a-uuid"),
                    string_member("message", "none")
                ),
            ),
        )
        .await;
        assert!(
            invalid.contains("<string>Invalid agent_id</string>"),
            "{invalid}"
        );
        assert!(
            invalid.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{invalid}"
        );
        assert!(
            invalid.contains("<name>success</name><value><boolean>0</boolean>"),
            "{invalid}"
        );
    }
}

/// The P5.76 bodies' own rules (Q693), the two of them driven through the real
/// listener and, where a presence is needed, through a started frame seated the
/// way [`super::p575b_rules`] seats one.
///
/// The recording is `fixtures/remote-admin/agents.json`, written by
/// `tools/remote-admin-oracle` from two real pinned scenes and verified against
/// the pin by `cargo xtask remote-admin verify`. Q693a replays it, in
/// `crates/ferroan-region/tests/remote_admin.rs` and not in this module: a
/// second presence and the teleport, recorded and replayed over a frame seated
/// from the file's own `presences` block. This row kept the replay out of the
/// module, and what the tests below carry is what does not need the fixture:
/// the spellings the pin's `ToString()` calls decide, the throw texts the two
/// bodies raise, the auth the listener answers before either body runs, and the
/// two bodies' own decisions read off a Ferroan frame. Each is cited to the line
/// of `RemoteAdminPlugin.cs` at Pin10 `7dbaf74dd6` it follows, and the ones that
/// carry a request text name the recorded case they agree with.
/// [docs/found/Q693.md](../../../docs/found/Q693.md) records what this row
/// leaves open, and [docs/found/Q693a.md](../../../docs/found/Q693a.md) what
/// the replay found in the recording.
#[cfg(test)]
mod p576_rules {
    use super::p575b_rules::{admin_request, call, listener, look, pose, string_member};
    use super::*;
    use ferroan_scene::{DeleteRights, ViewerLink};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    const REGION_ID: &str = "00000693-0000-4000-8000-000000000001";
    const REGION_NAME: &str = "Ferroan Agents";

    /// The sixteen member names `XmlRpcGetAgentsMethod` adds to one agent
    /// (2176–2198), in the ordinal order the recording carries.
    const AGENT_MEMBERS: &[&str] = &[
        "current_parcel_id",
        "id",
        "is_flying",
        "is_sat_on_ground",
        "is_sat_on_object",
        "lookat_x",
        "lookat_y",
        "lookat_z",
        "name",
        "pos_x",
        "pos_y",
        "pos_z",
        "type",
        "vel_x",
        "vel_y",
        "vel_z",
    ];

    fn region(frame: Option<Arc<TerrainFrame>>) -> AdminRegion {
        AdminRegion {
            id: Uuid::parse_str(REGION_ID).expect("an id"),
            name: REGION_NAME.to_owned(),
            frame,
            stop: Arc::new(StopSlot::new()),
        }
    }

    /// The `<member><name>` values in document order, depth first. A `contains`
    /// cannot see the ordinal rule, which is about order and not presence, and
    /// the pin's own order is a per-process hash order the fixture re-orders
    /// (2158–2206), so the sequence is the claim.
    fn member_order(reply: &str) -> Vec<String> {
        const OPEN: &str = "<member><name>";
        let mut names = Vec::new();
        let mut rest = reply;
        while let Some(at) = rest.find(OPEN) {
            rest = &rest[at + OPEN.len()..];
            let end = rest
                .find("</name>")
                .unwrap_or_else(|| panic!("a closing name: {reply}"));
            names.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        names
    }

    /// A frame holding one arrived root and one viewer child, the shape
    /// `agents.json`'s two-region recording seats and Q691's own test uses.
    async fn seated_frame() -> (Arc<TerrainFrame>, Uuid, Uuid) {
        let frame = TerrainFrame::start_without_map().expect("a frame");
        let root = Uuid::from_u128(69301);
        let child = Uuid::from_u128(69302);
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(true)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look(&root.as_u128().to_string()),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(root, link)
            .expect("the attach posts")
            .wait()
            .await
            .expect("the attach answers");
        frame
            .arrive(root, pose([128.0, 128.0, 25.0]), [0.0; 3])
            .expect("the arrive posts")
            .wait()
            .await
            .expect("the arrive answers");
        frame
            .seat_view_child(child, pose([130.0, 130.0, 25.0]), root)
            .expect("the seat posts")
            .wait()
            .await
            .expect("the seat answers");
        (Arc::new(frame), root, child)
    }

    /// `bool.ToString()` (2196–2198), which is capitalised where XML-RPC's own
    /// boolean is not, and where the reply's `<boolean>` member writes `0` and
    /// `1`.
    #[test]
    fn the_flag_text_is_the_pinned_one() {
        assert_eq!(dotnet_bool_text(true), "True");
        assert_eq!(dotnet_bool_text(false), "False");
    }

    /// `bool.TryParse` at 2153: the two words in any case with white space
    /// around, and a refusal that leaves the caller's default standing rather
    /// than failing the call. `agents.json`'s four cases that answer false carry
    /// these texts, and the padded one — "the region with a child and
    /// include_children is surrounded by white space" — carries the trim, which
    /// the styles alone do not predict.
    #[test]
    fn include_children_parses_only_the_two_words() {
        for (text, want) in [
            ("true", true),
            ("True", true),
            ("TRUE", true),
            (" true ", true),
            ("false", false),
            ("False", false),
            ("yes", false),
            ("", false),
            ("2", false),
            ("trues", false),
            ("true false", false),
        ] {
            assert_eq!(dotnet_bool_parse(text), want, "{text:?}");
        }
    }

    /// `float.ToString()` on the nine vector members (2182–2194). `1E+20` is the
    /// pin's spelling and not Rust's expanded decimal, and the GridUser wire
    /// form's U+221E is not this one: a `Single` writes `Infinity`. The
    /// recording's nine members are `0`, `128` and `25.960001` — 78, 26 and 13
    /// of the 117 float texts `agents.json` carries — far below either
    /// formatter's threshold, so the scripting crate's probe is the authority
    /// and this test holds the probe's own answers (docs/found/Q693.md).
    #[test]
    fn the_float_text_is_the_pinned_spelling() {
        assert_eq!(float_text(1.5), "1.5");
        assert_eq!(float_text(-2.25), "-2.25");
        assert_eq!(float_text(30.0), "30");
        assert_eq!(float_text(128.0), "128");
        assert_eq!(float_text(0.1), "0.1");
        assert_eq!(float_text(1e9), "1E+09");
        assert_eq!(float_text(1e20), "1E+20");
        assert_eq!(float_text(1e-5), "1E-05");
        assert_eq!(float_text(-0.0), "-0");
        assert_eq!(float_text(f32::INFINITY), "Infinity");
        assert_eq!(float_text(f32::NEG_INFINITY), "-Infinity");
        assert_eq!(float_text(f32::NAN), "NaN");
    }

    /// `ParseFloat` 2413–2429: the default when the key is absent, a throw that
    /// quotes the parameter and the caller's own text when it does not parse —
    /// `agents.json`'s "pos_x is not a float" — and the cast fault when the
    /// member is not text. A `<nil/>` member casts to null, `float.TryParse(null,
    /// …)` refuses, and the message carries an empty text: two spaces between
    /// the name and `is not`.
    #[test]
    fn parse_float_defaults_takes_and_a_refusal_throws() {
        let given = members(&[("pos_x", Value::String("10.5".to_owned()))]);
        assert_eq!(parse_float(&given, "pos_x", 1.0), Ok(10.5));
        assert_eq!(parse_float(&given, "pos_z", 3.0), Ok(3.0));

        let bad = members(&[("pos_x", Value::String("abc".to_owned()))]);
        assert_eq!(
            parse_float(&bad, "pos_x", 1.0),
            Err("pos_x abc is not a valid float".to_owned())
        );
        // A grouped value parses, because 2420's one-argument `TryParse` carries
        // `AllowThousands`: `agents.json`'s "lookat_y is a grouped double"
        // records the pin's own `1,024` reaching `EntityTransferModule.Teleport`
        // as 1024, in the culture its `culture` member names.
        let grouped = members(&[("lookat_y", Value::String("1,024".to_owned()))]);
        assert_eq!(parse_float(&grouped, "lookat_y", 1.0), Ok(1024.0));
        let nil = members(&[("pos_x", Value::Nil)]);
        assert_eq!(
            parse_float(&nil, "pos_x", 1.0),
            Err("pos_x  is not a valid float".to_owned())
        );
        let integer = members(&[("pos_x", Value::Integer(4))]);
        assert_eq!(
            parse_float(&integer, "pos_x", 1.0),
            Err("Unable to cast object of type 'System.Int32' to type 'System.String'.".to_owned())
        );
    }

    /// The four signed symbol texts the teleport's floats and the pin disagree
    /// on, pinned where the code is so a change on the parser's side turns this
    /// red rather than moving silently — the shape `D177`'s two tests use for the
    /// same divergence at the frames' scalar float slots. The divergence itself
    /// is recorded in
    /// `docs/decisions/D-Q693-the-teleport-floats-keep-the-en-us-symbol-words.md`
    /// rather than only here.
    ///
    /// Measured, not read. The pin's `ParseFloat` 2413–2429 calls the
    /// one-argument `float.TryParse`, which takes the culture's symbols, and
    /// `agents.json` names the culture `""`. On the .NET 10.0.15 runtime every
    /// oracle under `tools/` builds against, `""` resolves to the invariant
    /// culture, whose `PositiveInfinitySymbol` is the ASCII word and whose
    /// `NegativeInfinitySymbol` is `-Infinity`: `float.TryParse` answers
    /// `Infinity`, `infinity`, `INFInity`, `+Infinity` and `-Infinity` as
    /// infinities, and refuses U+221E and `-U+221E`. Under `de-DE`, whose two
    /// symbols are U+221E and `-U+221E`, it refuses every ASCII word and takes
    /// both symbols. `parse_float` routes through `parse_double_en_us`, which
    /// measures en-US off `fixtures/region-write/cases/coerce.txt` and so takes
    /// the symbols and refuses the words — the reverse of the recording's culture
    /// in both directions at once.
    #[test]
    fn the_two_symbol_faces_diverge_and_this_pins_what_ships() {
        // The pin teleports to an infinity for the ASCII words; Ferroan refuses.
        for text in ["Infinity", "-Infinity"] {
            let given = members(&[("pos_x", Value::String(text.to_owned()))]);
            assert!(
                parse_float(&given, "pos_x", 1.0).is_err(),
                "the pin reads {text:?} as an infinity and Ferroan refuses it"
            );
        }
        // The pin throws for the culture's U+221E symbols; Ferroan reads them.
        for (text, want) in [
            ("\u{221E}", f32::INFINITY),
            ("-\u{221E}", f32::NEG_INFINITY),
        ] {
            let given = members(&[("pos_x", Value::String(text.to_owned()))]);
            assert_eq!(
                parse_float(&given, "pos_x", 1.0),
                Ok(want),
                "the pin refuses {text:?} and Ferroan reads it as an infinity"
            );
        }
    }

    /// `object.ToString()` at 2222–2223, which renders a value in its own
    /// spelling and throws the null-reference text on a `<nil/>` member — the
    /// text `agents.json`'s two destination cases record and `auth.json` records
    /// for a `<nil/>` first parameter.
    ///
    /// Four of the deserializer's ten boxed arms, and the name says four. The six
    /// it leaves: `Double` and `DateTime`, the culture-shaped pair, each backed by
    /// its own recorded capture — `fixtures/login/reply-doubles.xml` for the
    /// doubles and `fixtures/login/request-types.json` for the date, whose `dt`
    /// member carries the pinned assembly's `ToString()` text byte for byte.
    /// `Value::display_text`'s own doc names only the doubles file, which carries
    /// no `DateTime`; `date_text`'s doc in `crates/ferroan-http/src/xmlrpc.rs` is
    /// the one that names both. `Base64`, `Array` and `Struct`, which
    /// print the fixed CLR texts `System.Byte[]`, `System.Collections.ArrayList`
    /// and `System.Collections.Hashtable`, so asserting them here would only
    /// repeat `clr_type`'s answer; and `Endpoint`, which is never a member
    /// because `HandleXmlRpcRequests` appends it beside the parameters (1220) and
    /// not inside them. Pinning the six owes a case per arm in `agents.json`, and
    /// this row's recording carries none.
    #[test]
    fn to_string_renders_the_four_boxed_arms_it_covers() {
        assert_eq!(
            dotnet_to_string(&Value::String("x".into())).expect("a text"),
            "x"
        );
        assert_eq!(dotnet_to_string(&Value::Integer(5)).expect("a text"), "5");
        assert_eq!(
            dotnet_to_string(&Value::Boolean(false)).expect("a text"),
            "False"
        );
        assert_eq!(
            dotnet_to_string(&Value::Nil).unwrap_err(),
            "Object reference not set to an instance of an object."
        );
    }

    /// The two checks stand in front of both bodies, as they stand in front of
    /// every name: a request with no `password` member and one from an address
    /// the list refuses each answer the pin's failure shape and no body's
    /// members. `agents.json`'s every case carries the password, so the recording
    /// shows the check passing and not the check refusing; this is the other
    /// half, and it is the half an outside caller meets.
    #[tokio::test]
    async fn a_call_without_the_checks_is_refused_before_either_body() {
        // The denied-address face below dispatches through `handle` directly and
        // not through `call`, so the test holds the dispatcher itself.
        let _sink = sink_guard();
        let admin = listener().with_region(region(None));
        for method in [ADMIN_GET_AGENTS, ADMIN_TELEPORT_AGENT] {
            // No password member at all: 2435's `Contains` guard.
            let bare = format!(
                "<methodCall><methodName>{method}</methodName><params><param><value>\
                 <struct><member><name>region_name</name><value><string>{REGION_NAME}\
                 </string></value></member></struct></value></param></params></methodCall>"
            );
            let reply = call(&admin, bare.as_bytes()).await;
            assert!(
                reply.contains("<string>missing string parameter password</string>"),
                "{method}: {reply}"
            );
            assert!(
                reply.contains("<name>success</name><value><boolean>0</boolean>"),
                "{method}: {reply}"
            );
            // Neither body's own member: the region row and the teleport's
            // success are absent, so no body ran.
            assert!(!reply.contains("<name>regions</name>"), "{method}: {reply}");

            // The address list, refused before the password is read (226–231).
            let denied = RemoteAdmin::new(&RemoteAdminSettings {
                enabled: true,
                port: 0,
                bind_ip_address: String::new(),
                access_password: "s3cret-pass".to_owned(),
                access_ip_addresses: vec!["10.0.0.1".parse().expect("an address")],
                enabled_methods: "all".to_owned(),
                region_limit: None,
                create_region_enable_voice: None,
                create_region_public: None,
                region_file_template: None,
            })
            .expect("a listener");
            let body = admin_request(method, &string_member("region_name", REGION_NAME));
            let Reply::Xml { body, .. } = denied
                .handle(&body, "127.0.0.1".parse().expect("a caller"), false)
                .await
            else {
                panic!("a reply body");
            };
            let reply = String::from_utf8(body).expect("utf-8");
            assert!(
                reply.contains("<string>not authorized</string>"),
                "{method}: {reply}"
            );
            assert!(
                reply.contains("<name>success</name><value><boolean>0</boolean>"),
                "{method}: {reply}"
            );
            assert!(!reply.contains("<name>regions</name>"), "{method}: {reply}");
        }
    }

    /// The agent list a started frame answers: one region row of agent rows, the
    /// members and the rows in ordinal order at every level, and the child in
    /// only when `include_children` parses true (2172–2173). The frame is
    /// Ferroan's own and the values are its own — this is the body's decision,
    /// not a replay of `agents.json`, whose replies come from the pin's scenes.
    #[tokio::test]
    async fn the_agent_list_orders_every_level_and_filters_the_child() {
        let (frame, root, child) = seated_frame().await;
        let admin = listener().with_region(region(Some(frame)));
        let named = string_member("region_name", REGION_NAME);

        // The root alone: 2172–2173 skips the child, and the document order is
        // the top level's two members, the region row's three in ordinal order,
        // and the one agent's sixteen.
        let reply = call(&admin, &admin_request(ADMIN_GET_AGENTS, &named)).await;
        let mut want = vec!["regions", "agents"];
        want.extend_from_slice(AGENT_MEMBERS);
        want.extend_from_slice(&["id", "name", "success"]);
        assert_eq!(member_order(&reply), want, "{reply}");
        assert!(
            reply.contains(&format!("<name>id</name><value><string>{}</string>", root)),
            "{reply}"
        );
        assert!(
            reply.contains(&format!(
                "<name>name</name><value><string>{} Resident</string>",
                root.as_u128()
            )),
            "{reply}"
        );
        assert!(
            reply.contains("<name>type</name><value><string>User</string>"),
            "{reply}"
        );
        // The parcel the frame holds none of: the pin's `UUID.Zero` field
        // initial (197), which `.ToString()` spells as the nil uuid (2179).
        assert!(
            reply.contains(&format!(
                "<name>current_parcel_id</name><value><string>{}</string>",
                Uuid::nil()
            )),
            "{reply}"
        );

        // The child joins when the flag parses true, and the rows come back
        // sorted by uuid — Ferroan's own order, `PresenceRow` recording why.
        for face in [
            string_member("include_children", "true"),
            string_member("include_children", " TRUE "),
        ] {
            let reply = call(
                &admin,
                &admin_request(ADMIN_GET_AGENTS, &format!("{named}{face}")),
            )
            .await;
            assert_eq!(
                member_order(&reply)
                    .iter()
                    .filter(|name| *name == "current_parcel_id")
                    .count(),
                2,
                "{face}: {reply}"
            );
            let root_at = reply
                .find(&root.to_string())
                .unwrap_or_else(|| panic!("the root: {reply}"));
            let child_at = reply
                .find(&child.to_string())
                .unwrap_or_else(|| panic!("the child: {reply}"));
            assert!(
                root_at < child_at,
                "{face}: the rows are not sorted by uuid"
            );
        }

        // A text that does not parse is the default, not a failure (2153):
        // `agents.json`'s "a text that does not parse" and "empty" each list one.
        for face in [
            string_member("include_children", "yes"),
            string_member("include_children", ""),
        ] {
            let reply = call(
                &admin,
                &admin_request(ADMIN_GET_AGENTS, &format!("{named}{face}")),
            )
            .await;
            assert_eq!(
                member_order(&reply)
                    .iter()
                    .filter(|name| *name == "current_parcel_id")
                    .count(),
                1,
                "{face}: {reply}"
            );
            assert!(
                reply.contains("<name>success</name><value><boolean>1</boolean>"),
                "{face}: {reply}"
            );
        }
    }

    /// A listener with no region — a test's, or a region whose scene has not
    /// loaded — answers the pin's not-found text for every name and id, because
    /// the pin's manager holds no scene to match. `agents.json`'s "no region
    /// parameter at all" is the same throw from the other side.
    #[tokio::test]
    async fn a_listener_without_a_region_lists_nothing() {
        // This one dispatches through `handle` directly too, and the region miss
        // is a throw at the same `Method {name} failed.` callsite the capture
        // reads.
        let _sink = sink_guard();
        let admin = listener();
        let request = b"<methodCall><methodName>admin_get_agents</methodName><params><param><value><struct><member><name>password</name><value><string>s3cret-pass</string></value></member><member><name>region_name</name><value><string>Ferroan Agents</string></value></member></struct></value></param></params></methodCall>";
        let Reply::Xml { body, .. } = admin
            .handle(request, "127.0.0.1".parse().expect("a caller"), false)
            .await
        else {
            panic!("a reply body");
        };
        let text = String::from_utf8(body).expect("utf-8");
        assert!(
            text.contains("<name>success</name><value><boolean>0</boolean>"),
            "{text}"
        );
        assert!(
            text.contains("<string>Region Ferroan Agents not found</string>"),
            "{text}"
        );
    }

    /// A teleport with no agent parameter throws 2245's text, and one whose id
    /// is malformed throws 2236's, before any scene is read — `agents.json`'s
    /// "no agent parameter at all", "only the first name is given" and "the
    /// agent id is not a uuid".
    #[tokio::test]
    async fn the_teleport_throws_before_it_reads_a_scene() {
        let admin = listener().with_region(region(None));
        let none = admin_request(ADMIN_TELEPORT_AGENT, "");
        let text = call(&admin, &none).await;
        assert!(
            text.contains(
                "<string>No agent_id or agent_first_name and agent_last_name parameters specified</string>"
            ),
            "{text}"
        );

        let bad = admin_request(
            ADMIN_TELEPORT_AGENT,
            &string_member("agent_id", "not-a-uuid"),
        );
        let text = call(&admin, &bad).await;
        assert!(
            text.contains(
                "<string>agent_id not-a-uuid does not have the correct id format</string>"
            ),
            "{text}"
        );
    }

    /// The teleport's destination leg and the sink it hands over, read off a
    /// Ferroan frame: the region's own name reaches the door with the position
    /// and the look the request gave and the pin's `ViaLocation` flag, a foreign
    /// name and an absent or empty one reach nothing, and the reply is the pin's
    /// in every face — `success` true where the pin teleports or returns
    /// silently, and the null-reference throw where `agents.json` records the
    /// pin's name resolution throwing.
    #[tokio::test]
    async fn the_teleport_answers_each_destination_as_the_pin_answers_it() {
        // A throw in this body is dispatched at the same callsite as the one the
        // reset capture in `tests` above requires, and `tracing-core` caches each
        // callsite's interest once per process, from the dispatchers live at its
        // first use. This test holds a subscriber of its own, so that cache is
        // never computed on a thread holding none. The guard is thread-local and
        // not a process-wide default: a global one was built and `cargo xtask
        // check` reddened on `status.rs`'s console test, which needs
        // `ferroan_log::install` to be the process's only global default.
        // `sink_guard` carries that measurement and docs/found/Q693.md records
        // it.
        let _capture = sink_guard();
        let (frame, root, child) = seated_frame().await;
        let seen: Arc<Mutex<Vec<(Uuid, ServerTeleport)>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        frame
            .set_server_teleport_sender(Arc::new(move |agent, spec| {
                recorder.lock().expect("the sink").push((agent, spec));
                true
            }))
            .expect("the install posts")
            .wait()
            .await
            .expect("the install answers");
        let admin = listener().with_region(region(Some(frame)));

        // 5403–5405: the region's own name is its own handle, so the landing is
        // inside the region. `pos_x` is given and `lookat_y` is the grouped
        // double `agents.json`'s "lookat_y is a grouped double" records.
        let reply = call(
            &admin,
            &admin_request(
                ADMIN_TELEPORT_AGENT,
                &format!(
                    "{}{}{}{}",
                    string_member("agent_id", &root.to_string()),
                    string_member("region_name", REGION_NAME),
                    string_member("pos_x", "100"),
                    string_member("lookat_y", "1,024"),
                ),
            ),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        // The rows are copied out under the lock and the guard dropped before
        // the next call, which is an await: a guard held across one is
        // `clippy::await_holding_lock`, and the sink is the frame thread's.
        let mut handed = seen.lock().expect("the sink").clone();
        assert_eq!(handed.len(), 1, "{handed:?}");
        // `remove` and not an index: `ServerTeleport` is `Clone` and not `Copy`
        // since Q511 added `RegionName`, whose destination name is heap text, so
        // moving the row out of the vector is the only way to take it by value.
        let (agent, spec) = handed.remove(0);
        assert_eq!(agent, root);
        match spec {
            ServerTeleport::WithinRegion {
                position,
                look_at,
                flags,
            } => {
                assert_eq!(flags, TELEPORT_FLAG_VIA_LOCATION);
                assert_eq!(position[0], 100.0);
                assert_eq!(look_at[1], 1024.0);
            }
            other => panic!("the destination is not within the region: {other:?}"),
        }

        // 5406–5416: a foreign name goes to the grid service, which answers no
        // region this process does not host, so nothing is queued and no packet
        // goes out. `agents.json`'s "the region name is another region's" records
        // the pin resolving it and teleporting; the divergence is the row's and
        // docs/found/Q693.md records it.
        let reply = call(
            &admin,
            &admin_request(
                ADMIN_TELEPORT_AGENT,
                &format!(
                    "{}{}",
                    string_member("agent_id", &root.to_string()),
                    string_member("region_name", "Ferroan Neighbour"),
                ),
            ),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        assert_eq!(
            seen.lock().expect("the sink").len(),
            1,
            "a foreign name queued"
        );

        // The absent and the empty name: the pin's name resolution throws and
        // the catch at 232–239 writes the null-reference text with `success`
        // false, which `agents.json`'s "no region name at all" and "the region
        // name is empty" record.
        for extra in [String::new(), string_member("region_name", "")] {
            let reply = call(
                &admin,
                &admin_request(
                    ADMIN_TELEPORT_AGENT,
                    &format!("{}{}", string_member("agent_id", &root.to_string()), extra),
                ),
            )
            .await;
            assert!(
                reply.contains(&format!("<string>{NULL_REFERENCE}</string>")),
                "{extra:?}: {reply}"
            );
            assert!(
                reply.contains("<name>success</name><value><boolean>0</boolean>"),
                "{extra:?}: {reply}"
            );
        }
        assert_eq!(seen.lock().expect("the sink").len(), 1, "a throw queued");

        // 2238–2241: the id lookup reaches root presences only, so a child is
        // the miss the pin answers — `agents.json`'s "the child presence is not
        // a root the teleport can take", through the name pair.
        let reply = call(
            &admin,
            &admin_request(
                ADMIN_TELEPORT_AGENT,
                &format!(
                    "{}{}{}",
                    string_member("agent_id", &child.to_string()),
                    string_member("region_name", REGION_NAME),
                    string_member("pos_x", "100"),
                ),
            ),
        )
        .await;
        assert!(
            reply.contains(&format!(
                "<string>No agent with agent_id {child} found in this simulator</string>"
            )),
            "{reply}"
        );
        assert_eq!(
            seen.lock().expect("the sink").len(),
            1,
            "a child was queued"
        );
    }

    /// A frame holding one arrived root whose look carries `first`, the shape
    /// [`seated_frame`] builds and the name-pair test below needs with a name
    /// the pin's culture and this row's fold do not read alike.
    async fn root_named(first: &str) -> (Arc<TerrainFrame>, Uuid) {
        let frame = TerrainFrame::start_without_map().expect("a frame");
        let agent = Uuid::from_u128(69303);
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(true)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look(first),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(agent, link)
            .expect("the attach posts")
            .wait()
            .await
            .expect("the attach answers");
        frame
            .arrive(agent, pose([128.0, 128.0, 25.0]), [0.0; 3])
            .expect("the arrive posts")
            .wait()
            .await
            .expect("the arrive answers");
        (Arc::new(frame), agent)
    }

    /// The name pair's two rules, pinned where the code is: the pin compares the
    /// two parts with `StringComparison.CurrentCultureIgnoreCase`
    /// (`SceneGraph.cs` 1032–1033 at Pin10) and this row folds ASCII
    /// (`remote_admin.rs` 3095, re-pointed by Q698 from the 1407 `docs/found/Q694b.md`
    /// records as already wrong, and by the merge from 3050). The divergence and measurement
    /// are [D-Q693-the-agent-name-pair-folds-ascii-where-the-pin-reads-the-culture](../../../docs/decisions/D-Q693-the-agent-name-pair-folds-ascii-where-the-pin-reads-the-culture.md);
    /// this test holds this side of the two faces that measurement names, in the
    /// shape `the_two_symbol_faces_diverge_and_this_pins_what_ships` uses for the
    /// symbol words, so a change on either rule's side turns it red.
    ///
    /// Both faces run through the body and not through the fold alone: a request
    /// is dispatched, the lookups are the ones the port reads and the teleport
    /// sink is the one the destination leg writes through.
    #[tokio::test]
    async fn the_name_pair_folds_ascii_where_the_pin_reads_the_culture() {
        let _capture = sink_guard();

        // Face one, measured under `""` — the invariant culture
        // `agents.json` names — where the pin answers a presence holding
        // U+FB01 equal to the ASCII spelling `file` and the fold answers them
        // unequal. So the pin finds the presence and teleports, and Ferroan
        // answers the miss text 2226–2229 writes. The request stays ASCII: only
        // the seated name carries the ligature, so nothing here depends on how
        // the deserializer reads a non-ASCII `<string>`.
        let (frame, _agent) = root_named("\u{fb01}le").await;
        let seen: Arc<Mutex<Vec<Uuid>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        frame
            .set_server_teleport_sender(Arc::new(move |agent, _spec| {
                recorder.lock().expect("the sink").push(agent);
                true
            }))
            .expect("the install posts")
            .wait()
            .await
            .expect("the install answers");
        let admin = listener().with_region(region(Some(frame)));
        let reply = call(
            &admin,
            &admin_request(
                ADMIN_TELEPORT_AGENT,
                &format!(
                    "{}{}{}",
                    string_member("agent_first_name", "file"),
                    string_member("agent_last_name", "Resident"),
                    string_member("region_name", REGION_NAME),
                ),
            ),
        )
        .await;
        assert!(
            reply.contains(
                "<string>No agent found with agent_first_name file and agent_last_name Resident</string>"
            ),
            "{reply}"
        );
        assert_eq!(
            seen.lock().expect("the sink").len(),
            0,
            "the ligature face queued"
        );

        // Face two, measured under tr-TR, where the pin refuses `ADMIN` for a
        // presence named `admin` because Turkish does not pair U+0049 with
        // U+0069, and the fold answers them equal. This side of the face is the
        // one that ships: Ferroan finds the presence, hands the door and
        // answers `success` true, where a Turkish-culture pin throws.
        let (frame, agent) = root_named("Admin").await;
        let seen: Arc<Mutex<Vec<Uuid>>> = Arc::new(Mutex::new(Vec::new()));
        let recorder = Arc::clone(&seen);
        frame
            .set_server_teleport_sender(Arc::new(move |agent, _spec| {
                recorder.lock().expect("the sink").push(agent);
                true
            }))
            .expect("the install posts")
            .wait()
            .await
            .expect("the install answers");
        let admin = listener().with_region(region(Some(frame)));
        let reply = call(
            &admin,
            &admin_request(
                ADMIN_TELEPORT_AGENT,
                &format!(
                    "{}{}{}{}",
                    string_member("agent_first_name", "ADMIN"),
                    string_member("agent_last_name", "rEsIdEnT"),
                    string_member("region_name", REGION_NAME),
                    string_member("pos_x", "100"),
                ),
            ),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        let handed = seen.lock().expect("the sink").clone();
        assert_eq!(handed.len(), 1, "{handed:?}");
        assert_eq!(handed[0], agent);
    }

    fn members(pairs: &[(&str, Value)]) -> Vec<(String, Value)> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect()
    }
}

#[cfg(test)]
mod p576a1_rules {
    use super::p575b_rules::{admin_request, call, listener, string_member};
    use super::*;

    /// The two name members `XmlRpcUserExistsMethod` reads, spelled the way
    /// `user-exists.json` records its requests.
    fn both_names(first: &str, last: &str) -> String {
        format!(
            "{}{}",
            string_member("user_firstname", first),
            string_member("user_lastname", last)
        )
    }

    /// `XmlRpcUserExistsMethod` reads the scope at 1280 through
    /// `SceneManager.CurrentOrFirstScene` (`SceneManager.cs` 121–135), which
    /// answers null for a manager holding no scene, and the pin throws its
    /// null-reference text there. The catch at 232–239 turns that into `success`
    /// false carrying the message, and the two names 1277–1278 already wrote
    /// ride the throw; no check set `accepted`, because the body's own two
    /// checks passed before 1280.
    ///
    /// A listener built without services is that scene: `RemoteAdmin::new`
    /// leaves `services` at None and the arm answers the same text from the same
    /// place. The message is `auth.json`'s own recording of the pin's
    /// null-reference throw for a `<nil/>` first parameter and not a string
    /// written beside it. This is the one face `user-exists.json` cannot reach,
    /// every case seating a scene, and
    /// [docs/found/Q694a.md](../../../docs/found/Q694a.md) records it as read
    /// off the C# and off Ferroan's arm rather than measured.
    #[tokio::test]
    async fn a_listener_with_no_services_answers_the_pins_null_reference() {
        let admin = listener();
        let reply = call(
            &admin,
            &admin_request(ADMIN_EXISTS_USER, &both_names("Alpha", "Avatar")),
        )
        .await;
        assert!(
            reply.contains("<string>Alpha</string>"),
            "the names 1277–1278 wrote ride the throw: {reply}"
        );
        assert!(
            reply.contains(&format!("<string>{NULL_REFERENCE}</string>")),
            "the catch at 237–238 writes the pin's null-reference text: {reply}"
        );
        assert!(
            reply.contains("<boolean>0</boolean>"),
            "the catch writes `success` false: {reply}"
        );
        assert!(
            !reply.contains("accepted"),
            "the body's own checks passed, so no check set `accepted`: {reply}"
        );
        assert!(
            !reply.contains("lastlogin"),
            "the throw leaves 1287 and 1293 unreached: {reply}"
        );
    }

    /// `CheckStringParameters` casts the member at 2440 before
    /// `IsNullOrEmpty` reads it, so a name the cast refuses answers the pin's
    /// cast fault with no `accepted` beside it — the rule `messages.json`
    /// records for the count body's `region_id` and this crate's own tests
    /// require at the same door. The four cases `user-exists.json` records for
    /// the body's own two name checks carry the missing and the empty faces and
    /// none of the three below, so the cast face is required here against 2440
    /// and not against a fixture.
    #[tokio::test]
    async fn a_name_member_the_cast_refuses_answers_the_cast_fault() {
        for (text, boxed) in [
            ("<i4>7</i4>", "System.Int32"),
            ("<boolean>1</boolean>", "System.Boolean"),
            ("<double>1.5</double>", "System.Double"),
        ] {
            let admin = listener();
            let reply = call(
                &admin,
                &admin_request(
                    ADMIN_EXISTS_USER,
                    &format!(
                        "<member><name>user_firstname</name><value>{text}</value></member>{}",
                        string_member("user_lastname", "Avatar")
                    ),
                ),
            )
            .await;
            assert!(
                reply.contains(&format!(
                    "<string>Unable to cast object of type '{boxed}' to type 'System.String'."
                )),
                "{text} answers the cast fault: {reply}"
            );
            assert!(!reply.contains("accepted"), "{text} sets no flag: {reply}");
        }
    }
}

/// Q692 (P5.75c): the two bodies the row closes on, read against the process
/// they reach.
///
/// Every round here holds [`crate::region_restart::test_gate`] through
/// [`support::hold`], because both bodies schedule into a slot that is
/// process-global and the worker that fires it is one task for the process: a
/// round that left a worker standing, or an action standing in the slot, would
/// answer the next round's schedule. [`support::forget`] empties the slot and
/// [`support::stopped`] takes the worker away, and a round that needs neither
/// says so by not calling them.
///
/// The notice walks themselves are Q691's — `TerrainFrame::admin_dialog` and
/// `TerrainFrame::admin_broadcast` — and [`super::p575b_rules`] already seats a
/// viewer to read one, so what is tested here is the selection at 586–611 and
/// not the walk, plus everything the two bodies decide before they reach it.
#[cfg(test)]
mod p575c_rules {
    use super::p575b_rules::{call, listener, look, pose, string_member};
    use super::*;
    use crate::region_lifecycle::support::{fired, forget, hold, reported, stopped, worker};
    use crate::region_lifecycle::{Lifecycle, MAX_DELAY, Refusal, pending, requested};
    use crate::region_restart::{
        arm as restart_arm, disarm as restart_disarm, requested as restart_requested,
    };
    use ferroan_scene::{AvatarPacket, DeleteRights, ViewerLink};
    use std::sync::atomic::AtomicBool;

    const REGION_ID: &str = "00000692-0000-4000-8000-000000000001";
    const REGION_NAME: &str = "Ferroan Lifecycle";
    const PASSWORD: &str = "s3cret-pass";

    fn region(frame: Option<Arc<TerrainFrame>>) -> AdminRegion {
        AdminRegion {
            id: Uuid::parse_str(REGION_ID).expect("an id"),
            name: REGION_NAME.to_owned(),
            frame,
            stop: Arc::new(StopSlot::new()),
        }
    }

    /// One request body: the password, then the caller's own members, spelled the
    /// way `messages.json` records a request.
    fn request(method: &str, password: &str, extra: &str) -> Vec<u8> {
        format!(
            "<methodCall><methodName>{method}</methodName><params><param><value>\
             <struct><member><name>password</name><value><string>{password}\
             </string></value></member>{extra}</struct></value></param></params>\
             </methodCall>"
        )
        .into_bytes()
    }

    /// A listener that admits one address and not the caller's.
    fn denied_listener() -> RemoteAdmin {
        RemoteAdmin::new(&RemoteAdminSettings {
            enabled: true,
            port: 0,
            bind_ip_address: String::new(),
            access_password: PASSWORD.to_owned(),
            access_ip_addresses: vec!["10.0.0.1".to_owned()],
            enabled_methods: "all".to_owned(),
            region_limit: None,
            create_region_enable_voice: None,
            create_region_public: None,
            region_file_template: None,
        })
        .expect("a listener")
    }

    fn name_member() -> String {
        string_member("region_name", REGION_NAME)
    }

    /// A delayed shutdown the pin's 571–573 chain admits: `shutdown` reading the
    /// text `delayed` **and** `milliseconds` present.
    fn delayed_shutdown(milliseconds: &str) -> String {
        format!(
            "{}{}",
            string_member("shutdown", "delayed"),
            string_member("milliseconds", milliseconds)
        )
    }

    /// A frame with no viewer seated, which is what a region whose scene has
    /// loaded and hosts nobody carries. [`RemoteAdmin::region_for`] answers the
    /// not-found text for a region with no frame at all, so every round that
    /// resolves a region by parameter seats one.
    fn frame() -> Arc<TerrainFrame> {
        Arc::new(TerrainFrame::start_without_map().expect("a frame"))
    }

    /// A frame with one root and one child seated, the shape
    /// [`super::p575b_rules::the_region_reads_the_frame_it_is_attached_to`] seats
    /// and the count at 344–362 reads: the root counts, the child does not.
    async fn seated() -> Arc<TerrainFrame> {
        let frame = TerrainFrame::start_without_map().expect("a frame");
        let root = Uuid::from_u128(69201);
        let child = Uuid::from_u128(69202);
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(true)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look(&root.as_u128().to_string()),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(root, link)
            .expect("the attach posts")
            .wait()
            .await
            .expect("the attach answers");
        frame
            .arrive(root, pose([128.0, 128.0, 25.0]), [0.0; 3])
            .expect("the arrive posts")
            .wait()
            .await
            .expect("the arrive answers");
        frame
            .seat_view_child(child, pose([130.0, 130.0, 25.0]), root)
            .expect("the seat posts")
            .wait()
            .await
            .expect("the seat answers");
        Arc::new(frame)
    }

    fn members(pairs: &[(&str, &str)]) -> Vec<(String, Value)> {
        pairs
            .iter()
            .map(|(name, text)| ((*name).to_owned(), Value::String((*text).to_owned())))
            .collect()
    }

    /// 226–231: the address list first and the password second, both refused
    /// before `body` runs, so neither body reaches the schedule at 1292 or 1469.
    ///
    /// The control comes first and not last. A `None` read with no worker
    /// standing, or with a listener that could not schedule at all, answers the
    /// same and proves nothing; the control is what makes the refusal's `None`
    /// the refusal's.
    #[tokio::test]
    async fn a_wrong_password_or_a_denied_address_stops_nothing() {
        let _hold = hold().await;
        let worker = worker().await;
        let admin = listener().with_region(region(Some(frame())));

        let reply = call(&admin, &request(ADMIN_RESTART, PASSWORD, &name_member())).await;
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "the control scheduled nothing: {reply}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "the control left no action standing: {reply}"
        );
        forget();

        let restart_extra = name_member();
        for (method, extra) in [
            (ADMIN_SHUTDOWN, ""),
            (ADMIN_RESTART, restart_extra.as_str()),
        ] {
            let wrong = call(&admin, &request(method, "not-the-password", extra)).await;
            assert!(
                wrong.contains("<string>wrong password</string>"),
                "{method}: {wrong}"
            );
            assert!(
                wrong.contains("<name>accepted</name><value><boolean>0</boolean>"),
                "{method}: {wrong}"
            );
            assert!(
                wrong.contains("<name>success</name><value><boolean>0</boolean>"),
                "{method}: {wrong}"
            );
            assert_eq!(
                pending(),
                None,
                "{method} answered a wrong password and still scheduled: {wrong}"
            );

            let denied = call(&denied_listener(), &request(method, PASSWORD, extra)).await;
            assert!(
                denied.contains("<string>not authorized</string>"),
                "{method}: {denied}"
            );
            assert!(
                denied.contains("<name>accepted</name><value><boolean>0</boolean>"),
                "{method}: {denied}"
            );
            assert_eq!(
                pending(),
                None,
                "{method} answered a denied address and still scheduled: {denied}"
            );
        }

        stopped(worker).await;
    }

    /// The row's "a second request during the first": the slot holds one action
    /// and 191–200 refuses the second under `region.lifecycle-pending`, over the
    /// members each body had already set — 565's `accepted` for the shutdown,
    /// 290–292's three for the restart.
    ///
    /// The restart's refusal answers `rebooting` **false** and not 292's true,
    /// because the refusal is a throw and 393 sets the flag false before it
    /// rethrows; what survives of 290–292 is `accepted` true, which nothing
    /// writes over. Each name stands once, because `responseData` is a
    /// `Hashtable` at 219 and 237–238 write their two keys over whatever the
    /// body left: a reply assembled by appending would carry a second `success`
    /// beside the one [`restart_rows`] brings with it.
    #[tokio::test]
    async fn a_second_request_during_the_first_is_refused() {
        let _hold = hold().await;
        let worker = worker().await;
        let admin = listener().with_region(region(Some(frame())));
        let busy = Refusal::Busy.to_string();
        let before = reported(ferroan_diag::REGION_LIFECYCLE_PENDING);

        let first = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("600000")),
        )
        .await;
        assert!(
            first.contains("<name>success</name><value><boolean>1</boolean>"),
            "{first}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::ShutDown),
            "{first}"
        );

        let second = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("1000")),
        )
        .await;
        assert!(
            second.contains("<name>success</name><value><boolean>0</boolean>"),
            "{second}"
        );
        assert!(
            second.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "565 set the flag before the refusal and the catch keeps it: {second}"
        );
        assert!(
            second.contains(&format!("<string>{busy}</string>")),
            "{second}"
        );
        assert_eq!(
            reported(ferroan_diag::REGION_LIFECYCLE_PENDING),
            before + 1,
            "the refusal left no readout behind"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::ShutDown),
            "the refusal moved or dropped the action that stood: {second}"
        );

        // A restart is refused the same way, and 393's `rebooting` false is what
        // 292's true becomes on the way out.
        let third = call(&admin, &request(ADMIN_RESTART, PASSWORD, &name_member())).await;
        assert!(
            third.contains("<name>success</name><value><boolean>0</boolean>"),
            "{third}"
        );
        assert!(
            third.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{third}"
        );
        assert!(
            third.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "393 sets the flag false before it rethrows, and the throw is the \
             refusal: {third}"
        );
        assert!(
            third.contains(&format!("<string>{busy}</string>")),
            "{third}"
        );
        for name in ["success", "accepted", "rebooting", "error"] {
            let stood = third.matches(&format!("<name>{name}</name>")).count();
            assert_eq!(stood, 1, "{name} stood {stood} times in the reply: {third}");
        }
        assert_eq!(
            reported(ferroan_diag::REGION_LIFECYCLE_PENDING),
            before + 2,
            "{third}"
        );

        stopped(worker).await;
    }

    /// The catch at 390–396 sits around the two region reads as well as around
    /// the wait, and 393 sets `rebooting` false before it rethrows whatever it
    /// caught — so a restart that throws before 290–292 write the three flags
    /// still answers the flag: 283's absent-parameter failure keeps the
    /// `accepted` false it set at 2470 and gains it, 285's miss sets no member
    /// of its own but the reply's `error` text and gains it, and a cast fault
    /// inside 2463–2464's condition throws before `accepted` exists and gains it
    /// the same. The member is the restart body's and not [`check_region_params`]'s:
    /// the fold is shared with `admin_get_agent_count`, whose pin-side catch is
    /// not this method's and answers no `rebooting`
    /// ([`the_count_fold_answers_accepted_false_only_for_the_absent_case`]).
    #[tokio::test]
    async fn a_restart_throw_before_the_flags_carries_rebooting_false() {
        let admin = listener().with_region(region(Some(frame())));

        // No region parameter: 2470's `accepted` false stands and the catch adds
        // `rebooting` false beside the outer catch's two.
        let none = call(&admin, &request(ADMIN_RESTART, PASSWORD, "")).await;
        assert!(
            none.contains("<name>accepted</name><value><boolean>0</boolean>"),
            "{none}"
        );
        assert!(
            none.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "393 sets the flag before it rethrows, however early the throw is: {none}"
        );
        assert!(
            none.contains("<name>success</name><value><boolean>0</boolean>"),
            "{none}"
        );
        assert!(
            none.contains("<string>no region_name or region_id given</string>"),
            "{none}"
        );
        for name in ["success", "accepted", "rebooting", "error"] {
            let stood = none.matches(&format!("<name>{name}</name>")).count();
            assert_eq!(stood, 1, "{name} stood {stood} times in the reply: {none}");
        }

        // A region the manager does not hold: the miss text with the flag and
        // no `accepted` — 2485 and 2495 set no flag of their own.
        let missed = call(
            &admin,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                &string_member("region_name", "Nowhere"),
            ),
        )
        .await;
        assert!(
            missed.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{missed}"
        );
        assert!(
            missed.contains("<name>success</name><value><boolean>0</boolean>"),
            "{missed}"
        );
        assert!(
            missed.contains("<string>Region Nowhere not found</string>"),
            "{missed}"
        );
        assert!(!missed.contains("accepted"), "{missed}");

        // A member that is neither text nor nil throws inside 2463–2464's
        // condition, before `accepted` exists, and the same catch still adds the
        // flag.
        let cast = call(
            &admin,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                "<member><name>region_id</name><value><i4>5</i4></value></member>",
            ),
        )
        .await;
        assert!(
            cast.contains(
                "<string>Unable to cast object of type 'System.Int32' to type 'System.String'."
            ),
            "{cast}"
        );
        assert!(
            cast.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{cast}"
        );
        assert!(
            cast.contains("<name>success</name><value><boolean>0</boolean>"),
            "{cast}"
        );
        assert!(!cast.contains("accepted"), "{cast}");
    }

    /// 331–337: the cancel answers the pin's three members and returns, so 398's
    /// log does not run. The kind is named because the pin's two waits are two
    /// objects — the countdown `RestartModule` stops at 287, and the shutdown's
    /// timer is built inside its own method at 614 and nothing else can reach
    /// it — so a restart cancel leaves a pending shutdown standing and the
    /// process still ends.
    #[tokio::test]
    async fn a_restart_cancel_clears_a_standing_restart_and_not_a_shutdown() {
        let _hold = hold().await;
        let worker = worker().await;
        let admin = listener().with_region(region(Some(frame())));
        let cancel = format!("{}{}", name_member(), string_member("alerts", "-1"));

        let standing = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("600000")),
        )
        .await;
        assert!(
            standing.contains("<name>success</name><value><boolean>1</boolean>"),
            "{standing}"
        );

        let answer = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            answer.contains("<name>success</name><value><boolean>1</boolean>"),
            "{answer}"
        );
        assert!(
            answer.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{answer}"
        );
        assert!(
            answer.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{answer}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::ShutDown),
            "a restart cancel dropped a pending shutdown, so the process would \
             live on an end the operator asked for: {answer}"
        );
        forget();

        let scheduled = call(
            &admin,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                &format!("{}{}", name_member(), string_member("alerts", "60")),
            ),
        )
        .await;
        assert!(
            scheduled.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{scheduled}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "{scheduled}"
        );

        let answer = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            answer.contains("<name>success</name><value><boolean>1</boolean>"),
            "{answer}"
        );
        assert!(
            answer.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{answer}"
        );
        assert_eq!(
            pending(),
            None,
            "the cancel left the restart standing: {answer}"
        );

        // And one with nothing standing answers the same three members, which is
        // `AbortRestart` on a scene with no countdown (287's guard).
        let idle = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            idle.contains("<name>success</name><value><boolean>1</boolean>"),
            "{idle}"
        );
        assert!(
            idle.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{idle}"
        );

        stopped(worker).await;
    }

    /// Packets off a seated viewer's feed that match `wanted`, polled to `window`.
    /// The frame delivers on its own thread, so a walk's answer is not the
    /// delivery, and `take_avatar_packets` removes what it hands over — every
    /// poll's packets are kept and the predicate reads their union, as
    /// [`alert_texts`] does. It answers on the first match and at the deadline
    /// with whatever it has, so a round that expects a packet reddens on its
    /// absence and a round that expects a silence reads an empty list.
    async fn waited_for(
        feed: &ferroan_scene::terse::ViewerFeed,
        window: Duration,
        wanted: fn(&AvatarPacket) -> bool,
    ) -> Vec<AvatarPacket> {
        let deadline = tokio::time::Instant::now() + window;
        let mut found: Vec<AvatarPacket> = Vec::new();
        loop {
            found.extend(
                feed.take_avatar_packets(usize::MAX)
                    .into_iter()
                    .filter(wanted),
            );
            if !found.is_empty() || tokio::time::Instant::now() >= deadline {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// 331–333's cancel over a countdown the *viewer* armed, which is the case
    /// this row's review found silent. The pin has one `m_CountdownTimer` (46)
    /// and `AbortRestart` notifies inside its 287 guard with the text 333 hands
    /// it, through `SendNotificationToUsersInRegion` (`DialogModule.cs`
    /// 189–195), so an operator cancel of a viewer-scheduled countdown tells
    /// every root client `Region restart has been aborted\n` — and a cancel with
    /// nothing standing tells nobody.
    ///
    /// The witness is the packet on the seated root's own feed and not the reply:
    /// every assertion the cancel rounds above make reads the reply and the
    /// lifecycle slot, so an `abort` that notified nobody would leave them green.
    /// It is not a viewer socket either, for the second cancel's half: the alert
    /// is reliable and retransmits until the viewer acknowledges it, so a socket
    /// that never acks cannot tell a second cancel from the first's retransmission.
    /// The socket half is
    /// `an_operator_cancel_of_a_standing_countdown_reaches_every_root` in this
    /// crate's binary rounds.
    /// The countdown is armed through the entry point the dispatch arm calls and
    /// the cancel goes through the real listener, so the door, the ladder and the
    /// frame's all-roots walk are all on the path this reads.
    #[tokio::test]
    async fn an_operator_cancel_of_a_viewer_countdown_tells_once_and_twice_tells_nobody() {
        let _hold = hold().await;
        let worker = worker().await;
        let (frame, feed) = seated_with_feed().await;
        let admin = listener().with_region(region(Some(Arc::clone(&frame))));

        // The viewer's own schedule, the way `circuit_dispatch`'s restart arm
        // reaches it: a countdown whose first rung stands a thirty second timer.
        crate::estate_restart::spawn(Some(Arc::clone(&frame)));
        crate::estate_restart::schedule(120);
        // The rung's notice is what makes the cancel below a cancel of a standing
        // timer: `Ladder::schedule` sets `armed` before it posts, so a notice on
        // the feed means 287's guard will find one.
        let notices = waited_for(&feed, Duration::from_secs(20), |packet| {
            matches!(packet, AvatarPacket::RestartNotice { .. })
        })
        .await;
        assert!(
            !notices.is_empty(),
            "the countdown's first rung never reached the seated root, so the \
             ladder was never armed and the cancel below proves nothing"
        );

        let cancel = format!("{}{}", name_member(), string_member("alerts", "-1"));
        let answer = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            answer.contains("<name>success</name><value><boolean>1</boolean>"),
            "{answer}"
        );
        assert!(
            answer.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{answer}"
        );

        let alerts = waited_for(&feed, Duration::from_secs(20), |packet| {
            matches!(packet, AvatarPacket::AgentAlert(_))
        })
        .await;
        let texts: Vec<String> = alerts
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::AgentAlert(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec![crate::estate_restart::ABORT_MESSAGE.to_owned()],
            "333's text did not reach the seated root, so the cancel of a \
             standing countdown notified nobody: {answer}"
        );

        // 287's guard on the second cancel: the countdown is down, so a cancel
        // that finds no timer standing stops nothing and tells nobody.
        let again = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            again.contains("<name>success</name><value><boolean>1</boolean>"),
            "{again}"
        );
        let quiet = waited_for(&feed, Duration::from_secs(2), |packet| {
            matches!(packet, AvatarPacket::AgentAlert(_))
        })
        .await;
        assert!(
            quiet.is_empty(),
            "a cancel with no timer standing told a root: {quiet:?}"
        );

        forget();
        stopped(worker).await;
    }

    /// 331–333's cancel over a countdown the *admin* armed, which is the case
    /// this row's independent review found silent. The pin's one `m_CountdownTimer`
    /// (46) is armed by both doors — `RemoteAdminPlugin.cs` 386 asks the same
    /// `IRestartModule` `EstateManagementModule.cs` 783 asks for the viewer — so
    /// 287's guard finds a timer standing after an admin schedule and 291–292
    /// sends 333's text to every root through `SendNotificationToUsersInRegion`
    /// (`DialogModule.cs` 189–195). Ferroan's admin half is
    /// [`crate::region_lifecycle`]'s one-shot and not a rung of this crate's
    /// ladder, so the guard reads both halves and the flag the cancel arm
    /// carries is the one this round exercises, the ladder standing idle.
    ///
    /// Both the schedule and the cancel go through the real listener and the
    /// witness is the packet on the seated root's own feed: the reply carries
    /// 334–335's three members whether or not anything was notified, so a cancel
    /// that told nobody would leave every assertion read off it green. The
    /// socket half of the same text is
    /// `an_operator_cancel_of_a_standing_countdown_reaches_every_root` in this
    /// crate's binary rounds, and the ladder's own half the round above.
    #[tokio::test]
    async fn the_cancel_of_an_admin_scheduled_restart_tells_every_root() {
        let _hold = hold().await;
        let worker = worker().await;
        let (frame, feed) = seated_with_feed().await;
        let admin = listener().with_region(region(Some(Arc::clone(&frame))));
        // The ladder worker `startup.rs` installs for the life of the region:
        // the cancel's abort is a command into its queue, and with no worker
        // standing the command is dropped and the round would read a silence
        // that is the queue's and not the guard's. The ladder itself stays
        // idle, which is what makes the admin half the guard's whole weight.
        crate::estate_restart::spawn(Some(Arc::clone(&frame)));

        // 386's schedule through the admin door, and the slot's own readout as
        // the witness that a countdown stands for the cancel below to find.
        let scheduled = call(
            &admin,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                &format!("{}{}", name_member(), string_member("alerts", "120")),
            ),
        )
        .await;
        assert!(
            scheduled.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{scheduled}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "the admin schedule armed no countdown, so the cancel below proves \
             nothing: {scheduled}"
        );

        let cancel = format!("{}{}", name_member(), string_member("alerts", "-1"));
        let answer = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            answer.contains("<name>success</name><value><boolean>1</boolean>"),
            "{answer}"
        );
        assert!(
            answer.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{answer}"
        );
        assert_eq!(pending(), None, "the cancel left the restart standing");

        let alerts = waited_for(&feed, Duration::from_secs(20), |packet| {
            matches!(packet, AvatarPacket::AgentAlert(_))
        })
        .await;
        let texts: Vec<String> = alerts
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::AgentAlert(text) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(
            texts,
            vec![crate::estate_restart::ABORT_MESSAGE.to_owned()],
            "333's text did not reach the seated root, so the cancel of an \
             admin-scheduled restart notified nobody: {answer}"
        );

        // 287's guard on the second cancel: neither half stands, so neither
        // tells, as the round above reads on a viewer countdown.
        let again = call(&admin, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            again.contains("<name>success</name><value><boolean>1</boolean>"),
            "{again}"
        );
        let quiet = waited_for(&feed, Duration::from_secs(2), |packet| {
            matches!(packet, AvatarPacket::AgentAlert(_))
        })
        .await;
        assert!(
            quiet.is_empty(),
            "a second cancel with no timer standing told a root: {quiet:?}"
        );

        forget();
        stopped(worker).await;
    }

    /// The restart is Q819's door and nothing else: with
    /// `[Startup] InworldRestartShutsDown` unset the named region starts again,
    /// and with it set the same request ends the process, which is
    /// `Scene.RestartNow` 1503–1505's console `shutdown` branch.
    #[tokio::test]
    async fn a_restart_reaches_the_one_door_q819_built_or_ends_the_process() {
        let _hold = hold().await;
        let worker = worker().await;
        let _restart = restart_arm();

        let one = listener().with_region(region(Some(frame())));
        let reply = call(&one, &request(ADMIN_RESTART, PASSWORD, &name_member())).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::Restart),
            "{reply}"
        );
        forget();

        // The key set, and the region parameters are not read at all: 281's own
        // condition is that `CurrentOrFirstScene` answered null.
        // This one reaches no frame: 281's own condition is that the manager's
        // current or first scene answered, and a region the listener carries is
        // that scene whatever it holds.
        let all = listener()
            .with_region(region(None))
            .with_startup(RestartStartup {
                restart_shuts_down: true,
                skip_delay_on_empty_region: false,
            });
        let reply = call(&all, &request(ADMIN_RESTART, PASSWORD, "")).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::RestartShutsDown),
            "{reply}"
        );
        forget();

        // And the restart that stands fires the door Q819 built and not the
        // process-end one, so the region starts again rather than ending.
        let reply = call(
            &one,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                &format!("{}{}", name_member(), string_member("alerts", "0")),
            ),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        fired(restart_requested, "restart to fire").await;
        assert!(
            !requested(),
            "a restart also reached the process-end door, so the region would \
             end instead of starting again"
        );

        stopped(worker).await;
        restart_disarm();
    }

    /// 341–373: the count, and the delay it shortens to nothing. The key is
    /// `SkipDelayOnEmptyRegion` and the count is root presences that are neither
    /// a child nor an NPC (359–362), so a seated root keeps the wait and a region
    /// hosting nobody shortens it to zero at 371.
    ///
    /// The lower bound on a wait that stands is one second and not the fifty-five
    /// the slot's own test uses, because what the seated act below witnesses is
    /// that the body did not zero the wait and not how long the host took to read
    /// it: a floor measuring the clock would redden on a stall, and a body that
    /// zeroed the wait whatever the count said reads as zero either way. The
    /// ceiling, the kind and — for the shortened wait — that it arrives are
    /// asserted as they were.
    #[tokio::test]
    async fn an_empty_region_shortens_the_wait_and_a_seated_avatar_keeps_it() {
        let _hold = hold().await;
        let worker = worker().await;
        let _restart = restart_arm();
        let minute = format!("{}{}", name_member(), string_member("alerts", "60"));

        // The control: with the key unset the body never counts.
        let keeping = listener().with_region(region(Some(frame())));
        let reply = call(&keeping, &request(ADMIN_RESTART, PASSWORD, &minute)).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        let (kind, left) = pending().expect("the minute stands");
        assert_eq!(kind, Lifecycle::Restart, "{reply}");
        assert!(
            left <= Duration::from_secs(60),
            "the wait read as {left:?}, which is longer than the minute asked for"
        );
        forget();

        // A seated root and a seated child: the root counts and the child does
        // not, so the count is one and the minute stands. The count is asserted
        // here and not through the delay alone, because the body only asks
        // whether the count is zero: a filter that dropped `!row.child` would
        // count two, keep the minute and pass every assertion below it. This
        // act's body round runs on the default listener, so 341's key is off and
        // what it witnesses is the filter and not the body's use of the count;
        // the act after it witnesses that with the key set.
        let seated_frame = seated().await;
        let counted = listener()
            .restart_avatars(Some(&region(Some(Arc::clone(&seated_frame)))))
            .await;
        assert_eq!(
            counted, 1,
            "the seated frame counted {counted}, which is not the root alone"
        );
        let seated = listener().with_region(region(Some(Arc::clone(&seated_frame))));
        let reply = call(&seated, &request(ADMIN_RESTART, PASSWORD, &minute)).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        let (kind, left) = pending().expect("the minute stands with an avatar in the region");
        assert_eq!(kind, Lifecycle::Restart, "{reply}");
        assert!(left <= Duration::from_secs(60), "{left:?}");
        forget();

        // The key set and a region hosting one: 368's test is the count and not
        // the key, so the minute stands here exactly as it stood with the key
        // off, and this act — and not the direct call above — is what read the
        // count. Without it the branch is witnessed only from its zero side: a
        // body that zeroed the wait whatever the count said would keep every
        // assertion above green while a region full of avatars lost its
        // countdown, and the round below, which hosts nobody, agrees with it.
        let seated_skipping = listener()
            .with_region(region(Some(Arc::clone(&seated_frame))))
            .with_startup(RestartStartup {
                restart_shuts_down: false,
                skip_delay_on_empty_region: true,
            });
        let reply = call(&seated_skipping, &request(ADMIN_RESTART, PASSWORD, &minute)).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        let (kind, left) = pending().expect("the minute stands with an avatar in the region");
        assert_eq!(kind, Lifecycle::Restart, "{reply}");
        assert!(
            left > Duration::from_secs(1),
            "the wait read as {left:?}, so the body zeroed it with an avatar seated"
        );
        assert!(left <= Duration::from_secs(60), "{left:?}");
        forget();

        // The key set and a region hosting nobody: 371 sets the wait to zero and
        // the worker fires at once, where the same request above waited a minute.
        let skipping = listener()
            .with_region(region(Some(frame())))
            .with_startup(RestartStartup {
                restart_shuts_down: false,
                skip_delay_on_empty_region: true,
            });
        let reply = call(&skipping, &request(ADMIN_RESTART, PASSWORD, &minute)).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        fired(restart_requested, "shortened restart to fire").await;

        stopped(worker).await;
        restart_disarm();
    }

    /// 568 and 294: the waits each body starts with, and the message the pin
    /// announces with the shutdown's.
    ///
    /// The expectations are the pin's own numbers written out and not the
    /// module's constants, because a comparison against the constant the code
    /// reads is true whatever the constant says: change 568's `2000` to `5000`
    /// and a test comparing against [`SHUTDOWN_WAIT_MS`] moves both sides and
    /// stays green. Written out, the test is the only thing in the tree that
    /// reddens when a default drifts off its cited line.
    ///
    /// The two defaults are read off the functions and not off a clock, because
    /// a body-level read of the slot competes with the worker's own deadline.
    #[tokio::test]
    async fn the_wait_each_body_starts_with_is_the_pins_default() {
        assert_eq!(
            shutdown_wait(&members(&[])).expect("568's default"),
            (2_000, "Region is going down now.".to_owned()),
            "the shutdown's default wait or message is not 568's and 583's"
        );
        assert_eq!(
            restart_wait(&members(&[])).expect("294's default"),
            RestartWait::Seconds(30),
            "the restart's default wait is not 294's thirty seconds"
        );

        let _hold = hold().await;
        let worker = worker().await;
        let admin = listener().with_region(region(Some(frame())));

        let reply = call(&admin, &request(ADMIN_SHUTDOWN, PASSWORD, "")).await;
        assert!(
            reply.contains("<name>success</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        let (kind, left) = pending().expect("the default shutdown wait stands");
        assert_eq!(kind, Lifecycle::ShutDown, "{reply}");
        assert!(
            left <= Duration::from_millis(2_000),
            "the body scheduled {left:?} rather than 568's two seconds"
        );
        forget();

        let reply = call(&admin, &request(ADMIN_RESTART, PASSWORD, &name_member())).await;
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        let (kind, left) = pending().expect("the default restart wait stands");
        assert_eq!(kind, Lifecycle::Restart, "{reply}");
        assert!(
            left <= Duration::from_secs(30),
            "the body scheduled {left:?} rather than 294's thirty seconds"
        );

        stopped(worker).await;
    }

    /// 577–579's message over 578's division, read as the pin reads it: the
    /// divisor is 1000 and not the 2000 the body starts with at 568, so a 60000 ms
    /// wait announces sixty seconds and a 2000 ms wait announces two.
    ///
    /// The expectations are the pin's own arithmetic written out and not a
    /// constant the code divides by, for the reason
    /// [`the_wait_each_body_starts_with_is_the_pins_default`] gives: a test that
    /// uses the divisor the code uses moves both sides and stays green whatever
    /// the divisor says. The waits are the ones the two numbers disagree about —
    /// 2000 is where 568's default lands, 60000 is a wait a viewer is actually
    /// given, 1500 is the truncation the restart's 326 already witnesses at 999,
    /// -5000 is the negative 578 announces before 614's timer refuses it, and 0
    /// is the wait the timer refuses outright while 578 still announces zero
    /// seconds — the text the notices carry before that refusal.
    ///
    /// This is the text the pin hands 595 and 608, so it is the text every avatar
    /// reads: `shutdown_walk` passes it on unchanged to the dialog and the alert.
    #[test]
    fn the_delayed_notice_divides_by_a_thousand_and_not_by_the_default_wait() {
        for (text, ms, message) in [
            (
                "60000",
                60_000_i32,
                "Region is going down in 60 second(s). Please save what you are doing and log out.",
            ),
            (
                "2000",
                2_000_i32,
                "Region is going down in 2 second(s). Please save what you are doing and log out.",
            ),
            (
                "1500",
                1_500_i32,
                "Region is going down in 1 second(s). Please save what you are doing and log out.",
            ),
            (
                "-5000",
                -5_000_i32,
                "Region is going down in -5 second(s). Please save what you are doing and log out.",
            ),
            (
                "0",
                0_i32,
                "Region is going down in 0 second(s). Please save what you are doing and log out.",
            ),
        ] {
            let (wait, quoted) =
                shutdown_wait(&members(&[("shutdown", "delayed"), ("milliseconds", text)]))
                    .expect("571-573 admit the delayed branch");
            assert_eq!(wait, ms, "568's wait is the request's own, in {text} ms");
            assert_eq!(quoted, message, "578's divisor is 1000, for {text} ms");
        }
    }

    /// A negative wait is refused by the body and not by the timer: 578's
    /// division announces a negative count of seconds first, the notices at
    /// 586–611 go out, and only then does 614's `new System.Timers.Timer` refuse
    /// the interval. The restart reaches it the same way, at 144's
    /// `while (seconds > 0)` building an empty ladder.
    ///
    /// Neither refusal carries a limit id: a sign is not a size, and
    /// [`ferroan_diag::refuse`] takes an unsigned `observed`.
    #[tokio::test]
    async fn a_negative_delay_is_refused_after_the_notices_have_gone_out() {
        let _hold = hold().await;
        let worker = worker().await;
        let admin = listener().with_region(region(Some(frame())));

        let reply = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("-5000")),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>0</boolean>"),
            "{reply}"
        );
        assert!(
            reply.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "565 set the flag before the refusal: {reply}"
        );
        assert!(
            reply.contains(&format!("<string>{DELAY_NEGATIVE}</string>")),
            "{reply}"
        );
        assert_eq!(pending(), None, "a refused wait stood in the slot: {reply}");

        let reply = call(
            &admin,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                &format!("{}{}", name_member(), string_member("alerts", "-60")),
            ),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>0</boolean>"),
            "{reply}"
        );
        assert!(
            reply.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        assert!(
            reply.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "the catch at 393 clears it and the outer one rewrites it: {reply}"
        );
        assert!(
            reply.contains(&format!("<string>{DELAY_NEGATIVE}</string>")),
            "{reply}"
        );
        assert_eq!(pending(), None, "a refused wait stood in the slot: {reply}");

        stopped(worker).await;
    }

    /// A wait past the ceiling is refused under its own id, and the reply carries
    /// the members the body had already set. This is the admin surface's half of
    /// [`ferroan_diag::REGION_END_DELAY`]; the slot's own half is
    /// `region_lifecycle`'s.
    #[tokio::test]
    async fn a_delay_past_the_ceiling_is_refused_and_reported_under_its_id() {
        let _hold = hold().await;
        let worker = worker().await;
        let admin = listener().with_region(region(Some(frame())));
        let before = reported(ferroan_diag::REGION_END_DELAY);
        let over = (MAX_DELAY.as_millis() + 1).to_string();

        let reply = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown(&over)),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>0</boolean>"),
            "{reply}"
        );
        assert!(
            reply.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "{reply}"
        );
        assert!(
            reply.contains(&format!("<string>{}</string>", Refusal::TooLong)),
            "{reply}"
        );
        assert_eq!(
            reported(ferroan_diag::REGION_END_DELAY),
            before + 1,
            "the refusal left no readout behind, so a bound that cuts is invisible"
        );
        assert_eq!(pending(), None, "a refused wait stood in the slot: {reply}");

        stopped(worker).await;
    }

    /// 294–329, read as the pin reads it: `alerts` wins over `milliseconds`, the
    /// cancel test needs exactly one entry reading `-1`, the total starts at zero
    /// and adds every entry, and `milliseconds / 1000` is C#'s truncating
    /// division — which truncates toward zero, so `-1500` is `-1` and not `-2`.
    #[test]
    fn the_alert_list_sums_and_the_milliseconds_divide() {
        for (text, expected) in [
            ("10,20,30", RestartWait::Seconds(60)),
            ("-1", RestartWait::Cancel),
            ("-1,30", RestartWait::Seconds(29)),
            ("0", RestartWait::Seconds(0)),
            ("-60", RestartWait::Seconds(-60)),
            (" 30 ", RestartWait::Seconds(30)),
        ] {
            assert_eq!(
                restart_wait(&members(&[("alerts", text)])).expect("the list reads"),
                expected,
                "alerts={text:?}"
            );
        }
        for (text, expected) in [
            ("1500", RestartWait::Seconds(1)),
            ("999", RestartWait::Seconds(0)),
            ("-1", RestartWait::Cancel),
            ("-1500", RestartWait::Seconds(-1)),
            ("2147483647", RestartWait::Seconds(2147483)),
        ] {
            assert_eq!(
                restart_wait(&members(&[("milliseconds", text)])).expect("the wait reads"),
                expected,
                "milliseconds={text:?}"
            );
        }
        // 297's `ContainsKey` wins over 316's, so a request carrying both reads
        // only the first.
        assert_eq!(
            restart_wait(&members(&[("alerts", "-1"), ("milliseconds", "60000")]))
                .expect("the first key wins"),
            RestartWait::Cancel
        );
    }

    /// The bound the pin has none of: 299 splits a list of any length and 310
    /// converts every entry, so a request can name thousands. Ferroan counts the
    /// entries before it converts any of them and reports
    /// [`ferroan_diag::REMOTE_ADMIN_ALERT_COUNT`].
    #[tokio::test]
    async fn a_list_past_the_count_bound_is_refused_before_any_entry_is_read() {
        let _hold = hold().await;
        let before = reported(ferroan_diag::REMOTE_ADMIN_ALERT_COUNT);
        let many = (0..=ALERT_COUNT_LIMIT)
            .map(|_| "1")
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            restart_wait(&members(&[("alerts", many.as_str())])),
            Err(ALERT_COUNT_EXCEEDED.to_owned()),
            "a list of {} entries was read rather than counted and refused",
            ALERT_COUNT_LIMIT + 1
        );
        assert_eq!(
            reported(ferroan_diag::REMOTE_ADMIN_ALERT_COUNT),
            before + 1,
            "the refusal left no readout behind"
        );
        // The bound itself is not past itself.
        let at = (0..ALERT_COUNT_LIMIT)
            .map(|_| "1")
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            restart_wait(&members(&[("alerts", &at)])).expect("the bound admits itself"),
            RestartWait::Seconds(ALERT_COUNT_LIMIT as i64)
        );
    }

    /// 586–611's fold: which walk the request asks for, or neither. A `<nil/>`
    /// member reads the empty text through [`cast_string`], fails both tests and
    /// reaches the alert, and a value that is neither text nor nil throws the
    /// cast fault at 587 or 601.
    #[test]
    fn the_shutdown_notice_faces() {
        for (text, expected) in [
            ("dialog", Some(ShutdownNotice::Dialog)),
            ("none", None),
            ("", Some(ShutdownNotice::Alert)),
            ("Dialog", Some(ShutdownNotice::Alert)),
            ("toast", Some(ShutdownNotice::Alert)),
        ] {
            assert_eq!(
                shutdown_notice(&members(&[("noticetype", text)])).expect("the face reads"),
                expected,
                "noticetype={text:?}"
            );
        }
        // 600's `!ContainsKey` is the alert's own arm, so an absent key never
        // reaches a cast.
        assert_eq!(
            shutdown_notice(&members(&[])).expect("an absent key is the alert"),
            Some(ShutdownNotice::Alert)
        );
        // 575's and 587's `.ToString()` on a null: the nil reads the empty text
        // here and the alert with it.
        assert_eq!(
            shutdown_notice(&[("noticetype".to_owned(), Value::Nil)]).expect("a nil reads"),
            Some(ShutdownNotice::Alert)
        );
        // A value that is neither text nor nil throws at 587.
        assert!(shutdown_notice(&[("noticetype".to_owned(), Value::Integer(1))]).is_err());
    }

    /// One root viewer seated and arrived, with the feed its own link carries.
    /// [`seated`] seats the same shape and keeps the feed to itself; a round that
    /// has to read what the notice walk sent cannot. The arrival is what makes the
    /// presence a root — `arrive_at_rest` holds no actor until it runs — and both
    /// of the pin's walks read that, at 593–595 and 606–608.
    async fn seated_with_feed() -> (Arc<TerrainFrame>, Arc<ferroan_scene::terse::ViewerFeed>) {
        let frame = TerrainFrame::start_without_map().expect("a frame");
        let root = Uuid::from_u128(69203);
        let feed = frame.new_feed();
        let link = ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(AtomicBool::new(true)),
            circuit_open: Arc::new(AtomicBool::new(true)),
            look: look(&root.as_u128().to_string()),
            teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
            rights: DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame
            .attach(root, link)
            .expect("the attach posts")
            .wait()
            .await
            .expect("the attach answers");
        frame
            .arrive(root, pose([128.0, 128.0, 25.0]), [0.0; 3])
            .expect("the arrive posts")
            .wait()
            .await
            .expect("the arrive answers");
        (Arc::new(frame), feed)
    }

    /// The general alerts one feed carries, bounded. The frame delivers on its own
    /// thread, so the walk's answer is not the delivery, and
    /// `take_avatar_packets` removes what it hands over — every poll's packets are
    /// kept and the predicate reads their union, as `attachment_save.rs`'s delivery
    /// bound does. An empty feed at the deadline is a failure and not a return: a
    /// round that witnesses a packet has to be able to reddened on its absence.
    async fn alert_texts(feed: &ferroan_scene::terse::ViewerFeed) -> Vec<String> {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        let mut arrived: Vec<String> = Vec::new();
        loop {
            arrived.extend(
                feed.take_avatar_packets(usize::MAX).into_iter().filter_map(
                    |packet| match packet {
                        AvatarPacket::Alert(text) => Some(text),
                        _ => None,
                    },
                ),
            );
            if !arrived.is_empty() {
                return arrived;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the general alert never reached the seated viewer"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// 331–337's cancel over a restart the startup key turned into an end. The
    /// pin's countdown is `RestartModule`'s `m_CountdownTimer` (46) whichever door
    /// it will reach, and `AbortRestart` 285–298 stops it without reading
    /// `InworldRestartShutsDown` — `Scene.RestartNow` 1503–1505 decides the door at
    /// fire time, not at arm time. So with the key set the cancel still takes the
    /// restart back, and a cancel that named only the region's own restart would
    /// answer the pin's `success` true over a process it could not stop.
    ///
    /// Four acts and not one. The control is what makes the empty slot the
    /// cancel's rather than a slot never filled; the keyed restart at no wait is
    /// what makes the slot reusable and the door the variant names, waited for
    /// rather than assumed; and the shutdown is what makes it not "drop anything
    /// standing", because 614's timer is the operator's own end and the pin has no
    /// cancel for it. The doors' state is asserted only in that last-but-one act,
    /// where the wait is zero: a `false` read against the 60-second wait would
    /// witness the clock and not the cancel.
    #[tokio::test]
    async fn a_restart_under_the_key_is_cancelled_and_a_shutdown_stands() {
        let _hold = hold().await;
        let worker = worker().await;
        let _restart = restart_arm();
        // The process-end door is armed per start, by `serve` and not by a test,
        // and an unarmed one answers `request()` false — so the keyed restart's
        // fire would leave `requested()` false and the wait below a wait on a door
        // that cannot answer it. Fully qualified, as this file's other calls into
        // the module are, and closed by `disarm` at the end.
        let _end = crate::region_lifecycle::arm();
        let cancel = format!("{}{}", name_member(), string_member("alerts", "-1"));
        let minute = format!("{}{}", name_member(), string_member("alerts", "60"));
        let keyed = listener()
            .with_region(region(None))
            .with_startup(RestartStartup {
                restart_shuts_down: true,
                skip_delay_on_empty_region: false,
            });

        // The control: the key set, so the restart stands as the end it becomes.
        let standing = call(&keyed, &request(ADMIN_RESTART, PASSWORD, &minute)).await;
        assert!(
            standing.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{standing}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::RestartShutsDown),
            "{standing}"
        );

        // The cancel takes it back: 334–335's three members and an empty slot.
        let answer = call(&keyed, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            answer.contains("<name>success</name><value><boolean>1</boolean>"),
            "{answer}"
        );
        assert!(
            answer.contains("<name>rebooting</name><value><boolean>0</boolean>"),
            "{answer}"
        );
        assert_eq!(
            pending(),
            None,
            "the cancel left the keyed restart standing, so the process would end \
             after the operator was told it had been called off: {answer}"
        );

        // And the slot takes the keyed restart again, at no wait, into the
        // process-end door and not into Q819's: 1503–1505's branch, waited for.
        let at_once = call(
            &keyed,
            &request(
                ADMIN_RESTART,
                PASSWORD,
                &format!("{}{}", name_member(), string_member("alerts", "0")),
            ),
        )
        .await;
        assert!(
            at_once.contains("<name>rebooting</name><value><boolean>1</boolean>"),
            "{at_once}"
        );
        fired(requested, "the keyed restart to fire").await;
        assert!(
            !restart_requested(),
            "a restart under the key reached Q819's door, so the region would have \
             started again instead of ending the process"
        );
        forget();

        // The shutdown's own end is not the restart's countdown, so the cancel
        // answers the same three members and leaves it standing.
        let end = call(
            &keyed,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("600000")),
        )
        .await;
        assert!(
            end.contains("<name>success</name><value><boolean>1</boolean>"),
            "{end}"
        );
        let refused = call(&keyed, &request(ADMIN_RESTART, PASSWORD, &cancel)).await;
        assert!(
            refused.contains("<name>success</name><value><boolean>1</boolean>"),
            "{refused}"
        );
        assert_eq!(
            pending().map(|(kind, _)| kind),
            Some(Lifecycle::ShutDown),
            "a restart cancel dropped a pending shutdown, so the process would live \
             on an end the operator asked for: {refused}"
        );

        stopped(worker).await;
        restart_disarm();
        crate::region_lifecycle::disarm();
    }

    /// 586–611's notices go out before 614's timer refuses the interval, and the
    /// ordering is the thing this round measures: a request whose wait is negative
    /// still tells every avatar what is happening, which is 578's text over 577's
    /// division reaching a viewer and not only the refusal reaching the caller.
    ///
    /// The witness is the packet and not the reply. Every assertion
    /// `a_negative_delay_is_refused_after_the_notices_have_gone_out` makes reads the
    /// reply and the slot, so moving the `u64::try_from` above the walk leaves all
    /// of them green while the seated viewer hears nothing; this round reddens on
    /// that move, because [`alert_texts`] fails at its deadline on the empty feed
    /// rather than returning it. The text is 578's own arithmetic written out for
    /// -5000 and not a constant the code divides by, for the reason
    /// `the_delayed_notice_divides_by_a_thousand_and_not_by_the_default_wait` gives.
    #[tokio::test]
    async fn the_notice_reaches_the_viewer_before_a_negative_wait_is_refused() {
        let _hold = hold().await;
        let worker = worker().await;
        let (frame, feed) = seated_with_feed().await;
        let admin = listener().with_region(region(Some(frame)));

        let reply = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("-5000")),
        )
        .await;
        assert!(
            reply.contains(&format!("<string>{DELAY_NEGATIVE}</string>")),
            "{reply}"
        );
        assert_eq!(pending(), None, "a refused wait stood in the slot: {reply}");

        assert_eq!(
            alert_texts(&feed).await,
            vec![
                "Region is going down in -5 second(s). Please save what you are \
                 doing and log out."
                    .to_owned()
            ],
            "608's general alert did not reach the seated viewer, so the refusal ran \
             before the notices went out: {reply}"
        );

        stopped(worker).await;
    }

    /// 614's constructor refuses a zero interval the way it refuses a negative
    /// one — `new System.Timers.Timer(0)` throws `ArgumentException` with
    /// `Invalid value '0' for parameter 'interval'.` on the pinned runtime — and
    /// the method has no `try` of its own, so the notices at 586–611 go out
    /// first, 578's "0 second(s)" text among them, and the caller is answered
    /// `success` false over 565's `accepted` true with nothing scheduled: the
    /// process does not end on a request that named no wait.
    ///
    /// The seated viewer is the witness the reply alone is not: the assertions
    /// every refusal round reads would stay green with the refusal moved above
    /// the walk, so this round reddens on that move the way
    /// `the_notice_reaches_the_viewer_before_a_negative_wait_is_refused` does,
    /// and the notice's own text is 578's arithmetic written out for 0 and not a
    /// constant the code divides by.
    #[tokio::test]
    async fn a_zero_delay_is_refused_after_the_notices_have_gone_out() {
        let _hold = hold().await;
        let worker = worker().await;
        let (frame, feed) = seated_with_feed().await;
        let admin = listener().with_region(region(Some(frame)));

        let reply = call(
            &admin,
            &request(ADMIN_SHUTDOWN, PASSWORD, &delayed_shutdown("0")),
        )
        .await;
        assert!(
            reply.contains("<name>success</name><value><boolean>0</boolean>"),
            "622's success true answered a wait 614's constructor refuses: {reply}"
        );
        assert!(
            reply.contains("<name>accepted</name><value><boolean>1</boolean>"),
            "565 set the flag before the refusal: {reply}"
        );
        assert!(
            reply.contains(&format!("<string>{DELAY_ZERO}</string>")),
            "{reply}"
        );
        assert_eq!(
            pending(),
            None,
            "a refused wait stood in the slot, so the process would end on it: {reply}"
        );

        assert_eq!(
            alert_texts(&feed).await,
            vec![
                "Region is going down in 0 second(s). Please save what you are \
                 doing and log out."
                    .to_owned()
            ],
            "608's general alert did not reach the seated viewer, so the refusal ran \
             before the notices went out: {reply}"
        );

        stopped(worker).await;
    }
}

/// P5.77a (Q734): the four admin bodies — `admin_load_heightmap`,
/// `admin_save_heightmap`, `admin_load_xml` and `admin_save_xml` — over a
/// seated frame, a scratch directory and a loopback server. What these carry
/// is the bodies' own faces: the member sets and their order of clearing, the
/// checks' texts, the version switch's three refusals, the source gates'
/// texts, the whole-document charge and its diagnostics counter, the loader
/// refusals the bodies wrap, and the frame doors' answers as they reach the
/// reply. The evidence channel — C# loads the files Ferroan wrote, and the
/// other way round — is the oracle's recording, not these tests, and so is
/// every save face that needs a seated map: no public frame constructor
/// carries one (`frame/scene_open.rs` 21–29), so the save's `Saved`,
/// `Unsupported` and `Io` arms are witnessed by the frame's own tests
/// (`frame/tests/scene_admin.rs`) and the oracle, and the body's save face
/// here is the null-channel one a map-less region answers.
#[cfg(test)]
mod p577a_rules {
    use super::p575b_rules::{admin_request, call, string_member};
    use super::*;
    use ferroan_testkit::TempDir;
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const REGION_ID: &str = "00000691-0000-4000-8000-000000000002";
    const REGION_NAME: &str = "Ferroan Heightmaps";

    /// A listener seated on a frame of its own: the four bodies read the
    /// region through [`RemoteAdmin::region_for`] (2475–2505), and the frame
    /// answers every door. The frame starts without a map, so the heightmap
    /// gate's target is `walk::DEFAULT_EXTENT` — the same 256 the pin's
    /// `[Startup]` forces (P2.0d) — the merge's null channel and the save's
    /// null-reference face both stand, and the XML doors hold an empty scene.
    fn seated() -> RemoteAdmin {
        let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
        RemoteAdmin::new(&RemoteAdminSettings {
            enabled: true,
            port: 0,
            bind_ip_address: String::new(),
            access_password: "s3cret-pass".to_owned(),
            access_ip_addresses: Vec::new(),
            enabled_methods: "all".to_owned(),
            region_limit: None,
            create_region_enable_voice: None,
            create_region_public: None,
            region_file_template: None,
        })
        .expect("a listener")
        .with_region(AdminRegion {
            id: Uuid::parse_str(REGION_ID).expect("an id"),
            name: REGION_NAME.to_owned(),
            frame: Some(frame),
            stop: Arc::new(StopSlot::new()),
        })
    }

    /// One v1 group and one v2 group, the shapes the frame's own tests load
    /// (`frame/tests/scene_admin.rs` 15–29): the v1 form nests the part under
    /// `RootPart` beside `OtherParts`, the v2 form writes it directly.
    fn v1_group() -> String {
        "<SceneObjectGroup><RootPart><SceneObjectPart><UUID>\
         71234567-89ab-cdef-0123-456789abcdef</UUID></SceneObjectPart>\
         </RootPart><OtherParts /></SceneObjectGroup>"
            .to_owned()
    }

    fn v2_group() -> String {
        "<SceneObjectGroup><SceneObjectPart><UUID>\
         71234567-89ab-cdef-0123-456789abcdef</UUID></SceneObjectPart>\
         </SceneObjectGroup>"
            .to_owned()
    }

    fn scene_doc(group: &str) -> Vec<u8> {
        format!("<scene>\n{group}\n</scene>\n").into_bytes()
    }

    /// The reply's boolean member, read one member at a time because the
    /// reply sorts members by key (the pin's `Hashtable` order is not
    /// reproducible).
    fn has_boolean(reply: &str, name: &str, one: bool) -> bool {
        let flag = if one {
            "<boolean>1</boolean>"
        } else {
            "<boolean>0</boolean>"
        };
        reply.contains(&format!("<name>{name}</name><value>{flag}"))
    }

    fn has_string(reply: &str, name: &str, text: &str) -> bool {
        reply.contains(&format!(
            "<name>{name}</name><value><string>{text}</string>"
        ))
    }

    /// A listener on an ephemeral loopback port, with the base URL to fetch
    /// — the shape `admin_fetch`'s own tests carry.
    async fn listener() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let base = format!("http://{}", listener.local_addr().expect("an address"));
        (listener, base)
    }

    /// Reads a GET's request head, up to its `\r\n\r\n` terminator, so the
    /// reply is written after the request has left — the shape
    /// `admin_fetch`'s own tests carry, and the reason a reply written before
    /// the request races the connection does not answer.
    async fn read_request_head(socket: &mut tokio::net::TcpStream) {
        let mut buf = [0u8; 1024];
        let mut received = Vec::new();
        loop {
            let Ok(Ok(count)) =
                tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buf)).await
            else {
                return;
            };
            if count == 0 {
                return;
            }
            received.extend_from_slice(&buf[..count]);
            if received.windows(4).any(|window| window == b"\r\n\r\n") || received.len() > 8192 {
                return;
            }
        }
    }

    /// Serves one canned reply on the listener, then closes it.
    async fn serve(listener: TcpListener, head: String, body: Vec<u8>) {
        let Ok((mut socket, _)) = listener.accept().await else {
            return;
        };
        read_request_head(&mut socket).await;
        if socket.write_all(head.as_bytes()).await.is_err()
            || socket.write_all(&body).await.is_err()
        {
            return;
        }
        let _ = socket.flush().await;
    }

    /// The refuse count the diagnostics hold for `id`, read the way
    /// `admin_fetch`'s bound tests read it.
    fn hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// The serial guard on the `remote-admin.scene-xml-bytes` reporting site.
    /// The counter behind it is process-wide and libtest runs these tests in
    /// parallel, so every test that drives a refusal of the id — reading its
    /// delta or not — takes this guard: a mover left unguarded reddens the
    /// measuring test on one run and greens on the next. The guard is tokio's
    /// because these tests await under it, and a std guard held across an
    /// await is the lint the workspace turns into an error.
    static BOUND_GUARD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    async fn bound_guard() -> tokio::sync::MutexGuard<'static, ()> {
        BOUND_GUARD.lock().await
    }

    /// The v1 load reads the file (49's second source) and answers the pin's
    /// members: `switched` (1848) and `loaded` (1870), and no `success` —
    /// this body never writes one — and no `accepted`, which only the two
    /// checks set, and only false. The version member is absent, which is
    /// the pin's default "1" (1850).
    #[tokio::test]
    async fn the_v1_load_reads_a_file_and_answers_the_pin_s_members() {
        let dir = TempDir::new("ferroan-q734-v1-load");
        let file = dir.path().join("scene.xml");
        std::fs::write(&file, scene_doc(&v1_group())).expect("a scene file");
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_LOAD_XML,
                &format!(
                    "{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8"))
                ),
            ),
        )
        .await;
        assert!(has_boolean(&reply, "switched", true), "{reply}");
        assert!(has_boolean(&reply, "loaded", true), "{reply}");
        assert!(!reply.contains("<name>success</name>"), "{reply}");
        assert!(!reply.contains("<name>accepted</name>"), "{reply}");
    }

    /// v1's gate (`SceneXmlLoader.cs` 49): a case-sensitive `http:` prefix —
    /// `https:` is not it — or a file that exists, and neither answers the
    /// throw at 78. The catch (1872–1877) writes both false.
    #[tokio::test]
    async fn the_v1_gate_refuses_https_and_a_missing_file() {
        let dir = TempDir::new("ferroan-q734-v1-gate");
        let missing = dir.path().join("gone.xml");
        for name in [
            "https://127.0.0.1:1/scene.xml".to_owned(),
            missing.to_str().expect("utf-8").to_owned(),
        ] {
            let reply = call(
                &seated(),
                &admin_request(
                    ADMIN_LOAD_XML,
                    &format!(
                        "{}{}{}",
                        string_member("region_id", REGION_ID),
                        string_member("filename", &name),
                        string_member("xml_version", "1")
                    ),
                ),
            )
            .await;
            assert!(
                has_string(
                    &reply,
                    "error",
                    &format!("Could not open file {name} for reading")
                ),
                "{name}: {reply}"
            );
            assert!(has_boolean(&reply, "loaded", false), "{reply}");
            assert!(has_boolean(&reply, "switched", false), "{reply}");
        }
    }

    /// The fetch's own failure: a URL whose port is closed answers the fetch
    /// refusal in either version, and the reply is the catch's (1872–1877):
    /// both members false and the error text, with no `accepted` — this
    /// method never writes the member, which only the two heightmap bodies
    /// set before their work (507 and 541). No recorded case drives an XML
    /// URL fetch failure (case 32 is the gate's own throw, and the
    /// recording's fetch failures are heightmap cases), so the unit test is
    /// the whole witness.
    #[tokio::test]
    async fn an_unreachable_url_in_either_version_answers_the_catch_and_no_accepted() {
        let url = "http://127.0.0.1:1/scene.xml";
        for version in ["1", "2"] {
            let reply = call(
                &seated(),
                &admin_request(
                    ADMIN_LOAD_XML,
                    &format!(
                        "{}{}{}",
                        string_member("region_id", REGION_ID),
                        string_member("filename", url),
                        string_member("xml_version", version)
                    ),
                ),
            )
            .await;
            assert!(
                reply.contains("<name>error</name>"),
                "version {version}: the fetch's own refusal is the error: {reply}"
            );
            assert!(has_boolean(&reply, "loaded", false), "{reply}");
            assert!(has_boolean(&reply, "switched", false), "{reply}");
            assert!(
                !reply.contains("<name>accepted</name>"),
                "version {version}: only the two heightmap bodies set `accepted`: {reply}"
            );
        }
    }

    /// v2's ungated reader (235–240) over a missing file: `XmlTextReader`
    /// answers .NET's `FileNotFoundException` text, which case 30 of the
    /// recording measures at the pin and the replay requires byte for byte.
    #[tokio::test]
    async fn the_v2_load_of_a_missing_file_answers_the_not_found_text() {
        let dir = TempDir::new("ferroan-q734-v2-missing");
        let missing = dir.path().join("gone.xml");
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_LOAD_XML,
                &format!(
                    "{}{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", missing.to_str().expect("utf-8")),
                    string_member("xml_version", "2")
                ),
            ),
        )
        .await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!("Could not find file '{}'.", missing.display())
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "loaded", false), "{reply}");
        assert!(has_boolean(&reply, "switched", false), "{reply}");
    }

    /// The v2 reader opens the name with `XmlTextReader` (237), whose string
    /// constructor resolves it as a URI, so a `file:` scheme loads the file
    /// it names: the recording's case 34 measures the pin doing exactly that,
    /// and the acceptance stands. v1's gate does not resolve the scheme —
    /// `File.Exists` reads the name as the literal path it is — so the same
    /// URL under v1 answers the gate's throw, which the v1 gate test above
    /// covers with a bare name.
    #[tokio::test]
    async fn the_v2_load_of_a_file_url_loads_the_file_it_names() {
        let dir = TempDir::new("ferroan-q734-v2-file-url");
        let file = dir.path().join("scene.xml");
        std::fs::write(&file, scene_doc(&v2_group())).expect("a scene file");
        let url = format!("file://{}", file.display());
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_LOAD_XML,
                &format!(
                    "{}{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", &url),
                    string_member("xml_version", "2")
                ),
            ),
        )
        .await;
        assert!(has_boolean(&reply, "switched", true), "{reply}");
        assert!(has_boolean(&reply, "loaded", true), "{reply}");
    }

    /// [`xml2_source`] resolves a `file:` name through the URL grammar and
    /// leaves every other name as the path it is: the percent decoding, the
    /// localhost host, the host the grammar will not map, bare and relative
    /// names, a fetched scheme and a name that is not a URL at all.
    ///
    /// The `file:` rows are each host's own mapping and not one mapping. The
    /// resolver is `Url::to_file_path`, whose Windows builder maps a host-less
    /// name only through a drive letter and a named host to a UNC path, while
    /// every other host maps the same name to its POSIX path; one arm of one
    /// host cannot assert both. The drive-letter row below is the mapping .NET
    /// answers for the same name — `LocalPath` `C:\tmp\a b.xml` for
    /// `file:///C:/tmp/a%20b.xml`, measured on dotnet 10.0.15 — and the other
    /// three Windows rows are read off that builder (`url` 2.5.8,
    /// `file_url_segments_to_pathbuf_windows`) and not measured on a Windows
    /// host. The non-Windows arm is measured on Linux, which macOS takes the
    /// same code path through.
    #[test]
    fn the_xml2_source_resolves_file_urls_and_leaves_other_names_alone() {
        #[cfg(not(windows))]
        {
            assert_eq!(xml2_source("file:///tmp/a%20b.xml"), "/tmp/a b.xml");
            assert_eq!(
                xml2_source("file://localhost/tmp/scene.xml"),
                "/tmp/scene.xml"
            );
            assert_eq!(
                xml2_source("file://host/share/x.xml"),
                "file://host/share/x.xml"
            );
        }
        #[cfg(windows)]
        {
            assert_eq!(xml2_source("file:///C:/tmp/a%20b.xml"), r"C:\tmp\a b.xml");
            assert_eq!(
                xml2_source("file:///tmp/a%20b.xml"),
                "file:///tmp/a%20b.xml"
            );
            assert_eq!(
                xml2_source("file://localhost/tmp/scene.xml"),
                "file://localhost/tmp/scene.xml"
            );
            assert_eq!(
                xml2_source("file://host/share/x.xml"),
                r"\\host\share\x.xml"
            );
        }
        assert_eq!(xml2_source("/tmp/scene.xml"), "/tmp/scene.xml");
        assert_eq!(xml2_source("scene.xml"), "scene.xml");
        assert_eq!(xml2_source("http://host/x.xml"), "http://host/x.xml");
        assert_eq!(xml2_source("not a url"), "not a url");
    }

    /// The version switch's three refusals (1850–1868): an unknown version is
    /// the default arm's text with the version interpolated, a `<nil/>`
    /// member reads null which `String.Format` prints as the empty text, and
    /// a value the `(string)` cast at 1852 refuses faults before the switch.
    /// The catch writes both false on all three.
    #[tokio::test]
    async fn the_unknown_version_answers_the_default_arm_and_the_cast_refuses() {
        let dir = TempDir::new("ferroan-q734-version");
        let file = dir.path().join("scene.xml");
        std::fs::write(&file, scene_doc(&v2_group())).expect("a scene file");
        let file_member = string_member("filename", file.to_str().expect("utf-8"));
        for (member, expected) in [
            (
                string_member("xml_version", "3"),
                "unknown Xml3 format".to_owned(),
            ),
            (
                "<member><name>xml_version</name><value><nil/></value></member>".to_owned(),
                "unknown Xml format".to_owned(),
            ),
            (
                "<member><name>xml_version</name><value><i4>7</i4></value></member>".to_owned(),
                "Unable to cast object of type 'System.Int32' to type 'System.String'.".to_owned(),
            ),
        ] {
            let reply = call(
                &seated(),
                &admin_request(
                    ADMIN_LOAD_XML,
                    &format!(
                        "{}{}{}",
                        string_member("region_id", REGION_ID),
                        file_member,
                        member
                    ),
                ),
            )
            .await;
            assert!(has_string(&reply, "error", &expected), "{reply}");
            assert!(has_boolean(&reply, "loaded", false), "{reply}");
            assert!(has_boolean(&reply, "switched", false), "{reply}");
        }
    }

    /// The checks run before the switch (1840–1841), and
    /// `CheckStringParameters` writes `accepted` false before its throw
    /// (2437); the body's catch then writes both of its own false members
    /// (1875–1876).
    #[tokio::test]
    async fn the_missing_filename_answers_the_checks_and_the_catch_members() {
        let reply = call(
            &seated(),
            &admin_request(ADMIN_LOAD_XML, &string_member("region_id", REGION_ID)),
        )
        .await;
        assert!(
            has_string(&reply, "error", "missing string parameter filename"),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", false), "{reply}");
        assert!(has_boolean(&reply, "loaded", false), "{reply}");
        assert!(has_boolean(&reply, "switched", false), "{reply}");
    }

    /// The URL source on both versions: v1's gate fetches a case-sensitive
    /// `http:` prefix (49), v2's reader fetches the `http` and `https`
    /// schemes (235–240), and both run through [`crate::admin_fetch`],
    /// bounded where the pin bounds its headers only.
    #[tokio::test]
    async fn the_url_source_loads_on_both_versions() {
        for (version, group) in [("1", v1_group()), ("2", v2_group())] {
            let (server, base) = listener().await;
            let document = scene_doc(&group);
            tokio::spawn(serve(
                server,
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                    document.len()
                ),
                document,
            ));
            let reply = call(
                &seated(),
                &admin_request(
                    ADMIN_LOAD_XML,
                    &format!(
                        "{}{}{}",
                        string_member("region_id", REGION_ID),
                        string_member("filename", &format!("{base}/scene.xml")),
                        string_member("xml_version", version)
                    ),
                ),
            )
            .await;
            assert!(has_boolean(&reply, "switched", true), "v{version}: {reply}");
            assert!(has_boolean(&reply, "loaded", true), "v{version}: {reply}");
        }
    }

    /// The whole-document charge
    /// (`docs/limits/remote-admin.scene-xml-bytes.md`): a document past the
    /// bound refuses before the frame parses a node, and the refusal reports
    /// through ferroan-diag under the limit id. The file is sparse, so the
    /// test neither writes nor holds 64 MiB of real data beyond the read
    /// itself.
    #[tokio::test]
    async fn the_scene_xml_bound_refuses_before_the_frame_parses() {
        let _guard = bound_guard().await;
        let before = hits(REMOTE_ADMIN_SCENE_XML_BYTES);
        let dir = TempDir::new("ferroan-q734-bound");
        let file = dir.path().join("huge.xml");
        let huge = std::fs::File::create(&file).expect("a file");
        huge.set_len(u64::try_from(MAX_SCENE_XML_BYTES).expect("fits") + 1)
            .expect("a sparse file");
        drop(huge);
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_LOAD_XML,
                &format!(
                    "{}{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8")),
                    string_member("xml_version", "2")
                ),
            ),
        )
        .await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!(
                    "the scene XML document is {} bytes, past the remote-admin.scene-xml-bytes bound",
                    MAX_SCENE_XML_BYTES + 1
                )
            ),
            "{reply}"
        );
        assert_eq!(
            hits(REMOTE_ADMIN_SCENE_XML_BYTES),
            before + 1,
            "the refusal reports the byte bound"
        );
        assert!(has_boolean(&reply, "loaded", false), "{reply}");
        assert!(has_boolean(&reply, "switched", false), "{reply}");
    }

    /// The bound guards the read itself, not only the charge: the file read
    /// stops one byte past it, so a document twice past the bound answers the
    /// cut's length and not the file's own. Before the bound the reply named
    /// the file's whole length, and a name that opens but never ends — v2
    /// carries no `is_file()` gate — would have been read until the process
    /// died. The file is sparse, so the test neither writes nor holds 128 MiB
    /// of real data.
    #[tokio::test]
    async fn a_document_twice_past_the_bound_answers_the_cut_not_the_file() {
        let _guard = bound_guard().await;
        let before = hits(REMOTE_ADMIN_SCENE_XML_BYTES);
        let dir = TempDir::new("ferroan-q734-read-bound");
        let file = dir.path().join("huge.xml");
        let huge = std::fs::File::create(&file).expect("a file");
        huge.set_len(u64::try_from(MAX_SCENE_XML_BYTES).expect("fits") * 2)
            .expect("a sparse file");
        drop(huge);
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_LOAD_XML,
                &format!(
                    "{}{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8")),
                    string_member("xml_version", "2")
                ),
            ),
        )
        .await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!(
                    "the scene XML document is {} bytes, past the remote-admin.scene-xml-bytes bound",
                    MAX_SCENE_XML_BYTES + 1
                )
            ),
            "{reply}"
        );
        assert_eq!(
            hits(REMOTE_ADMIN_SCENE_XML_BYTES),
            before + 1,
            "the refusal reports the byte bound"
        );
        assert!(has_boolean(&reply, "loaded", false), "{reply}");
    }

    /// The save writes the pin's own text in both formats — the empty
    /// scene's two documents, which the frame's own tests measure against
    /// `SavePrimsToXml` 87–98 and `SavePrimListToXml2` 193–217 — and the
    /// open's failure answers the .NET text the serialiser's `FileStream`
    /// would (82–101, 166–185), with both false from the catch (1925–1926).
    #[tokio::test]
    async fn the_save_writes_the_pins_documents_and_maps_the_open_failure() {
        let dir = TempDir::new("ferroan-q734-save");
        for (version, name, expected) in [
            ("1", "v1.xml", "<scene>\n\n</scene>\n\n"),
            ("2", "v2.xml", "<scene>\n</scene>\n"),
        ] {
            let file = dir.path().join(name);
            let reply = call(
                &seated(),
                &admin_request(
                    ADMIN_SAVE_XML,
                    &format!(
                        "{}{}{}",
                        string_member("region_id", REGION_ID),
                        string_member("filename", file.to_str().expect("utf-8")),
                        string_member("xml_version", version)
                    ),
                ),
            )
            .await;
            assert!(has_boolean(&reply, "switched", true), "{reply}");
            assert!(has_boolean(&reply, "saved", true), "{reply}");
            assert!(!reply.contains("<name>success</name>"), "{reply}");
            assert_eq!(
                std::fs::read(&file).expect("the saved file"),
                expected.as_bytes(),
                "the v{version} document"
            );
        }
        let missing = dir.path().join("gone").join("x.xml");
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_SAVE_XML,
                &format!(
                    "{}{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", missing.to_str().expect("utf-8")),
                    string_member("xml_version", "1")
                ),
            ),
        )
        .await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!("Could not find a part of the path '{}'.", missing.display())
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "saved", false), "{reply}");
        assert!(has_boolean(&reply, "switched", false), "{reply}");
    }

    /// The v2 round trip the item asks for: what the save writes, the load
    /// reads back, on one file. The frame's own tests carry the group-level
    /// round trip (`frame/tests/scene_admin.rs` 256–299); this is the
    /// bodies' half of it, the file in between.
    #[tokio::test]
    async fn the_v2_save_and_load_round_trip_through_one_file() {
        let dir = TempDir::new("ferroan-q734-round");
        let file = dir.path().join("round.xml");
        let request = |method: &str| {
            admin_request(
                method,
                &format!(
                    "{}{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8")),
                    string_member("xml_version", "2")
                ),
            )
        };
        let save = call(&seated(), &request(ADMIN_SAVE_XML)).await;
        assert!(has_boolean(&save, "saved", true), "{save}");
        let load = call(&seated(), &request(ADMIN_LOAD_XML)).await;
        assert!(has_boolean(&load, "loaded", true), "{load}");
    }

    /// The file path's gate (366–371): the region's target stands in for
    /// `RegionInfo`'s forced 256 (P2.0d) — the frame started without a map —
    /// so the repository's 256-metre RAW32 body passes and a 512-metre one is
    /// the size refusal, wrapped at 387–391 with its own log line. The
    /// wrong-size file is 512 metres and not smaller because RAW32's loader
    /// trims the byte length to a multiple of 256 with a minimum of 256: a
    /// file below that square fails to decode and never reaches the gate
    /// (`raw32.rs`'s module doc — "a file shorter than that square fails").
    /// `accepted` true rides every one of them (507), and `success` false is
    /// the catch shape (232–239) the pin's uncaught throw reaches.
    #[tokio::test]
    async fn the_heightmap_file_path_answers_the_gate() {
        let dir = TempDir::new("ferroan-q734-hm-gate");
        let big = dir.path().join("body.r32");
        std::fs::write(
            &big,
            include_bytes!("../../../fixtures/terrain-formats/body.r32"),
        )
        .expect("the body fixture");
        // The smallest wrong-size square RAW32's trim accepts: a 256 multiple
        // at or above the loader's 256 minimum.
        let wrong = dir.path().join("wrong.r32");
        std::fs::write(&wrong, vec![0u8; 512 * 512 * 4]).expect("a wrong-size map");
        let request = |file: &std::path::Path| {
            admin_request(
                ADMIN_LOAD_HEIGHTMAP,
                &format!(
                    "{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8"))
                ),
            )
        };
        let reply = call(&seated(), &request(&big)).await;
        assert!(has_boolean(&reply, "accepted", true), "{reply}");
        assert!(has_boolean(&reply, "success", true), "{reply}");

        let reply = call(&seated(), &request(&wrong)).await;
        assert!(
            has_string(
                &reply,
                "error",
                "Unable to load heightmap: wrong size, use a file with size 256 x 256"
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", true), "{reply}");
        assert!(has_boolean(&reply, "success", false), "{reply}");
    }

    /// The file path's loader refusals: a name no key matches is the
    /// no-loader throw (398–399) even though the file exists, a missing
    /// `.r32` is the not-found throw with the pin's own unterminated text
    /// (384–385), and the checks answer before any of it with `accepted`
    /// false (2437) — the heightmap methods carry no catch of their own, so
    /// no `loaded` or `switched` member exists here.
    #[tokio::test]
    async fn the_heightmap_file_path_maps_the_loader_failures() {
        let dir = TempDir::new("ferroan-q734-hm-fail");
        let txt = dir.path().join("height.txt");
        std::fs::write(&txt, b"not a heightmap").expect("a file");
        let request = |file: &std::path::Path| {
            admin_request(
                ADMIN_LOAD_HEIGHTMAP,
                &format!(
                    "{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8"))
                ),
            )
        };
        let reply = call(&seated(), &request(&txt)).await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!(
                    "unable to load heightmap from file {}: no loader available for that format",
                    txt.display()
                )
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", true), "{reply}");

        let missing = dir.path().join("gone.r32");
        let reply = call(&seated(), &request(&missing)).await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!(
                    "unable to load heightmap: file {} not found (or permissions do not allow access",
                    missing.display()
                )
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", true), "{reply}");

        let reply = call(
            &seated(),
            &admin_request(ADMIN_LOAD_HEIGHTMAP, &string_member("region_id", REGION_ID)),
        )
        .await;
        assert!(
            has_string(&reply, "error", "missing string parameter filename"),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", false), "{reply}");
        assert!(!reply.contains("<name>loaded</name>"), "{reply}");
    }

    /// A Windows host's own path is a file and not a URL, and which branch a
    /// name takes is this side's decision on every host: the pin's gate
    /// (`Uri.IsWellFormedUriString(file, UriKind.Absolute)`, 2679) answers
    /// false for a DOS drive path — measured on dotnet 10.0.15 on a Linux host
    /// for `C:\Users\example\AppData\Local\Temp\body.r32`, `c:/foo`,
    /// `a://host/x` and `a:foo` — so `LoadFromFile` (2690) runs there. The
    /// name below therefore reaches the file branch's not-found throw, which
    /// names it back, on this host as well, and not the URL branch's transport
    /// text. A one-letter scheme read as a URL is what made a Windows temp
    /// path answer the fetch's refusal on `windows-latest`, whose own job log
    /// carries that text for a real temp path, where the pin answers a file
    /// load; this test is red on that reading here too, and it is the witness
    /// the host-bound source test cannot be on a Linux CI job.
    #[tokio::test]
    async fn a_windows_drive_path_takes_the_file_branch_on_every_host() {
        let file = r"C:\Users\example\AppData\Local\Temp\ferroan-q734\body.r32";
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_LOAD_HEIGHTMAP,
                &format!(
                    "{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file)
                ),
            ),
        )
        .await;
        assert!(
            has_string(
                &reply,
                "error",
                &format!(
                    "unable to load heightmap: file {file} not found (or permissions do not allow access"
                )
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", true), "{reply}");
    }

    /// The URL path's three faces (2679–2692): a served `.r32` body reaches
    /// the merge, whose null channel is the pin's null-reference (462) with
    /// `accepted` true already set (507); a name with a query string carries
    /// the file-type quirk (2686 — everything after the last `/`, query and
    /// all) into the no-loader throw; and a non-success status is the pin's
    /// `EnsureSuccessStatusCode` text through [`crate::admin_fetch`].
    #[tokio::test]
    async fn the_heightmap_url_path_carries_the_filetype_quirk_and_the_fetch_text() {
        let bytes = include_bytes!("../../../fixtures/terrain-formats/body.r32").to_vec();
        let request = |url: &str| {
            admin_request(
                ADMIN_LOAD_HEIGHTMAP,
                &format!(
                    "{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", url)
                ),
            )
        };

        // The served body: the merge's null channel answers the null-reference.
        let (server, base) = listener().await;
        tokio::spawn(serve(
            server,
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", bytes.len()),
            bytes.clone(),
        ));
        let reply = call(&seated(), &request(&format!("{base}/body.r32"))).await;
        assert!(has_string(&reply, "error", NULL_REFERENCE), "{reply}");
        assert!(has_boolean(&reply, "accepted", true), "{reply}");
        assert!(has_boolean(&reply, "success", false), "{reply}");

        // The query-string file type: "body.r32?v=1" matches no loader key.
        let (server, base) = listener().await;
        tokio::spawn(serve(
            server,
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", bytes.len()),
            bytes.clone(),
        ));
        let reply = call(&seated(), &request(&format!("{base}/body.r32?v=1"))).await;
        assert!(
            has_string(
                &reply,
                "error",
                "unable to load heightmap from file body.r32?v=1: no loader available for that format"
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", true), "{reply}");

        // The non-success status: the pin's EnsureSuccessStatusCode text.
        let (server, base) = listener().await;
        tokio::spawn(serve(
            server,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 2\r\n\r\n".to_owned(),
            b"no".to_vec(),
        ));
        let reply = call(&seated(), &request(&format!("{base}/body.r32"))).await;
        assert!(
            has_string(
                &reply,
                "error",
                "Response status code does not indicate success: 404 (Not Found)."
            ),
            "{reply}"
        );
        assert!(has_boolean(&reply, "accepted", true), "{reply}");
    }

    /// The save's null channel: the pin's module always holds one after
    /// `AddRegion` (243–250), and its gate at 412 would throw the
    /// null-reference on a null `m_channel`; a Ferroan region whose store
    /// holds no terrain row answers the same, with `accepted` true already
    /// set (541) — and the file the save would have written is not written.
    #[tokio::test]
    async fn the_heightmap_save_without_a_map_answers_the_null_reference() {
        let dir = TempDir::new("ferroan-q734-hm-save");
        let file = dir.path().join("out.r32");
        let reply = call(
            &seated(),
            &admin_request(
                ADMIN_SAVE_HEIGHTMAP,
                &format!(
                    "{}{}",
                    string_member("region_id", REGION_ID),
                    string_member("filename", file.to_str().expect("utf-8"))
                ),
            ),
        )
        .await;
        assert!(has_string(&reply, "error", NULL_REFERENCE), "{reply}");
        assert!(has_boolean(&reply, "accepted", true), "{reply}");
        assert!(has_boolean(&reply, "success", false), "{reply}");
        assert!(!file.exists(), "the null channel must not reach the writer");
    }
}

/// Q694d, P5.76a4: the account name cache the configured connector carries, and
/// the one bound this row adds to it.
///
/// The recording cannot reach it. Every replay builds a fresh
/// [`AccountNameCache`] and looks up two or three names, so an eviction, the
/// `drop_bound` report or the whole expiry sweep taken out of
/// [`AccountNameCache::put`] and [`AccountNameCache::get`] would leave all 23
/// recorded cases, the socket comparison and the production mount green. These
/// four are what reddens that, and they are unit tests and not fixture tests
/// because the cap is Ferroan's own: the pin's `ExpiringCacheOS` holds however
/// many names the region looked up (`UserAccountCache.cs` 44–45) and records no
/// eviction anywhere a fixture could read.
#[cfg(test)]
mod p576a4_rules {
    use super::*;

    /// The count `ferroan_diag::metrics()` carries for one limit id under one
    /// action, the read `give_drive`'s and `response_drive`'s cap tests make.
    ///
    /// No serial lock is taken around the two reads the way the cap tests in
    /// `ferroan-services` take one: this id is dropped from a single place,
    /// [`AccountNameCache::put`], and the only test that fills the cache past its
    /// cap is the one below, so nothing else in this binary can move the count
    /// between them.
    fn drop_count(limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"drop\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The entries the cache holds. A child module may read the private field, and
    /// what is witnessed here is the count and not the internals: the cache is
    /// bounded, so a full one stays full and the evicted name is replaced rather
    /// than the map growing past the cap.
    fn held(cache: &AccountNameCache) -> usize {
        cache
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// A distinct principal per index, seeded out of the ranges the fixtures use.
    fn principal(index: usize) -> Uuid {
        Uuid::from_u128(0x694D_0000_0000_0000_0000_0000_0000_0000 | index as u128)
    }

    /// A distinct name per index. The cache keys on the lowercased name
    /// (`UserAccountCache.cs` 86, 91, 116) and these are already lowercase, so the
    /// key is the name as written.
    fn name(index: usize) -> String {
        format!("avatar {index:05}")
    }

    /// The figures `docs/limits/remote-admin.account-cache-entries.md` and
    /// `crates/ferroan-region/entries/remote-admin.md` name are the figures the
    /// code holds: the cap `presence.cache-entries` and `griduser.cache-entries`
    /// keep, and the pin's own two name lifetimes,
    /// `UserAccountCache.CACHE_EXPIRATION_SECONDS` 3600 (38) and
    /// `CACHE_ALIEN_EXPIRATION_SECONDS` 172800 (37).
    #[test]
    fn the_documented_figures_are_the_ones_the_code_holds() {
        assert_eq!(ACCOUNT_CACHE_ENTRIES, 4096);
        assert_eq!(ACCOUNT_CACHE_LOCAL, Duration::from_secs(3600));
        assert_eq!(ACCOUNT_CACHE_ALIEN, Duration::from_secs(172_800));
    }

    /// The key is the account's own name lowercased and read back lowercased, so
    /// the scoped lookup at `RemoteAdminPlugin.cs` 1404 and the zero-scope one at
    /// 2643 — which asks the same name through `ChangeUserPassword` — land on one
    /// entry. `UserAccount.Name` spells the name `FirstName + " " + LastName`
    /// (`IUserAccountService.cs` 102–105), one space, and nothing here
    /// normalises a spelling the service did not answer.
    #[test]
    fn the_entry_is_keyed_on_the_lowercased_name_and_read_back_that_way() {
        let cache = AccountNameCache::new();
        let seeded = principal(7);
        cache.put("Alpha Avatar", seeded, ACCOUNT_CACHE_LOCAL);
        assert_eq!(cache.get("alpha avatar"), Some(seeded));
        assert_eq!(cache.get("ALPHA AVATAR"), Some(seeded));
        assert_eq!(
            cache.get("alpha  avatar"),
            None,
            "one space, as `Name` spells it; a doubled space is another name"
        );
        assert_eq!(held(&cache), 1);
    }

    /// Expiry runs where the entries are read and written and not on the pin's
    /// 300 s `Timer` (`UserAccountCache.cs` 44–45), because Ferroan starts no task
    /// per call. What a caller observes is the pin's: an entry whose lifetime has
    /// ended reads as a miss and the next request posts. A zero lifetime is the
    /// one that has already ended, and both the read and the write sweep it.
    #[test]
    fn an_entry_whose_lifetime_ended_is_swept_by_the_next_read_and_write() {
        let cache = AccountNameCache::new();
        cache.put("gone avatar", principal(1), Duration::ZERO);
        cache.put("staying avatar", principal(3), ACCOUNT_CACHE_ALIEN);
        // The write's own retain has already swept the dead one: a lifetime that
        // has ended does not survive the call that put it beside a living entry.
        assert_eq!(held(&cache), 1);
        assert_eq!(cache.get("gone avatar"), None);
        assert_eq!(cache.get("staying avatar"), Some(principal(3)));
        assert_eq!(held(&cache), 1, "the read leaves the living entry");
        cache.put("also gone avatar", principal(2), Duration::ZERO);
        assert_eq!(
            held(&cache),
            2,
            "the entry just put is in beside the living one"
        );
        assert_eq!(cache.get("also gone avatar"), None);
        assert_eq!(held(&cache), 1, "the next read swept the one just put");
    }

    /// `remote-admin.account-cache-entries`: past the cap the soonest-to-expire
    /// entry goes, the drop is reported once, the cache stays at the cap and the
    /// evicted name's next read posts again — which is the miss the pin answers
    /// once its own entry expired.
    ///
    /// The entry that goes is neither the first nor the last one put: index 100
    /// lives 30 s and every other name the hour `LocalToGrid` buys, so an
    /// eviction taking the first inserted, the last inserted or the largest key
    /// would drop a name this test still reads back.
    #[test]
    fn past_the_cap_the_soonest_entry_is_dropped_and_reported() {
        let cache = AccountNameCache::new();
        for index in 0..ACCOUNT_CACHE_ENTRIES {
            let ttl = if index == 100 {
                Duration::from_secs(30)
            } else {
                ACCOUNT_CACHE_LOCAL
            };
            cache.put(&name(index), principal(index), ttl);
        }
        assert_eq!(held(&cache), ACCOUNT_CACHE_ENTRIES);
        assert_eq!(
            cache.get(&name(100)),
            Some(principal(100)),
            "4096 entries fit under the cap"
        );

        let before = drop_count(REMOTE_ADMIN_ACCOUNT_CACHE_ENTRIES);
        cache.put(
            &name(ACCOUNT_CACHE_ENTRIES),
            principal(ACCOUNT_CACHE_ENTRIES),
            ACCOUNT_CACHE_ALIEN,
        );
        assert_eq!(
            drop_count(REMOTE_ADMIN_ACCOUNT_CACHE_ENTRIES),
            before + 1,
            "one entry past the cap dropped one and reported it"
        );
        assert_eq!(
            cache.get(&name(100)),
            None,
            "the soonest-to-expire entry is the one that went"
        );
        assert_eq!(
            cache.get(&name(0)),
            Some(principal(0)),
            "the first entry stays"
        );
        assert_eq!(
            cache.get(&name(ACCOUNT_CACHE_ENTRIES - 1)),
            Some(principal(ACCOUNT_CACHE_ENTRIES - 1)),
            "the last entry stays"
        );
        assert_eq!(
            cache.get(&name(ACCOUNT_CACHE_ENTRIES)),
            Some(principal(ACCOUNT_CACHE_ENTRIES)),
            "the new name is in"
        );
        assert_eq!(held(&cache), ACCOUNT_CACHE_ENTRIES, "the cap is a cap");
    }

    /// The row the stub answers, carrying the three cells `Program.cs`
    /// 5380–5389 writes and `crate::grid::account_row_by_name` reads.
    fn recorded_row(first: &str, last: &str, seed: u128) -> String {
        format!(
            "<ServerResponse><result type=\"List\"><PrincipalID>{principal}</PrincipalID>\
             <FirstName>{first}</FirstName><LastName>{last}</LastName></result></ServerResponse>",
            principal = Uuid::from_u128(seed)
        )
    }

    /// A loopback accounts service answering every `getaccount` with one row and
    /// holding the forms it was given, the stub `crate::grid`'s own account tests
    /// stand up.
    async fn accounts_stub(
        reply: String,
    ) -> (String, tokio::task::JoinHandle<()>, Arc<Mutex<Vec<String>>>) {
        let posts = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&posts);
        let app = axum::Router::new().route(
            "/accounts",
            axum::routing::post(move |body: String| {
                seen.lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(body);
                let reply = reply.clone();
                async move { (axum::http::StatusCode::OK, reply) }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a free loopback port");
        let base = format!("http://{}", socket.local_addr().expect("the bound address"));
        let serving =
            tokio::spawn(async move { axum::serve(socket, app).await.expect("the stub served") });
        (base, serving, posts)
    }

    /// The services `AdminServices::account_named` reads. Every client but the
    /// account one stands on the same URI and is never reached: the override posts
    /// to `accounts_uri` and touches nothing else.
    fn body_services(base: &str, scope: Uuid) -> AdminServices {
        AdminServices {
            accounts_uri: base.to_owned(),
            scope_id: scope,
            grid_user: crate::grid::GridUserClient::new(base),
            auth: None,
            grid: crate::grid::GridClient::from_base(base),
            inventory: None,
            region_id: Uuid::nil(),
            region_handle: 0,
            map_image: crate::map_upload::MapImageService::off(),
            accounts_cache: Arc::new(AccountNameCache::new()),
        }
    }

    /// The entry is keyed on the **reply's** own name and not on the request's,
    /// which is `UserAccountCache.Cache`'s key — `account.Name` spells
    /// `FirstName + " " + LastName` (`IUserAccountService.cs` 102–105) and `Cache`
    /// lowercases that spelling (`UserAccountCache.cs` 86 and 91) — and the reason
    /// the oracle's row carries the two name cells beside the principal
    /// (`Program.cs` 5369–5389).
    ///
    /// Every recorded case answers the name the request asked for, so a port that
    /// stored under the requested name instead would leave all 23 replays, the
    /// production mount and the four tests above green while diverging from the pin
    /// whenever a service answers a different name: the pin's next read of the
    /// requested pair misses and posts, and this one would answer from a cache the
    /// pin never filled. The mismatched half is therefore the witness, and the
    /// matching half is the control the fixture already carries.
    #[tokio::test]
    async fn the_entry_is_keyed_on_the_reply_s_name_and_a_different_one_costs_a_post() {
        let scope = Uuid::from_u128(19);

        // The control: the service answers the name the request asked for, so the
        // second lookup of the pair — the one `ChangeUserPassword` makes at 2643 —
        // is a hit and the two make one post between them.
        let (base, serving, posts) = accounts_stub(recorded_row("Alpha", "Avatar", 1)).await;
        let services = body_services(&base, scope);
        let asked = Uuid::from_u128(1);
        assert_eq!(
            services
                .account_named(scope, "Alpha", "Avatar")
                .await
                .expect("the row"),
            Some(asked)
        );
        assert_eq!(
            services
                .account_named(scope, "Alpha", "Avatar")
                .await
                .expect("the hit"),
            Some(asked)
        );
        assert_eq!(
            posts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len(),
            1,
            "one form for the two lookups"
        );
        assert_eq!(services.accounts_cache.get("alpha avatar"), Some(asked));
        serving.abort();

        // A service answering another name keys the entry somewhere the next read
        // of the requested pair never looks, and the pin posts again.
        let (base, serving, posts) = accounts_stub(recorded_row("Beta", "Body", 2)).await;
        let services = body_services(&base, scope);
        let answered = Uuid::from_u128(2);
        assert_eq!(
            services
                .account_named(scope, "Alpha", "Avatar")
                .await
                .expect("the row"),
            Some(answered)
        );
        assert_eq!(
            services
                .account_named(scope, "Alpha", "Avatar")
                .await
                .expect("the miss"),
            Some(answered)
        );
        assert_eq!(
            posts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .len(),
            2,
            "the pin's cache holds `Beta Body`, so the requested pair posts again"
        );
        assert_eq!(services.accounts_cache.get("beta body"), Some(answered));
        assert_eq!(
            services.accounts_cache.get("alpha avatar"),
            None,
            "the requested name was never keyed"
        );
        serving.abort();
    }

    /// The instant the entry under one name expires, read off the private field
    /// the way [`held`] reads the count, and keyed as [`put`] keys it.
    fn expiry(cache: &AccountNameCache, name: &str) -> Option<Instant> {
        let entries = cache
            .entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key: &str = &ferroan_config::grid_info::to_lower_invariant(name);
        entries.get(key).map(|entry| entry.expires_at)
    }

    /// A `getaccount` row carrying one `LocalToGrid` cell beside the three cells
    /// the oracle's row carries, its text spelled as the wire spells it. The XML
    /// reply parser makes every text cell a `Field::Str` (`ferroan-http`'s
    /// `xml.rs` 689–705 produce no `Bool`), so the cell reaches
    /// `reply_local_to_grid`'s string arm, which is the one the pin's
    /// `Boolean.TryParse` reads.
    fn row_with_cell(cell: &str, seed: u128) -> String {
        format!(
            "<ServerResponse><result type=\"List\"><PrincipalID>{principal}</PrincipalID>\
             <FirstName>Alpha</FirstName><LastName>Avatar</LastName>{cell}</result></ServerResponse>",
            principal = Uuid::from_u128(seed)
        )
    }

    /// The entry's lifetime is the pin's and comes off the reply's own cell, which
    /// no recorded case carries.
    ///
    /// `UserAccountCache.cs` 37–39 gives the two numbers, 3600 s and 172800 s, and
    /// `Cache` 82–91 stores the hour under `account.LocalToGrid` and the two days
    /// under its negation. The field is initialised `true` at
    /// `IUserAccountService.cs` 93, so a reply carrying no such cell reads as a
    /// local account exactly as the pin's dictionary constructor leaves it, and
    /// 145–146's `Boolean.TryParse` writes `false` when the text is neither word —
    /// the parse's own answer and not this port's, which is why the last case
    /// below is a text that is neither.
    ///
    /// Every recorded case answers a row with no such cell, so the branch ran the
    /// local arm in all 23 replays, the socket comparison, the production mount
    /// and the five tests above, and a port that stored one lifetime for every
    /// account would have left them green while the two-day arm went unwitnessed.
    /// Each case here measures the stored entry against the clock the call started
    /// on, so the expectation is the pin's number and not the code's, and the
    /// 60 s of slack is the loopback post's own.
    #[tokio::test]
    async fn the_entry_lifetime_comes_from_the_reply_s_local_to_grid_cell() {
        let scope = Uuid::from_u128(19);
        let slack = Duration::from_secs(60);
        for (cell, ttl, why) in [
            ("", ACCOUNT_CACHE_LOCAL, "the field's own initialiser"),
            (
                "<LocalToGrid>True</LocalToGrid>",
                ACCOUNT_CACHE_LOCAL,
                "the cell spelled as the wire spells it",
            ),
            (
                "<LocalToGrid>False</LocalToGrid>",
                ACCOUNT_CACHE_ALIEN,
                "the cell's negation",
            ),
            (
                "<LocalToGrid>yes</LocalToGrid>",
                ACCOUNT_CACHE_ALIEN,
                "a text that is neither word, which the parse answers false",
            ),
        ] {
            let (base, serving, posts) = accounts_stub(row_with_cell(cell, 3)).await;
            let services = body_services(&base, scope);
            let answered = Uuid::from_u128(3);
            let started = Instant::now();
            assert_eq!(
                services
                    .account_named(scope, "Alpha", "Avatar")
                    .await
                    .expect("the row"),
                Some(answered),
                "the principal the reply carries, {why}"
            );
            assert_eq!(
                posts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .len(),
                1,
                "one post for the one lookup, {why}"
            );
            let Some(expires_at) = expiry(&services.accounts_cache, "Alpha Avatar") else {
                panic!("the post stored an entry under the reply's own name, {why}");
            };
            let remaining = expires_at.saturating_duration_since(started);
            // `put` stamps the entry after `started`, so what remains is the pin's
            // number plus the post's own microseconds and the slack is that and
            // nothing else. The two numbers the pin gives are 47 h apart, so a
            // branch taking either one for the other is red by three orders of
            // magnitude and not by the slack.
            assert!(
                remaining.abs_diff(ttl) <= slack,
                "the entry lives {remaining:?} and not the pin's {ttl:?}, {why}"
            );
            serving.abort();
        }
    }
}
